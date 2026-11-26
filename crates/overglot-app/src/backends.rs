//! Session capability probing and backend selection.
//!
//! The registry owns independent capture and overlay providers. Selection
//! validates the session, applies a forced backend or the first supported
//! auto-selected backend, and creates both only after both choices succeed.

use std::fmt;

use overglot_core::{CaptureBackend, OverlayBackend};
use thiserror::Error;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionType {
    Wayland,
    X11,
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compositor {
    Kde,
    OtherWayland,
    X11,
    Unknown,
}

/// What the startup probe observed. The portal and layer-shell flags are
/// optimistic KDE-Wayland assumptions for now; the capture and overlay
/// backends refine them when they connect to their protocols.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionCapabilities {
    pub session_type: SessionType,
    pub compositor: Compositor,
    pub portal_screencast: bool,
    pub layer_shell: bool,
}

impl SessionCapabilities {
    pub fn kde_wayland() -> Self {
        Self {
            session_type: SessionType::Wayland,
            compositor: Compositor::Kde,
            portal_screencast: true,
            layer_shell: true,
        }
    }

    pub fn x11() -> Self {
        Self {
            session_type: SessionType::X11,
            compositor: Compositor::X11,
            portal_screencast: false,
            layer_shell: false,
        }
    }
}

/// Reads the session and desktop from the environment and derives the initial
/// capability profile.
pub fn probe_environment() -> SessionCapabilities {
    let session = std::env::var("XDG_SESSION_TYPE").unwrap_or_default();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    probe_from_values(&session, &desktop)
}

/// Pure capability derivation used by startup and tests.
pub fn probe_from_values(session_type: &str, desktop: &str) -> SessionCapabilities {
    let session_type = match session_type.to_ascii_lowercase().as_str() {
        "wayland" => SessionType::Wayland,
        "x11" => SessionType::X11,
        _ => SessionType::Unknown,
    };
    let is_kde = desktop
        .split(':')
        .any(|part| part.eq_ignore_ascii_case("KDE"));
    let compositor = match session_type {
        SessionType::Wayland if is_kde => Compositor::Kde,
        SessionType::Wayland => Compositor::OtherWayland,
        SessionType::X11 => Compositor::X11,
        SessionType::Unknown => Compositor::Unknown,
    };
    let kde_wayland = session_type == SessionType::Wayland && compositor == Compositor::Kde;
    SessionCapabilities {
        session_type,
        compositor,
        portal_screencast: kde_wayland,
        layer_shell: kde_wayland,
    }
}

/// The result of asking one provider whether it can run in this session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BackendSupport {
    Supported,
    Missing(&'static str),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendKind {
    Capture,
    Overlay,
}

impl fmt::Display for BackendKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Capture => f.write_str("capture"),
            Self::Overlay => f.write_str("overlay"),
        }
    }
}

pub trait CaptureBackendProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn supports(&self, capabilities: &SessionCapabilities) -> BackendSupport;
    fn create(&self) -> Box<dyn CaptureBackend>;
}

pub trait OverlayBackendProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn supports(&self, capabilities: &SessionCapabilities) -> BackendSupport;
    fn create(&self) -> Box<dyn OverlayBackend>;
}

#[derive(Debug, Error, PartialEq, Eq)]
pub enum BackendSelectionError {
    #[error("unsupported session: {0}")]
    UnsupportedSession(String),
    #[error("forced {kind} backend `{name}` is unavailable: missing {missing}")]
    ForcedBackendUnavailable {
        kind: BackendKind,
        name: String,
        missing: String,
    },
    #[error("no supported capture backend for this session")]
    NoCaptureBackend,
    #[error("no supported overlay backend: missing {missing}")]
    MissingOverlayCapability { missing: String },
}

pub struct SelectedBackends {
    capture: Box<dyn CaptureBackend>,
    overlay: Box<dyn OverlayBackend>,
    capture_name: &'static str,
    overlay_name: &'static str,
}

impl fmt::Debug for SelectedBackends {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SelectedBackends")
            .field("capture_name", &self.capture_name)
            .field("overlay_name", &self.overlay_name)
            .finish()
    }
}

impl SelectedBackends {
    pub fn capture_name(&self) -> &'static str {
        self.capture_name
    }

    pub fn overlay_name(&self) -> &'static str {
        self.overlay_name
    }

    pub fn capture(&mut self) -> &mut dyn CaptureBackend {
        self.capture.as_mut()
    }

    pub fn overlay(&mut self) -> &mut dyn OverlayBackend {
        self.overlay.as_mut()
    }
}

#[derive(Default)]
pub struct BackendRegistry {
    capture: Vec<Box<dyn CaptureBackendProvider>>,
    overlay: Vec<Box<dyn OverlayBackendProvider>>,
}

impl BackendRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_capture(&mut self, provider: Box<dyn CaptureBackendProvider>) {
        self.capture.push(provider);
    }

    pub fn register_overlay(&mut self, provider: Box<dyn OverlayBackendProvider>) {
        self.overlay.push(provider);
    }

    /// Selects one capture and one overlay backend.
    ///
    /// A forced backend must be registered and supported; auto selection picks
    /// the first supported provider in registration order. Both choices are
    /// validated before either backend is created, so a missing overlay never
    /// constructs a capture backend.
    pub fn select(
        &self,
        capture_override: Option<&str>,
        overlay_override: Option<&str>,
        capabilities: &SessionCapabilities,
    ) -> Result<SelectedBackends, BackendSelectionError> {
        if capabilities.session_type != SessionType::Wayland {
            return Err(BackendSelectionError::UnsupportedSession(format!(
                "{:?} session (compositor {:?}); only Wayland is supported",
                capabilities.session_type, capabilities.compositor
            )));
        }

        let capture = self.choose_capture(capture_override, capabilities)?;
        let overlay = self.choose_overlay(overlay_override, capabilities)?;

        Ok(SelectedBackends {
            capture_name: capture.name(),
            overlay_name: overlay.name(),
            capture: capture.create(),
            overlay: overlay.create(),
        })
    }

    fn choose_capture<'a>(
        &'a self,
        forced: Option<&str>,
        capabilities: &SessionCapabilities,
    ) -> Result<&'a dyn CaptureBackendProvider, BackendSelectionError> {
        if let Some(name) = forced {
            let provider = self
                .capture
                .iter()
                .find(|provider| provider.name() == name)
                .ok_or_else(|| BackendSelectionError::ForcedBackendUnavailable {
                    kind: BackendKind::Capture,
                    name: name.to_owned(),
                    missing: "backend not registered".into(),
                })?;
            match provider.supports(capabilities) {
                BackendSupport::Supported => Ok(provider.as_ref()),
                BackendSupport::Missing(missing) => {
                    Err(BackendSelectionError::ForcedBackendUnavailable {
                        kind: BackendKind::Capture,
                        name: name.to_owned(),
                        missing: missing.into(),
                    })
                }
            }
        } else {
            self.capture
                .iter()
                .find(|provider| provider.supports(capabilities) == BackendSupport::Supported)
                .map(Box::as_ref)
                .ok_or(BackendSelectionError::NoCaptureBackend)
        }
    }

    fn choose_overlay<'a>(
        &'a self,
        forced: Option<&str>,
        capabilities: &SessionCapabilities,
    ) -> Result<&'a dyn OverlayBackendProvider, BackendSelectionError> {
        if let Some(name) = forced {
            let provider = self
                .overlay
                .iter()
                .find(|provider| provider.name() == name)
                .ok_or_else(|| BackendSelectionError::ForcedBackendUnavailable {
                    kind: BackendKind::Overlay,
                    name: name.to_owned(),
                    missing: "backend not registered".into(),
                })?;
            match provider.supports(capabilities) {
                BackendSupport::Supported => Ok(provider.as_ref()),
                BackendSupport::Missing(missing) => {
                    Err(BackendSelectionError::ForcedBackendUnavailable {
                        kind: BackendKind::Overlay,
                        name: name.to_owned(),
                        missing: missing.into(),
                    })
                }
            }
        } else {
            let mut missing = "no overlay backend registered";
            for provider in &self.overlay {
                match provider.supports(capabilities) {
                    BackendSupport::Supported => return Ok(provider.as_ref()),
                    BackendSupport::Missing(reason) => missing = reason,
                }
            }
            Err(BackendSelectionError::MissingOverlayCapability {
                missing: missing.into(),
            })
        }
    }
}
