//! KWin capture exclusion for overlay surfaces.
//!
//! KWin exposes a writable `Window.excludeFromCapture` property through its
//! scripting API. The bridge loads a small script that marks every window of
//! this process, reports the marked geometry back over a private session-bus
//! service, and unloads everything when the bridge stops. The runtime uses the
//! reports to hold an overlapping panel's first draw until KWin confirms that
//! the surface cannot be captured.

use std::{
    fs,
    path::PathBuf,
    process,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

use overglot_core::{Wake, WakingSender};
use thiserror::Error;
use tracing::{info, warn};
use zbus::{blocking::Connection, interface};

pub const SERVICE_PREFIX: &str = "org.overglot.CaptureExclusion";
pub const INTERFACE_NAME: &str = "org.overglot.CaptureExclusion";
const KWIN_BUS: &str = "org.kde.KWin";
const SCRIPTING_PATH: &str = "/Scripting";
const SCRIPTING_INTERFACE: &str = "org.kde.kwin.Scripting";
const SCRIPT_INTERFACE: &str = "org.kde.kwin.Script";
const READY_TIMEOUT: Duration = Duration::from_secs(2);
const REPORT_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CaptureExclusionState {
    Unavailable(String),
    Ready,
    Failed(String),
}

impl CaptureExclusionState {
    pub fn is_ready(&self) -> bool {
        matches!(self, Self::Ready)
    }

    pub fn message(&self) -> &str {
        match self {
            Self::Unavailable(reason) => reason,
            Self::Ready => "overlay capture exclusion is available",
            Self::Failed(reason) => reason,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExclusionReport {
    pub pid: i32,
    pub excluded: bool,
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

#[derive(Debug)]
enum BridgeEvent {
    Ready,
    Report {
        sequence: u64,
        report: ExclusionReport,
    },
    Unsupported(String),
}

#[derive(Debug, Error)]
pub enum KwinError {
    #[error("the session bus is unavailable: {0}")]
    Bus(String),
    #[error("KWin scripting is unavailable: {0}")]
    Scripting(String),
    #[error("overlay capture exclusion is unavailable: {0}")]
    Unavailable(String),
    #[error("the capture-exclusion script timed out")]
    Timeout,
    #[error("filesystem error: {0}")]
    Io(#[from] std::io::Error),
}

struct ExclusionService {
    events: WakingSender<BridgeEvent>,
    sequence: Arc<AtomicU64>,
}

#[interface(name = "org.overglot.CaptureExclusion")]
impl ExclusionService {
    fn ready(&self) {
        let _ = self.events.send(BridgeEvent::Ready);
    }

    fn report(&self, pid: i32, excluded: bool, x: i32, y: i32, width: i32, height: i32) {
        let sequence = self.sequence.fetch_add(1, Ordering::Relaxed) + 1;
        let _ = self.events.send(BridgeEvent::Report {
            sequence,
            report: ExclusionReport {
                pid,
                excluded,
                x,
                y,
                width,
                height,
            },
        });
    }

    fn unsupported(&self, reason: String) {
        let _ = self.events.send(BridgeEvent::Unsupported(reason));
    }
}

/// A loaded KWin exclusion script and its private callback service.
pub struct KwinCaptureExclusion {
    plugin_name: String,
    script_path: PathBuf,
    connection: Option<Connection>,
    runtime: Option<tokio::runtime::Runtime>,
    events: Receiver<BridgeEvent>,
    reports: Arc<AtomicU64>,
    state: CaptureExclusionState,
}

impl KwinCaptureExclusion {
    /// Checks that KWin is present without loading a script.
    pub fn probe() -> CaptureExclusionState {
        let runtime = match tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
        {
            Ok(runtime) => runtime,
            Err(error) => {
                return CaptureExclusionState::Unavailable(format!(
                    "could not start the D-Bus runtime: {error}"
                ));
            }
        };
        let _guard = runtime.enter();
        match Connection::session() {
            Ok(connection) => match kwin_owner(&connection) {
                Ok(true) => CaptureExclusionState::Ready,
                Ok(false) => CaptureExclusionState::Unavailable(
                    "KWin is not running; overlapping overlay placement needs KWin capture exclusion"
                        .into(),
                ),
                Err(error) => CaptureExclusionState::Unavailable(error.to_string()),
            },
            Err(error) => CaptureExclusionState::Unavailable(format!(
                "the session bus is unavailable ({error}); overlapping overlay placement needs KWin capture exclusion"
            )),
        }
    }

    /// Loads the KWin script and waits until KWin confirms that scripting is
    /// running. The first report for a surface arrives after its creation.
    pub fn start() -> Result<Self, KwinError> {
        Self::start_with_wake(Wake::default())
    }

    pub fn start_with_wake(wake: Wake) -> Result<Self, KwinError> {
        let pid = process::id();
        let service_name = service_name(pid);
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or_default();
        let plugin_name = format!("overglot-capture-exclusion-{pid}-{nonce}");
        let script_path = script_path(pid)?;
        let script = kwin_script(pid, &service_name);
        fs::write(&script_path, script)?;
        restrict_file(&script_path);

        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()
            .map_err(|error| KwinError::Bus(error.to_string()))?;
        let _guard = runtime.enter();
        let connection =
            Connection::session().map_err(|error| KwinError::Bus(error.to_string()))?;
        if !kwin_owner(&connection).map_err(KwinError::Bus)? {
            let _ = fs::remove_file(&script_path);
            return Err(KwinError::Unavailable(
                "KWin is not running; overlapping overlay placement needs KWin capture exclusion"
                    .into(),
            ));
        }

        let (events_tx, events_rx) = mpsc::channel();
        let report_sequence = Arc::new(AtomicU64::new(0));
        let service = ExclusionService {
            events: WakingSender::new(events_tx, wake),
            sequence: Arc::clone(&report_sequence),
        };
        connection
            .object_server()
            .at("/", service)
            .map_err(|error| KwinError::Bus(error.to_string()))?;
        connection
            .request_name(service_name.as_str())
            .map_err(|error| KwinError::Bus(error.to_string()))?;

        let script_id = load_script(&connection, &script_path, &plugin_name)?;
        run_script(&connection, script_id)?;

        let deadline = Instant::now() + READY_TIMEOUT;
        let mut reports = 0;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                unload(&connection, &plugin_name);
                let _ = fs::remove_file(&script_path);
                return Err(KwinError::Timeout);
            }
            match events_rx.recv_timeout(remaining) {
                Ok(BridgeEvent::Ready) => break,
                Ok(BridgeEvent::Unsupported(reason)) => {
                    unload(&connection, &plugin_name);
                    let _ = fs::remove_file(&script_path);
                    return Err(KwinError::Unavailable(reason));
                }
                Ok(BridgeEvent::Report { .. }) => reports += 1,
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    unload(&connection, &plugin_name);
                    let _ = fs::remove_file(&script_path);
                    return Err(KwinError::Timeout);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    unload(&connection, &plugin_name);
                    let _ = fs::remove_file(&script_path);
                    return Err(KwinError::Unavailable(
                        "the capture-exclusion callback service stopped".into(),
                    ));
                }
            }
        }

        info!(
            script = %script_path.display(),
            reports,
            "KWin capture-exclusion script loaded"
        );
        drop(_guard);
        Ok(Self {
            plugin_name,
            script_path,
            connection: Some(connection),
            runtime: Some(runtime),
            events: events_rx,
            reports: report_sequence,
            state: CaptureExclusionState::Ready,
        })
    }

    pub fn state(&self) -> &CaptureExclusionState {
        &self.state
    }

    pub fn report_count(&self) -> u64 {
        self.reports.load(Ordering::Relaxed)
    }

    /// Waits for a new report after `mark` whose window is excluded. KWin
    /// reports every window of this process, so the runtime records the count
    /// before creating a surface and waits for the next report.
    /// Drains already-arrived reports without blocking. Returns `None` when
    /// KWin has not confirmed a matching report yet.
    pub fn try_exclusion_since(&mut self, mark: u64) -> Result<Option<ExclusionReport>, KwinError> {
        loop {
            match self.events.try_recv() {
                Ok(BridgeEvent::Report { sequence, report }) => {
                    if sequence <= mark {
                        continue;
                    }
                    tracing::debug!(
                        pid = report.pid,
                        excluded = report.excluded,
                        x = report.x,
                        y = report.y,
                        width = report.width,
                        height = report.height,
                        "KWin capture-exclusion report"
                    );
                    if report.excluded && report.pid == process::id() as i32 {
                        return Ok(Some(report));
                    }
                }
                Ok(BridgeEvent::Ready) => {}
                Ok(BridgeEvent::Unsupported(reason)) => {
                    self.state = CaptureExclusionState::Unavailable(reason.clone());
                    return Err(KwinError::Unavailable(reason));
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(None),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.state = CaptureExclusionState::Failed(
                        "the capture-exclusion callback service stopped".into(),
                    );
                    return Err(KwinError::Unavailable(
                        "the capture-exclusion callback service stopped".into(),
                    ));
                }
            }
        }
    }

    /// Drains bridge events without waiting and reports only whether the
    /// exclusion service is still alive.
    pub fn check_health(&mut self) -> Result<(), KwinError> {
        loop {
            match self.events.try_recv() {
                Ok(BridgeEvent::Report { .. } | BridgeEvent::Ready) => {}
                Ok(BridgeEvent::Unsupported(reason)) => {
                    self.state = CaptureExclusionState::Unavailable(reason.clone());
                    return Err(KwinError::Unavailable(reason));
                }
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.state = CaptureExclusionState::Failed(
                        "the capture-exclusion callback service stopped".into(),
                    );
                    return Err(KwinError::Unavailable(
                        "the capture-exclusion callback service stopped".into(),
                    ));
                }
            }
        }
    }

    pub fn wait_for_exclusion_since(&mut self, mark: u64) -> Result<ExclusionReport, KwinError> {
        let deadline = Instant::now() + REPORT_TIMEOUT;
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                self.state = CaptureExclusionState::Failed(
                    "KWin did not confirm overlay capture exclusion".into(),
                );
                return Err(KwinError::Timeout);
            }
            match self.events.recv_timeout(remaining) {
                Ok(BridgeEvent::Report { sequence, report }) => {
                    if sequence <= mark {
                        continue;
                    }
                    tracing::debug!(
                        pid = report.pid,
                        excluded = report.excluded,
                        x = report.x,
                        y = report.y,
                        width = report.width,
                        height = report.height,
                        "KWin capture-exclusion report"
                    );
                    if report.excluded && report.pid == process::id() as i32 {
                        return Ok(report);
                    }
                }
                Ok(BridgeEvent::Ready) => {}
                Ok(BridgeEvent::Unsupported(reason)) => {
                    self.state = CaptureExclusionState::Unavailable(reason.clone());
                    return Err(KwinError::Unavailable(reason));
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {
                    self.state = CaptureExclusionState::Failed(
                        "KWin did not confirm overlay capture exclusion".into(),
                    );
                    return Err(KwinError::Timeout);
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => {
                    self.state = CaptureExclusionState::Failed(
                        "the capture-exclusion callback service stopped".into(),
                    );
                    return Err(KwinError::Unavailable(
                        "the capture-exclusion callback service stopped".into(),
                    ));
                }
            }
        }
    }

    pub fn stop(&mut self) {
        if let Some(connection) = self.connection.take() {
            unload(&connection, &self.plugin_name);
        }
        let _ = fs::remove_file(&self.script_path);
        self.runtime = None;
        self.state = CaptureExclusionState::Unavailable("capture exclusion stopped".into());
    }
}

impl Drop for KwinCaptureExclusion {
    fn drop(&mut self) {
        self.stop();
    }
}

fn kwin_owner(connection: &Connection) -> Result<bool, String> {
    let reply = connection
        .call_method(
            Some("org.freedesktop.DBus"),
            "/org/freedesktop/DBus",
            Some("org.freedesktop.DBus"),
            "NameHasOwner",
            &(KWIN_BUS,),
        )
        .map_err(|error| error.to_string())?;
    reply
        .body()
        .deserialize::<bool>()
        .map_err(|error| error.to_string())
}

fn load_script(
    connection: &Connection,
    path: &PathBuf,
    plugin_name: &str,
) -> Result<i32, KwinError> {
    let path = path.to_string_lossy();
    let reply = connection
        .call_method(
            Some(KWIN_BUS),
            SCRIPTING_PATH,
            Some(SCRIPTING_INTERFACE),
            "loadScript",
            &(path.as_ref(), plugin_name),
        )
        .map_err(|error| KwinError::Scripting(error.to_string()))?;
    reply
        .body()
        .deserialize::<i32>()
        .map_err(|error| KwinError::Scripting(error.to_string()))
}

fn run_script(connection: &Connection, id: i32) -> Result<(), KwinError> {
    connection
        .call_method(
            Some(KWIN_BUS),
            format!("/Scripting/Script{id}"),
            Some(SCRIPT_INTERFACE),
            "run",
            &(),
        )
        .map(|_| ())
        .map_err(|error| KwinError::Scripting(error.to_string()))
}

fn unload(connection: &Connection, plugin_name: &str) {
    if let Err(error) = connection.call_method(
        Some(KWIN_BUS),
        SCRIPTING_PATH,
        Some(SCRIPTING_INTERFACE),
        "unloadScript",
        &(plugin_name,),
    ) {
        warn!(%error, plugin = %plugin_name, "could not unload the KWin capture-exclusion script");
    }
}

pub fn service_name(pid: u32) -> String {
    format!("{SERVICE_PREFIX}.p{pid}")
}

fn script_path(pid: u32) -> Result<PathBuf, KwinError> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(std::env::temp_dir);
    let dir = base.join("overglot");
    fs::create_dir_all(&dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = fs::set_permissions(&dir, fs::Permissions::from_mode(0o700));
    }
    Ok(dir.join(format!("capture-exclusion-{pid}.js")))
}

#[cfg(unix)]
fn restrict_file(path: &std::path::Path) {
    use std::os::unix::fs::PermissionsExt;
    let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o600));
}

#[cfg(not(unix))]
fn restrict_file(_path: &std::path::Path) {}

/// Generates the KWin script. Kept pure so its contract is unit-testable.
pub fn kwin_script(pid: u32, service: &str) -> String {
    format!(
        r#"const targetPid = {pid};
const service = "{service}";
const path = "/";
const iface = "{INTERFACE_NAME}";

function mark(win) {{
    if (!win || win.pid !== targetPid) {{
        return;
    }}
    if (typeof win.excludeFromCapture === "undefined") {{
        callDBus(service, path, iface, "Unsupported",
            "KWin does not expose Window.excludeFromCapture");
        return;
    }}
    win.excludeFromCapture = true;
    const g = win.frameGeometry;
    callDBus(service, path, iface, "Report", targetPid,
        win.excludeFromCapture === true,
        Math.round(g.x), Math.round(g.y),
        Math.round(g.width), Math.round(g.height));
}}

workspace.windowAdded.connect(mark);
workspace.stackingOrder.forEach(mark);
callDBus(service, path, iface, "Ready");
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn script_embeds_the_process_and_service() {
        let script = kwin_script(1234, "org.overglot.CaptureExclusion.p1234");
        assert!(script.contains("const targetPid = 1234;"));
        assert!(script.contains("org.overglot.CaptureExclusion.p1234"));
        assert!(script.contains("win.excludeFromCapture = true"));
        assert!(script.contains("workspace.windowAdded.connect(mark)"));
        assert!(script.contains("callDBus(service, path, iface, \"Report\""));
    }

    #[test]
    fn service_name_is_valid_and_process_unique() {
        assert_eq!(service_name(1234), "org.overglot.CaptureExclusion.p1234");
        assert_ne!(service_name(1), service_name(2));
    }

    #[test]
    fn stale_report_does_not_satisfy_a_new_mark() {
        let report = ExclusionReport {
            pid: process::id() as i32,
            excluded: true,
            x: 0,
            y: 0,
            width: 100,
            height: 20,
        };
        let (sender, events) = mpsc::channel();
        sender
            .send(BridgeEvent::Report {
                sequence: 1,
                report: report.clone(),
            })
            .unwrap();
        let reports = Arc::new(AtomicU64::new(1));
        let mut bridge = KwinCaptureExclusion {
            plugin_name: String::new(),
            script_path: PathBuf::new(),
            connection: None,
            runtime: None,
            events,
            reports: Arc::clone(&reports),
            state: CaptureExclusionState::Ready,
        };
        let mark = bridge.report_count();

        assert_eq!(
            bridge
                .try_exclusion_since(mark)
                .expect("stale report is drained"),
            None
        );

        reports.store(2, Ordering::Relaxed);
        sender
            .send(BridgeEvent::Report {
                sequence: 2,
                report: report.clone(),
            })
            .unwrap();
        assert_eq!(
            bridge
                .try_exclusion_since(mark)
                .expect("new report is accepted"),
            Some(report)
        );
    }

    #[test]
    fn unavailable_state_carries_an_actionable_message() {
        let state = CaptureExclusionState::Unavailable(
            "KWin is not running; overlapping overlay placement needs KWin capture exclusion"
                .into(),
        );
        assert!(!state.is_ready());
        assert!(state.message().contains("capture exclusion"));
    }

    #[test]
    #[ignore = "requires a live KWin Wayland session"]
    fn live_kwin_script_loads_and_reports_ready() {
        let mut bridge = KwinCaptureExclusion::start().expect("KWin bridge starts");
        assert!(bridge.state().is_ready());
        bridge.stop();
    }

    #[test]
    #[ignore = "requires a live KWin Wayland session"]
    fn live_kwin_marks_a_layer_shell_surface_as_excluded() {
        use overglot_core::{
            OutputInfo, OverlayBackend, OverlayPosition, OverlayRequest, OverlayStyle,
            PanelContent, PanelEntry, PixelRect,
        };
        use overglot_overlay::backend::LayerShellOverlayBackend;
        use overglot_overlay::output::query_outputs;

        let output = query_outputs()
            .expect("outputs")
            .into_iter()
            .next()
            .expect("an output");
        let width = output.logical_width().min(800);
        let height = output.logical_height().min(100);
        let request = OverlayRequest::new(
            OutputInfo::new(
                output.name(),
                output.logical_width(),
                output.logical_height(),
                1.0,
            )
            .unwrap(),
            PixelRect::new(10, 10, width, height).unwrap(),
            OverlayStyle::default(),
            OverlayPosition::default(),
        )
        .unwrap();
        let mut bridge = KwinCaptureExclusion::start().expect("KWin bridge starts");
        let mut backend = LayerShellOverlayBackend::new();
        let mut handle = backend.create(request).expect("overlay handle");
        let mark = bridge.report_count();
        handle.require_capture_exclusion(true).unwrap();
        handle
            .show(&PanelContent::new(vec![PanelEntry::current(
                "capture exclusion",
            )]))
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(250));
        while let Some(event) = handle.poll_event() {
            eprintln!("overlay event: {event:?}");
        }
        let report = bridge
            .wait_for_exclusion_since(mark)
            .expect("KWin reports the overlay as excluded");
        assert!(report.excluded, "report: {report:?}");
        handle.destroy();
        bridge.stop();
    }

    #[test]
    #[ignore = "requires a live KWin Wayland session and spectacle"]
    fn live_kwin_exclusion_keeps_the_panel_out_of_a_screenshot() {
        use overglot_core::{
            OutputInfo, OverlayBackend, OverlayPosition, OverlayRequest, OverlayStyle,
            PanelContent, PanelEntry, PixelRect, Rgba,
        };
        use overglot_overlay::backend::LayerShellOverlayBackend;
        use overglot_overlay::output::query_outputs;

        let output = query_outputs()
            .expect("outputs")
            .into_iter()
            .next()
            .expect("an output");
        let green = Rgba([0, 255, 0, 255]);
        let style = OverlayStyle {
            font_size: 20.0,
            max_width_px: 400,
            history_slots: 0,
            slot_lines: 1,
            padding: 8.0,
            text_color: green,
            background: green,
            ..OverlayStyle::default()
        };
        let request = OverlayRequest::new(
            OutputInfo::new(
                output.name(),
                output.logical_width(),
                output.logical_height(),
                1.0,
            )
            .unwrap(),
            PixelRect::new(10, 10, 400, 100).unwrap(),
            style,
            OverlayPosition {
                placement: overglot_core::OverlayPlacement::Manual,
                gap_px: 24,
                manual: Some(overglot_core::ManualPosition { x: 100, y: 100 }),
            },
        )
        .unwrap();
        let mut bridge = KwinCaptureExclusion::start().expect("KWin bridge starts");
        let mut backend = LayerShellOverlayBackend::new();
        let mut handle = backend.create(request).expect("overlay handle");
        let mark = bridge.report_count();
        handle.require_capture_exclusion(true).unwrap();
        handle
            .show(&PanelContent::new(vec![PanelEntry::current("GREEN")]))
            .unwrap();
        bridge
            .wait_for_exclusion_since(mark)
            .expect("KWin reports the overlay as excluded");
        handle.confirm_capture_exclusion().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(500));

        let shot = std::path::Path::new("/tmp/overglot-exclusion-shot.png");
        let _ = std::fs::remove_file(shot);
        let status = std::process::Command::new("spectacle")
            .args(["-b", "-n", "-f", "-o"])
            .arg(shot)
            .status()
            .expect("spectacle runs");
        assert!(status.success(), "spectacle failed");
        for _ in 0..50 {
            if std::fs::metadata(shot).is_ok_and(|metadata| metadata.len() > 1_000) {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        let count = std::process::Command::new("python3")
            .args(["-W", "ignore", "-c"])
            .arg(
                "from PIL import Image; im=Image.open('/tmp/overglot-exclusion-shot.png').convert('RGB'); print(sum(1 for r,g,b in im.getdata() if g>240 and r<20 and b<20))",
            )
            .output()
            .expect("python3 runs");
        let green_pixels: u64 = String::from_utf8_lossy(&count.stdout)
            .trim()
            .parse()
            .unwrap_or_else(|_| {
                panic!(
                    "could not read the screenshot count: stdout={:?} stderr={:?}",
                    String::from_utf8_lossy(&count.stdout),
                    String::from_utf8_lossy(&count.stderr)
                )
            });
        handle.destroy();
        bridge.stop();
        assert!(
            green_pixels < 2_000,
            "the excluded panel leaked {green_pixels} green pixels into the screenshot"
        );
    }
}
