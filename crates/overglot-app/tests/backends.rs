use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use overglot_app::backends::{
    BackendKind, BackendRegistry, BackendSelectionError, BackendSupport, CaptureBackendProvider,
    Compositor, OverlayBackendProvider, SessionCapabilities, SessionType, probe_from_values,
};
use overglot_core::{
    CaptureBackend, CaptureError, CaptureRequest, FrameSource, OverlayBackend, OverlayError,
    OverlayHandle, OverlayRequest,
};

struct DummyCapture;
impl CaptureBackend for DummyCapture {
    fn name(&self) -> &'static str {
        "dummy-capture"
    }
    fn start(&mut self, _request: CaptureRequest) -> Result<Box<dyn FrameSource>, CaptureError> {
        Err(CaptureError::Unavailable("dummy".into()))
    }
    fn stop(&mut self) {}
}

struct DummyOverlay;
impl OverlayBackend for DummyOverlay {
    fn name(&self) -> &'static str {
        "dummy-overlay"
    }
    fn create(&mut self, _request: OverlayRequest) -> Result<Box<dyn OverlayHandle>, OverlayError> {
        Err(OverlayError::Unavailable("dummy".into()))
    }
}

struct FakeCaptureProvider {
    name: &'static str,
    support: BackendSupport,
    created: Arc<AtomicUsize>,
}
impl CaptureBackendProvider for FakeCaptureProvider {
    fn name(&self) -> &'static str {
        self.name
    }
    fn supports(&self, _capabilities: &SessionCapabilities) -> BackendSupport {
        self.support.clone()
    }
    fn create(&self) -> Box<dyn CaptureBackend> {
        self.created.fetch_add(1, Ordering::SeqCst);
        Box::new(DummyCapture)
    }
}

struct FakeOverlayProvider {
    name: &'static str,
    support: BackendSupport,
    created: Arc<AtomicUsize>,
}
impl OverlayBackendProvider for FakeOverlayProvider {
    fn name(&self) -> &'static str {
        self.name
    }
    fn supports(&self, _capabilities: &SessionCapabilities) -> BackendSupport {
        self.support.clone()
    }
    fn create(&self) -> Box<dyn OverlayBackend> {
        self.created.fetch_add(1, Ordering::SeqCst);
        Box::new(DummyOverlay)
    }
}

fn registry(
    capture: Vec<(&'static str, BackendSupport, Arc<AtomicUsize>)>,
    overlay: Vec<(&'static str, BackendSupport, Arc<AtomicUsize>)>,
) -> BackendRegistry {
    let mut registry = BackendRegistry::new();
    for (name, support, created) in capture {
        registry.register_capture(Box::new(FakeCaptureProvider {
            name,
            support,
            created,
        }));
    }
    for (name, support, created) in overlay {
        registry.register_overlay(Box::new(FakeOverlayProvider {
            name,
            support,
            created,
        }));
    }
    registry
}

#[test]
fn supported_kde_profile_selects_portal_and_layer_shell() {
    let capture_created = Arc::new(AtomicUsize::new(0));
    let overlay_created = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        vec![(
            "portal",
            BackendSupport::Supported,
            Arc::clone(&capture_created),
        )],
        vec![(
            "layer-shell",
            BackendSupport::Supported,
            Arc::clone(&overlay_created),
        )],
    );

    let mut selected = registry
        .select(None, None, &SessionCapabilities::kde_wayland())
        .unwrap();
    assert_eq!(selected.capture_name(), "portal");
    assert_eq!(selected.overlay_name(), "layer-shell");
    assert_eq!(capture_created.load(Ordering::SeqCst), 1);
    assert_eq!(overlay_created.load(Ordering::SeqCst), 1);
    assert_eq!(selected.capture().name(), "dummy-capture");
    assert_eq!(selected.overlay().name(), "dummy-overlay");
}

#[test]
fn missing_overlay_capability_stops_before_creating_capture() {
    let capture_created = Arc::new(AtomicUsize::new(0));
    let overlay_created = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        vec![(
            "portal",
            BackendSupport::Supported,
            Arc::clone(&capture_created),
        )],
        vec![(
            "layer-shell",
            BackendSupport::Missing("zwlr_layer_shell_v1"),
            Arc::clone(&overlay_created),
        )],
    );

    let error = registry
        .select(None, None, &SessionCapabilities::kde_wayland())
        .unwrap_err();
    assert_eq!(
        error,
        BackendSelectionError::MissingOverlayCapability {
            missing: "zwlr_layer_shell_v1".into()
        }
    );
    assert_eq!(capture_created.load(Ordering::SeqCst), 0);
    assert_eq!(overlay_created.load(Ordering::SeqCst), 0);
}

#[test]
fn unavailable_forced_capture_backend_names_the_missing_capability() {
    let capture_created = Arc::new(AtomicUsize::new(0));
    let overlay_created = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        vec![(
            "portal",
            BackendSupport::Missing("xdg-desktop-portal ScreenCast"),
            Arc::clone(&capture_created),
        )],
        vec![(
            "layer-shell",
            BackendSupport::Supported,
            Arc::clone(&overlay_created),
        )],
    );

    let capabilities = SessionCapabilities::kde_wayland();
    let error = registry
        .select(Some("portal"), None, &capabilities)
        .unwrap_err();
    assert_eq!(
        error,
        BackendSelectionError::ForcedBackendUnavailable {
            kind: BackendKind::Capture,
            name: "portal".into(),
            missing: "xdg-desktop-portal ScreenCast".into(),
        }
    );
    assert_eq!(capture_created.load(Ordering::SeqCst), 0);
    assert_eq!(overlay_created.load(Ordering::SeqCst), 0);
}

#[test]
fn unavailable_forced_overlay_backend_names_the_missing_capability() {
    let capture_created = Arc::new(AtomicUsize::new(0));
    let overlay_created = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        vec![(
            "portal",
            BackendSupport::Supported,
            Arc::clone(&capture_created),
        )],
        vec![(
            "layer-shell",
            BackendSupport::Missing("zwlr_layer_shell_v1"),
            Arc::clone(&overlay_created),
        )],
    );

    let error = registry
        .select(
            None,
            Some("layer-shell"),
            &SessionCapabilities::kde_wayland(),
        )
        .unwrap_err();
    assert_eq!(
        error,
        BackendSelectionError::ForcedBackendUnavailable {
            kind: BackendKind::Overlay,
            name: "layer-shell".into(),
            missing: "zwlr_layer_shell_v1".into(),
        }
    );
    assert_eq!(capture_created.load(Ordering::SeqCst), 0);
}

#[test]
fn capture_and_overlay_can_be_selected_independently() {
    let capture_created = Arc::new(AtomicUsize::new(0));
    let overlay_created = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        vec![
            (
                "alpha-capture",
                BackendSupport::Supported,
                Arc::clone(&capture_created),
            ),
            (
                "portal",
                BackendSupport::Supported,
                Arc::clone(&capture_created),
            ),
        ],
        vec![
            (
                "beta-overlay",
                BackendSupport::Supported,
                Arc::clone(&overlay_created),
            ),
            (
                "layer-shell",
                BackendSupport::Supported,
                Arc::clone(&overlay_created),
            ),
        ],
    );

    let selected = registry
        .select(
            Some("portal"),
            Some("layer-shell"),
            &SessionCapabilities::kde_wayland(),
        )
        .unwrap();
    assert_eq!(selected.capture_name(), "portal");
    assert_eq!(selected.overlay_name(), "layer-shell");
    assert_eq!(capture_created.load(Ordering::SeqCst), 1);
    assert_eq!(overlay_created.load(Ordering::SeqCst), 1);
}

#[test]
fn auto_selection_skips_unsupported_providers() {
    let capture_created = Arc::new(AtomicUsize::new(0));
    let overlay_created = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        vec![
            (
                "first",
                BackendSupport::Missing("not available"),
                Arc::clone(&capture_created),
            ),
            (
                "second",
                BackendSupport::Supported,
                Arc::clone(&capture_created),
            ),
        ],
        vec![(
            "layer-shell",
            BackendSupport::Supported,
            Arc::clone(&overlay_created),
        )],
    );

    let selected = registry
        .select(None, None, &SessionCapabilities::kde_wayland())
        .unwrap();
    assert_eq!(selected.capture_name(), "second");
    assert_eq!(capture_created.load(Ordering::SeqCst), 1);
}

#[test]
fn x11_is_reported_as_unsupported() {
    let capture_created = Arc::new(AtomicUsize::new(0));
    let overlay_created = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        vec![(
            "portal",
            BackendSupport::Supported,
            Arc::clone(&capture_created),
        )],
        vec![(
            "layer-shell",
            BackendSupport::Supported,
            Arc::clone(&overlay_created),
        )],
    );

    let error = registry
        .select(None, None, &SessionCapabilities::x11())
        .unwrap_err();
    assert!(matches!(
        error,
        BackendSelectionError::UnsupportedSession(_)
    ));
    assert_eq!(capture_created.load(Ordering::SeqCst), 0);
    assert_eq!(overlay_created.load(Ordering::SeqCst), 0);
}

#[test]
fn forced_backend_must_be_registered() {
    let registry = registry(Vec::new(), Vec::new());
    let error = registry
        .select(Some("missing"), None, &SessionCapabilities::kde_wayland())
        .unwrap_err();
    assert_eq!(
        error,
        BackendSelectionError::ForcedBackendUnavailable {
            kind: BackendKind::Capture,
            name: "missing".into(),
            missing: "backend not registered".into(),
        }
    );
}

#[test]
fn no_capture_backend_is_reported() {
    let overlay_created = Arc::new(AtomicUsize::new(0));
    let registry = registry(
        Vec::new(),
        vec![(
            "layer-shell",
            BackendSupport::Supported,
            Arc::clone(&overlay_created),
        )],
    );
    let error = registry
        .select(None, None, &SessionCapabilities::kde_wayland())
        .unwrap_err();
    assert_eq!(error, BackendSelectionError::NoCaptureBackend);
    assert_eq!(overlay_created.load(Ordering::SeqCst), 0);
}

#[test]
fn probe_values_recognize_kde_wayland_x11_and_other_compositors() {
    let kde = probe_from_values("wayland", "KDE");
    assert_eq!(kde.session_type, SessionType::Wayland);
    assert_eq!(kde.compositor, Compositor::Kde);
    assert!(kde.portal_screencast);
    assert!(kde.layer_shell);

    let x11 = probe_from_values("x11", "KDE");
    assert_eq!(x11.session_type, SessionType::X11);
    assert_eq!(x11.compositor, Compositor::X11);
    assert!(!x11.portal_screencast);
    assert!(!x11.layer_shell);

    let gnome = probe_from_values("wayland", "GNOME");
    assert_eq!(gnome.session_type, SessionType::Wayland);
    assert_eq!(gnome.compositor, Compositor::OtherWayland);
    assert!(!gnome.portal_screencast);
    assert!(!gnome.layer_shell);
}
