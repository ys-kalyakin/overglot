//! Read-only environment and setup diagnostics.
//!
//! `overglot doctor` runs a fixed list of checks, each behind a timeout, and
//! prints one actionable line per check. It never starts capture, opens a
//! portal dialog, downloads models, writes configuration, or contacts a
//! translation provider.

use std::{sync::Arc, thread, time::Duration};

use overglot_core::{OutputInfo, OverlayMode, OverlayPlacement, RedactionRegistry};
use overglot_ocr::{
    lexicon_install::{LexiconInstaller, LexiconManifest, default_lexicon_root},
    models::{ModelManager, ModelManifest, ModelStatus, default_models_root},
};
use overglot_overlay::layout::font_families;
use overglot_settings::{
    Config, SettingsController, SetupFacts, default_config_path, resolve_credential,
};

use crate::{
    backends::{Compositor, SessionCapabilities, SessionType, probe_environment},
    kwin::{CaptureExclusionState, KwinCaptureExclusion},
};

/// Per-check budget. A probe that does not answer in time becomes a failure so
/// one hung service cannot stall the whole command.
pub const CHECK_TIMEOUT: Duration = Duration::from_secs(3);

const PORTAL_SERVICE: &str = "org.freedesktop.portal.Desktop";
const KDE_SCREENCAST_SERVICE: &str = "org.freedesktop.impl.portal.desktop.kde";
const GSTREAMER_PLUGINS: [&str; 4] = ["pipewiresrc", "videorate", "videoconvert", "fdsink"];
const RECOMMENDED_FONT_FAMILIES: [&str; 5] = [
    "Noto Sans CJK JP",
    "Noto Sans CJK",
    "Noto Sans",
    "DejaVu Sans",
    "Liberation Sans",
];

/// Stable kebab-case identifiers documented for bug reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CheckId {
    Session,
    Portal,
    Gstreamer,
    Config,
    OcrModels,
    Lexicon,
    Fonts,
    Translation,
    CaptureGrant,
    Outputs,
    LayerShell,
    Overlay,
}

impl CheckId {
    /// Report order. Identifiers are stable across releases.
    pub const ORDER: [Self; 12] = [
        Self::Session,
        Self::Portal,
        Self::Gstreamer,
        Self::Config,
        Self::OcrModels,
        Self::Lexicon,
        Self::Fonts,
        Self::Translation,
        Self::CaptureGrant,
        Self::Outputs,
        Self::LayerShell,
        Self::Overlay,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Portal => "portal",
            Self::Gstreamer => "gstreamer",
            Self::Config => "config",
            Self::OcrModels => "ocr-models",
            Self::Lexicon => "lexicon",
            Self::Fonts => "fonts",
            Self::Translation => "translation",
            Self::CaptureGrant => "capture-grant",
            Self::Outputs => "outputs",
            Self::LayerShell => "layer-shell",
            Self::Overlay => "overlay",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warning,
    Failure,
}

impl CheckStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "ok",
            Self::Warning => "warning",
            Self::Failure => "failure",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Check {
    pub id: CheckId,
    pub status: CheckStatus,
    /// Human-readable result. Never contains a credential; the renderer
    /// redacts registered secrets as a second line of defence.
    pub message: String,
    pub remediation: Option<String>,
}

impl Check {
    fn new(id: CheckId, status: CheckStatus, message: impl Into<String>) -> Self {
        Self {
            id,
            status,
            message: message.into(),
            remediation: None,
        }
    }

    fn ok(id: CheckId, message: impl Into<String>) -> Self {
        Self::new(id, CheckStatus::Ok, message)
    }

    fn warning(id: CheckId, message: impl Into<String>) -> Self {
        Self::new(id, CheckStatus::Warning, message)
    }

    fn failure(id: CheckId, message: impl Into<String>) -> Self {
        Self::new(id, CheckStatus::Failure, message)
    }

    fn with_remediation(mut self, remediation: impl Into<String>) -> Self {
        self.remediation = Some(remediation.into());
        self
    }
}

/// Ordered results of one doctor run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DoctorReport {
    checks: Vec<Check>,
}

impl DoctorReport {
    pub fn new(checks: Vec<Check>) -> Self {
        Self { checks }
    }

    pub fn checks(&self) -> &[Check] {
        &self.checks
    }

    pub fn failures(&self) -> usize {
        self.checks
            .iter()
            .filter(|check| check.status == CheckStatus::Failure)
            .count()
    }

    pub fn warnings(&self) -> usize {
        self.checks
            .iter()
            .filter(|check| check.status == CheckStatus::Warning)
            .count()
    }

    pub fn has_failures(&self) -> bool {
        self.failures() > 0
    }

    /// Warnings alone still exit `0`; only a required failure exits `1`.
    pub fn exit_code(&self) -> i32 {
        if self.has_failures() { 1 } else { 0 }
    }

    /// Renders the report with stable identifiers and remediation lines.
    pub fn render(&self, redactions: &RedactionRegistry) -> String {
        let mut output = String::new();
        for check in &self.checks {
            let label = format!("[{}]", check.status.as_str());
            output.push_str(&format!(
                "{label:<10} {:<13} {}\n",
                check.id.as_str(),
                redactions.redact(&check.message)
            ));
            if let Some(remediation) = &check.remediation {
                output.push_str(&format!(
                    "{:<10} {:<13} {}\n",
                    "",
                    "fix",
                    redactions.redact(remediation)
                ));
            }
        }
        let ok = self.checks.len() - self.warnings() - self.failures();
        output.push_str(&format!(
            "doctor: {} check(s), {ok} ok, {} warning(s), {} failure(s)\n",
            self.checks.len(),
            self.warnings(),
            self.failures()
        ));
        output
    }
}

/// The seam that lets tests run the report without touching the host session.
pub trait Probes: Send + Sync + 'static {
    fn probe(&self, id: CheckId) -> Check;
}

/// Runs the checks in a fixed order, each on its own thread with a timeout.
pub fn run_with<P: Probes>(probes: P, timeout: Duration) -> DoctorReport {
    let probes = Arc::new(probes);
    let checks = CheckId::ORDER
        .into_iter()
        .map(|id| {
            let probes = Arc::clone(&probes);
            run_bounded(id, timeout, move || probes.probe(id))
        })
        .collect();
    DoctorReport::new(checks)
}

fn run_bounded<F>(id: CheckId, timeout: Duration, probe: F) -> Check
where
    F: FnOnce() -> Check + Send + 'static,
{
    let (sender, receiver) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(probe());
    });
    match receiver.recv_timeout(timeout) {
        Ok(check) => check,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            Check::failure(id, format!("timed out after {}s", timeout.as_secs_f64()))
                .with_remediation(
                    "the service or compositor did not answer; retry after it is running",
                )
        }
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            Check::failure(id, "the check stopped without a result")
                .with_remediation("retry; if it persists, report this check identifier")
        }
    }
}

/// Production probes. Each call reads the host once and returns a check.
pub struct LiveProbes {
    controller: SettingsController,
    runner: Box<dyn CommandRunner>,
}

impl LiveProbes {
    pub fn load() -> Self {
        Self {
            controller: SettingsController::load(default_config_path()),
            runner: Box::new(ProcessCommandRunner),
        }
    }

    /// Secrets that must never appear in doctor output.
    fn redactions(&self) -> RedactionRegistry {
        let registry = RedactionRegistry::new();
        let config = self.controller.config();
        if let Some(credential) = resolve_credential(config.translation.openai.api_key.as_ref()) {
            registry.add_secret(credential.secret());
        }
        if let Some(key) = config.translation.deepl.api_key.as_ref() {
            registry.add_secret(key);
        }
        if let Some(key) = config.translation.gigachat.auth_key.as_ref() {
            registry.add_secret(key);
        }
        if let Some(token) = config.capture.restore_token.as_ref() {
            registry.add_secret(token);
        }
        registry
    }
}

impl Probes for LiveProbes {
    fn probe(&self, id: CheckId) -> Check {
        let config = self.controller.config();
        match id {
            CheckId::Session => check_session(&probe_environment()),
            CheckId::Portal => check_portal(&probe_environment(), session_bus_name_has_owner),
            CheckId::Gstreamer => check_gstreamer(self.runner.as_ref()),
            CheckId::Config => check_config(config, self.controller.warnings()),
            CheckId::OcrModels => check_models(
                ModelManifest::bundled()
                    .map(|manifest| ModelManager::new(default_models_root(), manifest))
                    .map_err(|error| error.to_string()),
            ),
            CheckId::Lexicon => check_lexicon(
                LexiconManifest::bundled()
                    .map(|manifest| LexiconInstaller::new(default_lexicon_root(), manifest))
                    .map_err(|error| error.to_string()),
            ),
            CheckId::Fonts => {
                check_fonts(font_families(), config.overlay.style.font_family.as_deref())
            }
            CheckId::Translation => check_provider(config),
            CheckId::CaptureGrant => check_capture_grant(config.capture.restore_token.is_some()),
            CheckId::Outputs => check_outputs(
                overglot_overlay::output::query_outputs().map_err(|error| error.to_string()),
                config.capture.output.as_deref(),
            ),
            CheckId::LayerShell => check_layer_shell(
                overglot_overlay::output::probe_layer_shell().map_err(|error| error.to_string()),
            ),
            CheckId::Overlay => check_overlay(
                config.overlay.mode,
                config.overlay.position.placement,
                &KwinCaptureExclusion::probe(),
            ),
        }
    }
}

/// Parses doctor arguments, runs the live checks, prints the report, and
/// returns the process exit code. An unsupported option is an argument error
/// (`2`), not a check failure.
pub fn run(args: &[String]) -> Result<i32, String> {
    if let Some(option) = args.first() {
        return Err(format!("unsupported doctor option `{option}`"));
    }
    let probes = LiveProbes::load();
    let redactions = probes.redactions();
    let report = run_with(probes, CHECK_TIMEOUT);
    print!("{}", report.render(&redactions));
    Ok(report.exit_code())
}

fn check_session(capabilities: &SessionCapabilities) -> Check {
    match (capabilities.session_type, capabilities.compositor) {
        (SessionType::Wayland, Compositor::Kde) => {
            Check::ok(CheckId::Session, "KDE Plasma Wayland")
        }
        (SessionType::Wayland, compositor) => Check::failure(
            CheckId::Session,
            format!("Wayland session with unsupported compositor {compositor:?}"),
        )
        .with_remediation("log in to KDE Plasma 6.7+ on Wayland"),
        (SessionType::X11, _) => Check::failure(CheckId::Session, "X11 session")
            .with_remediation("log in to KDE Plasma 6.7+ on Wayland"),
        (SessionType::Unknown, _) => Check::failure(
            CheckId::Session,
            "unknown session type (XDG_SESSION_TYPE is not set)",
        )
        .with_remediation("log in to KDE Plasma 6.7+ on Wayland"),
    }
}

fn check_portal(
    capabilities: &SessionCapabilities,
    name_has_owner: impl Fn(&str) -> Result<bool, String>,
) -> Check {
    if capabilities.session_type != SessionType::Wayland
        || capabilities.compositor != Compositor::Kde
    {
        return Check::failure(
            CheckId::Portal,
            "portal check skipped: KDE Plasma Wayland is required",
        )
        .with_remediation("log in to KDE Plasma 6.7+ on Wayland");
    }

    match name_has_owner(PORTAL_SERVICE) {
        Err(error) => Check::failure(
            CheckId::Portal,
            format!("could not query the session bus: {error}"),
        )
        .with_remediation("start the session D-Bus and xdg-desktop-portal"),
        Ok(false) => Check::failure(
            CheckId::Portal,
            format!("the XDG Desktop Portal service {PORTAL_SERVICE} is not running"),
        )
        .with_remediation("install and start xdg-desktop-portal"),
        Ok(true) => match name_has_owner(KDE_SCREENCAST_SERVICE) {
            Err(error) => Check::failure(
                CheckId::Portal,
                format!("could not query the session bus: {error}"),
            )
            .with_remediation("start the session D-Bus and xdg-desktop-portal-kde"),
            Ok(false) => Check::failure(
                CheckId::Portal,
                format!("the KDE portal backend {KDE_SCREENCAST_SERVICE} is not running"),
            )
            .with_remediation("install xdg-desktop-portal-kde and restart the session"),
            Ok(true) => Check::ok(
                CheckId::Portal,
                "XDG Desktop Portal and the KDE ScreenCast backend are reachable \
                 (reachability only)",
            ),
        },
    }
}

fn check_gstreamer(runner: &dyn CommandRunner) -> Check {
    for program in ["gst-launch-1.0", "gst-inspect-1.0"] {
        match runner.run(program, &["--version"]) {
            Ok(true) => {}
            Ok(false) => {
                return Check::failure(CheckId::Gstreamer, format!("`{program} --version` failed"))
                    .with_remediation("install the GStreamer tools (gstreamer1-tools)");
            }
            Err(error) => {
                return Check::failure(
                    CheckId::Gstreamer,
                    format!("`{program}` is not runnable: {error}"),
                )
                .with_remediation("install the GStreamer tools (gstreamer1-tools)");
            }
        }
    }

    let missing: Vec<&str> = GSTREAMER_PLUGINS
        .into_iter()
        .filter(|plugin| !matches!(runner.run("gst-inspect-1.0", &[plugin]), Ok(true)))
        .collect();
    if missing.is_empty() {
        Check::ok(
            CheckId::Gstreamer,
            "gst-launch-1.0 and the required plugins are available",
        )
    } else {
        Check::failure(
            CheckId::Gstreamer,
            format!("missing GStreamer plugin(s): {}", missing.join(", ")),
        )
        .with_remediation(
            "install gstreamer1-plugins-base, gstreamer1-plugins-good, \
             and gstreamer1-plugin-pipewire",
        )
    }
}

fn check_config(config: &Config, warnings: &[String]) -> Check {
    // Capture, credential, and model readiness have their own checks; this
    // one only reports parse warnings and the two setup confirmations.
    let facts = SetupFacts::from_config(config, true, true, true);
    let unconfirmed: Vec<&str> = facts
        .remaining()
        .into_iter()
        .map(|item| item.label())
        .collect();

    let mut parts = Vec::new();
    if !warnings.is_empty() {
        parts.push(format!(
            "{} configuration warning(s) (parsed values are in use): {}",
            warnings.len(),
            warnings.join("; ")
        ));
    }
    if !unconfirmed.is_empty() {
        parts.push(format!("unconfirmed setup: {}", unconfirmed.join(", ")));
    }

    if parts.is_empty() {
        Check::ok(
            CheckId::Config,
            "configuration parsed without warnings and setup confirmations are complete",
        )
    } else {
        Check::warning(CheckId::Config, parts.join("; ")).with_remediation(
            "review the reported keys in config.toml and complete the setup checklist",
        )
    }
}

fn check_models(manager: Result<ModelManager, String>) -> Check {
    let manager = match manager {
        Ok(manager) => manager,
        Err(error) => {
            return Check::failure(
                CheckId::OcrModels,
                format!("the bundled model manifest is invalid: {error}"),
            )
            .with_remediation("reinstall overglot; the bundled manifest is corrupt");
        }
    };

    let remediation = "open the Capture page and press Download / repair";
    match manager.status() {
        ModelStatus::Ready => match manager.verify() {
            Ok(()) => Check::ok(CheckId::OcrModels, "OCR models are verified"),
            Err(error) => Check::failure(
                CheckId::OcrModels,
                format!("OCR model verification failed: {error}"),
            )
            .with_remediation(remediation),
        },
        ModelStatus::Missing => Check::failure(CheckId::OcrModels, "OCR models are missing")
            .with_remediation(remediation),
        ModelStatus::Partial => {
            Check::failure(CheckId::OcrModels, "OCR models are partially installed")
                .with_remediation(remediation)
        }
        ModelStatus::Corrupt { file } => Check::failure(
            CheckId::OcrModels,
            format!("OCR model file `{file}` is corrupt"),
        )
        .with_remediation(remediation),
    }
}

fn check_lexicon(installer: Result<LexiconInstaller, String>) -> Check {
    let installer = match installer {
        Ok(installer) => installer,
        Err(error) => {
            return Check::warning(
                CheckId::Lexicon,
                format!("the bundled lexicon manifest is invalid: {error}"),
            )
            .with_remediation("reinstall overglot; the lexical filter still fails open");
        }
    };

    if installer.verify() {
        Check::ok(CheckId::Lexicon, "the English lexicon is verified")
    } else {
        Check::warning(
            CheckId::Lexicon,
            "the English lexicon is not installed; the lexical filter fails open",
        )
        .with_remediation("restart overglot to retry the download, or install the dictionary")
    }
}

fn check_fonts(families: &[String], configured: Option<&str>) -> Check {
    if let Some(name) = configured {
        if families
            .iter()
            .any(|family| family.eq_ignore_ascii_case(name.trim()))
        {
            return Check::ok(
                CheckId::Fonts,
                format!("configured font family `{name}` is installed"),
            );
        }
        return Check::warning(
            CheckId::Fonts,
            format!(
                "configured font family `{name}` is not installed; \
                 the overlay falls back to the system default"
            ),
        )
        .with_remediation("install the font or choose an installed family in Settings");
    }

    let found: Vec<&str> = RECOMMENDED_FONT_FAMILIES
        .into_iter()
        .filter(|recommended| {
            families
                .iter()
                .any(|family| family.eq_ignore_ascii_case(recommended))
        })
        .collect();
    if found.is_empty() {
        Check::warning(
            CheckId::Fonts,
            "none of the recommended CJK/Cyrillic font families are installed",
        )
        .with_remediation(
            "install Noto Sans CJK JP and a Cyrillic-capable font, \
             or choose an installed family in Settings",
        )
    } else {
        Check::ok(
            CheckId::Fonts,
            format!("recommended font families available: {}", found.join(", ")),
        )
    }
}

fn check_provider(config: &Config) -> Check {
    let engine = config.translation.primary();
    if config.primary_engine_ready() {
        Check::ok(
            CheckId::Translation,
            format!(
                "primary translation engine {} is configured",
                engine.display_name()
            ),
        )
    } else {
        Check::failure(
            CheckId::Translation,
            format!(
                "primary translation engine {} is missing its credential or required configuration",
                engine.display_name()
            ),
        )
        .with_remediation(
            "set the credential or configuration on the Translation page; \
             the doctor makes no network request",
        )
    }
}

fn check_capture_grant(present: bool) -> Check {
    if present {
        Check::warning(
            CheckId::CaptureGrant,
            "a stored capture grant is present; only a capture session can validate it",
        )
        .with_remediation("run `overglot capture` to validate the grant")
    } else {
        Check::warning(
            CheckId::CaptureGrant,
            "no stored capture grant; the next capture will ask for screen-sharing permission",
        )
        .with_remediation("run `overglot capture` once and confirm the system dialog")
    }
}

fn check_outputs(outputs: Result<Vec<OutputInfo>, String>, configured: Option<&str>) -> Check {
    let outputs = match outputs {
        Ok(outputs) if !outputs.is_empty() => outputs,
        Ok(_) => {
            return Check::failure(CheckId::Outputs, "the compositor reported no outputs")
                .with_remediation("run on KDE Plasma Wayland with an active display");
        }
        Err(error) => {
            return Check::failure(
                CheckId::Outputs,
                format!("could not enumerate outputs: {error}"),
            )
            .with_remediation("run on KDE Plasma Wayland with an active display");
        }
    };

    let selected = match configured {
        Some(name) => match outputs.iter().find(|output| output.name() == name) {
            Some(output) => output,
            None => {
                let available = outputs
                    .iter()
                    .map(OutputInfo::name)
                    .collect::<Vec<_>>()
                    .join(", ");
                return Check::failure(
                    CheckId::Outputs,
                    format!(
                        "configured monitor `{name}` is not reported by the compositor \
                         (available: {available})"
                    ),
                )
                .with_remediation(
                    "select the current connector as Game monitor on the Capture page",
                );
            }
        },
        None if outputs.len() == 1 => &outputs[0],
        None => {
            let available = outputs
                .iter()
                .map(OutputInfo::name)
                .collect::<Vec<_>>()
                .join(", ");
            return Check::warning(
                CheckId::Outputs,
                format!(
                    "{} outputs reported and no Game monitor is configured ({available}); \
                     the overlay could target the wrong monitor",
                    outputs.len()
                ),
            )
            .with_remediation("set Game monitor on the Capture page");
        }
    };

    if is_fractional_scale(selected.scale_factor()) {
        Check::warning(
            CheckId::Outputs,
            format!(
                "output {} is {}x{} at fractional scale {:.2}; \
                 the overlay renders at the nearest integer scale",
                selected.name(),
                selected.logical_width(),
                selected.logical_height(),
                selected.scale_factor()
            ),
        )
        .with_remediation("set the monitor scale to 100% or 200% for sharp text")
    } else {
        Check::ok(
            CheckId::Outputs,
            format!(
                "output {} is {}x{} at scale {:.0}",
                selected.name(),
                selected.logical_width(),
                selected.logical_height(),
                selected.scale_factor()
            ),
        )
    }
}

fn is_fractional_scale(scale: f64) -> bool {
    (scale - scale.round()).abs() > 0.01
}

fn check_layer_shell(probe: Result<(), String>) -> Check {
    match probe {
        Ok(()) => Check::ok(
            CheckId::LayerShell,
            "wl_compositor and zwlr_layer_shell_v1 are available",
        ),
        Err(error) => Check::failure(
            CheckId::LayerShell,
            format!("layer-shell is unavailable: {error}"),
        )
        .with_remediation("use KDE Plasma Wayland, which provides zwlr_layer_shell_v1"),
    }
}

fn check_overlay(
    mode: OverlayMode,
    placement: OverlayPlacement,
    exclusion: &CaptureExclusionState,
) -> Check {
    let needs_exclusion = mode == OverlayMode::InPlace || !placement.is_adjacent();
    if !needs_exclusion {
        return Check::ok(
            CheckId::Overlay,
            format!(
                "{} with {} placement does not need KWin capture exclusion",
                mode.as_str(),
                placement.as_str()
            ),
        );
    }
    if exclusion.is_ready() {
        Check::ok(
            CheckId::Overlay,
            format!(
                "KWin capture exclusion is available for {} with {} placement",
                mode.as_str(),
                placement.as_str()
            ),
        )
    } else {
        Check::failure(
            CheckId::Overlay,
            format!(
                "{} with {} placement requires KWin capture exclusion: {}",
                mode.as_str(),
                placement.as_str(),
                exclusion.message()
            ),
        )
        .with_remediation("switch to Panel with Below or Above, or enable KWin scripting")
    }
}

/// Runs an external command with fixed arguments. Tests inject a fake so the
/// GStreamer check never depends on the host toolchain.
pub trait CommandRunner: Send + Sync {
    /// Returns whether the command exited successfully, or why it could not
    /// be started.
    fn run(&self, program: &str, args: &[&str]) -> Result<bool, String>;
}

struct ProcessCommandRunner;

impl CommandRunner for ProcessCommandRunner {
    fn run(&self, program: &str, args: &[&str]) -> Result<bool, String> {
        std::process::Command::new(program)
            .args(args)
            .output()
            .map(|output| output.status.success())
            .map_err(|error| error.to_string())
    }
}

fn session_bus_name_has_owner(name: &str) -> Result<bool, String> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|error| error.to_string())?;
    let _guard = runtime.enter();
    let connection = zbus::blocking::Connection::session().map_err(|error| error.to_string())?;
    let reply = connection
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &(name,),
        )
        .map_err(|error| error.to_string())?;
    reply
        .body()
        .deserialize::<bool>()
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use std::{
        fs,
        sync::atomic::{AtomicUsize, Ordering},
        time::Duration,
    };

    use overglot_core::{EngineKind, OutputInfo, OverlayMode, OverlayPlacement, SecretString};
    use overglot_ocr::{
        lexicon_install::{LexiconInstaller, LexiconManifest},
        models::{ModelFile, ModelManager, ModelManifest, ModelStatus},
    };
    use overglot_settings::Config;
    use tempfile::TempDir;

    use super::*;

    const DET_SHA: &str = "3c2d493a01a75bfecc82d86ceb180a1318d50f3ec9ae1a8ca9eca8d26e527906";
    const REC_SHA: &str = "0f72da6438d1bc93e78c96a616f0b7dc7ba024072932db8655b467142f798420";
    const ALL_OK: [CheckStatus; 12] = [CheckStatus::Ok; 12];

    fn capabilities(session: &str, desktop: &str) -> SessionCapabilities {
        crate::backends::probe_from_values(session, desktop)
    }

    fn fake_all(status: CheckStatus) -> FakeProbes {
        FakeProbes {
            checks: CheckId::ORDER
                .into_iter()
                .map(|id| Check::new(id, status, format!("{} result", id.as_str())))
                .collect(),
            hang: None,
        }
    }

    #[test]
    fn check_ids_and_order_are_stable() {
        assert_eq!(
            CheckId::ORDER.map(CheckId::as_str),
            [
                "session",
                "portal",
                "gstreamer",
                "config",
                "ocr-models",
                "lexicon",
                "fonts",
                "translation",
                "capture-grant",
                "outputs",
                "layer-shell",
                "overlay",
            ]
        );
    }

    #[test]
    fn all_pass_report_exits_zero() {
        let report = run_with(fake_all(CheckStatus::Ok), Duration::from_secs(1));
        assert_eq!(report.failures(), 0);
        assert_eq!(report.warnings(), 0);
        assert_eq!(report.exit_code(), 0);
        assert_eq!(
            report
                .checks()
                .iter()
                .map(|check| check.status)
                .collect::<Vec<_>>(),
            ALL_OK.to_vec()
        );
    }

    #[test]
    fn warning_only_report_exits_zero() {
        let report = run_with(fake_all(CheckStatus::Warning), Duration::from_secs(1));
        assert_eq!(report.failures(), 0);
        assert_eq!(report.warnings(), 12);
        assert_eq!(report.exit_code(), 0);
    }

    #[test]
    fn failure_report_exits_one() {
        let report = run_with(fake_all(CheckStatus::Failure), Duration::from_secs(1));
        assert_eq!(report.failures(), 12);
        assert_eq!(report.exit_code(), 1);
    }

    #[test]
    fn unsupported_arguments_are_an_argument_error() {
        assert!(run(&["--json".into()]).is_err());
        assert!(run(&["extra".into()]).is_err());
    }

    #[test]
    fn a_hung_probe_times_out_and_later_checks_still_run() {
        let report = run_with(
            FakeProbes {
                checks: Vec::new(),
                hang: Some(CheckId::Portal),
            },
            Duration::from_millis(20),
        );
        assert_eq!(report.checks().len(), CheckId::ORDER.len());
        let portal = report
            .checks()
            .iter()
            .find(|check| check.id == CheckId::Portal)
            .expect("portal result");
        assert_eq!(portal.status, CheckStatus::Failure);
        assert!(portal.message.contains("timed out"), "{}", portal.message);
        assert!(
            report
                .checks()
                .iter()
                .find(|check| check.id == CheckId::Overlay)
                .is_some_and(|check| check.status == CheckStatus::Ok)
        );
    }

    #[test]
    fn rendering_is_stable_and_includes_remediation() {
        let report = DoctorReport::new(vec![
            Check::ok(CheckId::Session, "KDE Plasma Wayland"),
            Check::failure(CheckId::Gstreamer, "missing plugin fdsink")
                .with_remediation("install the GStreamer base plugins"),
        ]);
        assert_eq!(
            report.render(&RedactionRegistry::new()),
            "[ok]       session       KDE Plasma Wayland\n\
             [failure]  gstreamer     missing plugin fdsink\n\
             \x20          fix           install the GStreamer base plugins\n\
             doctor: 2 check(s), 1 ok, 0 warning(s), 1 failure(s)\n"
        );
    }

    #[test]
    fn rendered_messages_and_remediation_are_redacted() {
        let redactions = RedactionRegistry::new();
        redactions.add("sk-very-secret");
        redactions.add("portal-token");
        let report = DoctorReport::new(vec![
            Check::ok(CheckId::Translation, "key sk-very-secret is configured"),
            Check::warning(CheckId::CaptureGrant, "token portal-token is present")
                .with_remediation("replace portal-token"),
        ]);
        let output = report.render(&redactions);
        assert!(!output.contains("sk-very-secret"), "{output}");
        assert!(!output.contains("portal-token"), "{output}");
        assert_eq!(output.matches("[REDACTED]").count(), 3);
    }

    #[test]
    fn kde_wayland_session_passes_and_x11_fails_with_remediation() {
        let check = check_session(&capabilities("wayland", "KDE"));
        assert_eq!(check.status, CheckStatus::Ok);
        assert_eq!(check.message, "KDE Plasma Wayland");

        let check = check_session(&capabilities("x11", "KDE"));
        assert_eq!(check.status, CheckStatus::Failure);
        let remediation = check.remediation.expect("remediation");
        assert!(remediation.contains("Wayland"), "{remediation}");
    }

    #[test]
    fn unsupported_session_does_not_probe_the_portal() {
        let calls = AtomicUsize::new(0);
        let check = check_portal(&capabilities("x11", "KDE"), |_| {
            calls.fetch_add(1, Ordering::Relaxed);
            Ok(true)
        });
        assert_eq!(check.status, CheckStatus::Failure);
        assert_eq!(calls.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn portal_fixtures_map_to_expected_statuses() {
        let kde = capabilities("wayland", "KDE");

        let check = check_portal(&kde, |_| Ok(true));
        assert_eq!(check.status, CheckStatus::Ok);

        let check = check_portal(&kde, |name| Ok(name != PORTAL_SERVICE));
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains(PORTAL_SERVICE), "{}", check.message);

        let check = check_portal(&kde, |name| Ok(name != KDE_SCREENCAST_SERVICE));
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(
            check.message.contains(KDE_SCREENCAST_SERVICE),
            "{}",
            check.message
        );

        let check = check_portal(&kde, |_| Err("no bus".into()));
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains("no bus"), "{}", check.message);
    }

    #[test]
    fn gstreamer_fake_covers_present_missing_executable_and_missing_plugin() {
        let present = FakeRunner::new(true);
        assert_eq!(check_gstreamer(&present).status, CheckStatus::Ok);

        let missing_tool = FakeRunner::new(true).without_executable("gst-launch-1.0");
        let check = check_gstreamer(&missing_tool);
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(
            check.message.contains("gst-launch-1.0"),
            "{}",
            check.message
        );
        assert!(
            check
                .remediation
                .expect("remediation")
                .contains("GStreamer"),
            "remediation names the package family"
        );

        let missing_plugin = FakeRunner::new(true).without_plugin("fdsink");
        let check = check_gstreamer(&missing_plugin);
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains("fdsink"), "{}", check.message);
        assert!(!check.message.contains("videorate"), "{}", check.message);
    }

    #[test]
    fn config_warnings_and_unconfirmed_setup_warn_without_failing() {
        let mut config = Config::default();
        config.setup.region_confirmed = true;
        config.setup.languages_confirmed = true;
        let check = check_config(&config, &[]);
        assert_eq!(check.status, CheckStatus::Ok);

        let check = check_config(&config, &["pipeline.similarity: out of range".into()]);
        assert_eq!(check.status, CheckStatus::Warning);
        assert!(check.message.contains("pipeline.similarity"));
        assert!(check.message.contains("parsed values are in use"));

        config.setup.region_confirmed = false;
        let check = check_config(&config, &[]);
        assert_eq!(check.status, CheckStatus::Warning);
        assert!(
            check.message.contains("Subtitle region"),
            "{}",
            check.message
        );
    }

    #[test]
    fn model_fixtures_map_missing_partial_corrupt_and_ready() {
        let dir = TempDir::new().expect("tempdir");
        let files = [
            ("det.onnx", b"det".as_slice(), DET_SHA),
            ("rec.onnx", b"rec!".as_slice(), REC_SHA),
        ];
        let manifest = test_manifest(&files);
        let manager = ModelManager::new(dir.path(), manifest);

        assert_eq!(manager.status(), ModelStatus::Missing);
        assert_eq!(
            check_models(Ok(manager.clone())).status,
            CheckStatus::Failure
        );

        fs::create_dir_all(dir.path().join("ppocr-v6")).expect("model dir");
        fs::write(dir.path().join("ppocr-v6/det.onnx"), b"det").expect("partial");
        assert_eq!(manager.status(), ModelStatus::Partial);
        assert_eq!(
            check_models(Ok(manager.clone())).status,
            CheckStatus::Failure
        );

        fs::write(dir.path().join("ppocr-v6/det.onnx"), b"wrong-size").expect("corrupt");
        assert!(matches!(manager.status(), ModelStatus::Corrupt { .. }));
        assert_eq!(
            check_models(Ok(manager.clone())).status,
            CheckStatus::Failure
        );

        fs::write(dir.path().join("ppocr-v6/det.onnx"), b"det").expect("det");
        fs::write(dir.path().join("ppocr-v6/rec.onnx"), b"rec!").expect("rec");
        assert_eq!(manager.status(), ModelStatus::Ready);
        assert_eq!(check_models(Ok(manager)).status, CheckStatus::Ok);
    }

    #[test]
    fn invalid_model_manifest_is_a_failure() {
        let check = check_models(Err("bad manifest".into()));
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains("bad manifest"));
    }

    #[test]
    fn lexicon_fixtures_warn_when_missing_and_pass_when_ready() {
        let dir = TempDir::new().expect("tempdir");
        let manifest = LexiconManifest {
            artifact_url: "https://example.test/hunspell.zip".into(),
            artifact_aff: "en_US.aff".into(),
            artifact_dic: "en_US.dic".into(),
            size: 3,
            sha256: "4a70fe9aa6436e02c2dea340fbd1e352e4ef2d8ce6ca52ad25d4b95471fc8bf2".into(),
        };
        let make_installer = || LexiconInstaller::new(dir.path(), manifest.clone());
        let installer = make_installer();
        assert!(!installer.verify());
        assert_eq!(
            check_lexicon(Ok(make_installer())).status,
            CheckStatus::Warning
        );

        fs::write(dir.path().join("hunspell.zip"), b"zip").expect("archive");
        fs::write(dir.path().join("en_US.aff"), b"aff").expect("aff");
        fs::write(dir.path().join("en_US.dic"), b"dic").expect("dic");
        assert!(installer.verify());
        assert_eq!(check_lexicon(Ok(installer)).status, CheckStatus::Ok);
    }

    #[test]
    fn fonts_fixtures_cover_configured_and_recommended_families() {
        let families = vec!["DejaVu Sans".to_owned(), "Noto Sans CJK JP".to_owned()];

        assert_eq!(
            check_fonts(&families, Some("noto sans cjk jp")).status,
            CheckStatus::Ok
        );
        assert_eq!(check_fonts(&families, None).status, CheckStatus::Ok);

        let check = check_fonts(&families, Some("Missing Family"));
        assert_eq!(check.status, CheckStatus::Warning);
        assert!(check.message.contains("Missing Family"));
        assert!(check.message.contains("falls back"));

        assert_eq!(check_fonts(&[], None).status, CheckStatus::Warning);
    }

    #[test]
    fn provider_check_uses_local_configuration_only() {
        let mut config = Config::default();
        config.translation.openai.api_key = Some(SecretString::new("sk-configured"));
        assert_eq!(check_provider(&config).status, CheckStatus::Ok);

        config.translation.engines = vec![EngineKind::Deepl];
        config.translation.deepl.api_key = None;
        let check = check_provider(&config);
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains(EngineKind::Deepl.display_name()));
        assert!(
            check
                .remediation
                .expect("remediation")
                .contains("no network request")
        );
    }

    #[test]
    fn grant_fixtures_report_presence_without_claiming_validity() {
        let present = check_capture_grant(true);
        assert_eq!(present.status, CheckStatus::Warning);
        assert!(
            present
                .message
                .contains("only a capture session can validate it")
        );
        assert!(!present.message.contains("is valid"));

        let missing = check_capture_grant(false);
        assert_eq!(missing.status, CheckStatus::Warning);
        assert!(missing.message.contains("no stored capture grant"));
    }

    fn output(name: &str, width: u32, height: u32, scale: f64) -> OutputInfo {
        OutputInfo::new(name, width, height, scale).expect("output")
    }

    #[test]
    fn output_fixtures_cover_configured_missing_ambiguous_and_fractional() {
        let outputs = vec![
            output("DP-1", 1920, 1080, 1.0),
            output("HDMI-A-1", 1920, 1080, 1.0),
        ];

        let check = check_outputs(Ok(outputs.clone()), Some("DP-1"));
        assert_eq!(check.status, CheckStatus::Ok);
        assert!(check.message.contains("DP-1"));

        let check = check_outputs(Ok(outputs.clone()), Some("DP-2"));
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains("DP-2"));
        assert!(check.message.contains("available: DP-1, HDMI-A-1"));

        let check = check_outputs(Ok(outputs), None);
        assert_eq!(check.status, CheckStatus::Warning);
        assert!(check.message.contains("no Game monitor is configured"));

        let fractional = vec![output("DP-1", 1707, 960, 1.5)];
        let check = check_outputs(Ok(fractional), Some("DP-1"));
        assert_eq!(check.status, CheckStatus::Warning);
        assert!(check.message.contains("fractional scale 1.50"));
    }

    #[test]
    fn output_query_failure_is_a_failure() {
        let check = check_outputs(Err("no Wayland".into()), None);
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains("no Wayland"));
    }

    #[test]
    fn layer_shell_mapping_handles_success_and_failure() {
        assert_eq!(check_layer_shell(Ok(())).status, CheckStatus::Ok);

        let check = check_layer_shell(Err("missing zwlr_layer_shell_v1".into()));
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains("zwlr_layer_shell_v1"));
    }

    #[test]
    fn overlay_fixtures_require_exclusion_only_for_overlapping_profiles() {
        let ready = CaptureExclusionState::Ready;
        let unavailable = CaptureExclusionState::Unavailable("KWin is not running".into());

        assert_eq!(
            check_overlay(OverlayMode::Panel, OverlayPlacement::Below, &unavailable).status,
            CheckStatus::Ok
        );
        assert_eq!(
            check_overlay(OverlayMode::Panel, OverlayPlacement::Above, &unavailable).status,
            CheckStatus::Ok
        );

        for placement in [OverlayPlacement::Overlay, OverlayPlacement::Manual] {
            let check = check_overlay(OverlayMode::Panel, placement, &unavailable);
            assert_eq!(check.status, CheckStatus::Failure, "{placement:?}");
            assert!(check.message.contains("KWin is not running"));
        }

        let check = check_overlay(OverlayMode::InPlace, OverlayPlacement::Below, &unavailable);
        assert_eq!(check.status, CheckStatus::Failure);
        assert!(check.message.contains("in_place"));

        assert_eq!(
            check_overlay(OverlayMode::InPlace, OverlayPlacement::Below, &ready).status,
            CheckStatus::Ok
        );
    }

    struct FakeProbes {
        checks: Vec<Check>,
        hang: Option<CheckId>,
    }

    impl Probes for FakeProbes {
        fn probe(&self, id: CheckId) -> Check {
            if self.hang == Some(id) {
                std::thread::sleep(Duration::from_millis(200));
            }
            self.checks
                .iter()
                .find(|check| check.id == id)
                .cloned()
                .unwrap_or_else(|| Check::ok(id, "ok"))
        }
    }

    struct FakeRunner {
        plugins: Vec<&'static str>,
        executables: Vec<&'static str>,
    }

    impl FakeRunner {
        fn new(all: bool) -> Self {
            Self {
                plugins: if all {
                    GSTREAMER_PLUGINS.to_vec()
                } else {
                    Vec::new()
                },
                executables: if all {
                    vec!["gst-launch-1.0", "gst-inspect-1.0"]
                } else {
                    Vec::new()
                },
            }
        }

        fn without_plugin(mut self, plugin: &'static str) -> Self {
            self.plugins.retain(|candidate| *candidate != plugin);
            self
        }

        fn without_executable(mut self, program: &'static str) -> Self {
            self.executables.retain(|candidate| *candidate != program);
            self
        }
    }

    impl CommandRunner for FakeRunner {
        fn run(&self, program: &str, args: &[&str]) -> Result<bool, String> {
            if !self.executables.contains(&program) {
                return Err("not found".into());
            }
            if args == ["--version"] {
                return Ok(true);
            }
            Ok(args
                .first()
                .is_some_and(|plugin| self.plugins.contains(plugin)))
        }
    }

    fn test_manifest(files: &[(&str, &[u8], &str)]) -> ModelManifest {
        ModelManifest {
            version: 1,
            engine: "ppocr-v6".into(),
            files: files
                .iter()
                .map(|(dest, bytes, sha256)| ModelFile {
                    dest: (*dest).into(),
                    url: format!("https://example.test/{dest}"),
                    sha256: (*sha256).into(),
                    size: bytes.len() as u64,
                })
                .collect(),
        }
    }
}
