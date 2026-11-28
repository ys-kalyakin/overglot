use std::{sync::atomic::Ordering, thread};

use overglot_capture::{
    crop::crop_region,
    mapping::{GeometryMapping, calibrate, validate_configured_output},
    portal::PortalBackend,
};
use overglot_core::{CaptureBackend, CaptureError, CaptureInfo, CaptureRequest, FrameSource};
use overglot_overlay::{
    output::query_outputs,
    picker::{PickerOutcome, PickerSession},
};
use tracing::{info, warn};

use super::Runtime;
use super::commands::RuntimeCommand;
use crate::pipeline::state::PipelineEvent;
use crate::region_picker::{
    PickerUiState, mark_picker_active, mark_picker_finished, picker_request,
};
use crate::tray::TrayStatus;

pub(super) struct StartedCapture {
    // The backend owns the weak handle used by `stop`. Dropping it would stop
    // the session right after start, so it travels with the frame source for
    // as long as capture runs.
    backend: Box<dyn CaptureBackend>,
    info: CaptureInfo,
    source: Box<dyn FrameSource>,
    mapping: Option<GeometryMapping>,
    calibration: Option<String>,
    requested_output: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CapturePlan {
    Starting,
    AlreadyActive,
    StartWithToken,
    StartFresh,
}

fn capture_plan(
    configured_output: Option<&str>,
    active_output: Option<&str>,
    capture_starting: bool,
    capture_present: bool,
    has_token: bool,
) -> CapturePlan {
    if capture_starting {
        return CapturePlan::Starting;
    }
    if capture_present {
        return if configured_output.is_none() || configured_output == active_output {
            CapturePlan::AlreadyActive
        } else {
            CapturePlan::StartFresh
        };
    }
    if has_token {
        CapturePlan::StartWithToken
    } else {
        CapturePlan::StartFresh
    }
}

fn build_capture_request(
    fps: u8,
    region: overglot_core::Region,
    output: Option<&str>,
    token: Option<&str>,
) -> Result<CaptureRequest, CaptureError> {
    let mut request = CaptureRequest::new(fps, region)?;
    if let Some(output) = output {
        request = request.with_output(output);
    }
    if let Some(token) = token {
        request = request.with_restore_token(token);
    }
    Ok(request)
}

pub(super) fn capture_target_changed(
    previous_output: Option<&str>,
    next_output: Option<&str>,
    active_output: Option<&str>,
) -> bool {
    let Some(next) = next_output else {
        return false;
    };
    !(previous_output == Some(next) || active_output == Some(next))
}

fn token_target_mismatch(configured_output: Option<&str>, last_captured: Option<&str>) -> bool {
    matches!(
        (configured_output, last_captured),
        (Some(configured), Some(captured)) if configured != captured
    )
}

impl Runtime {
    pub(super) fn start_capture(&mut self) {
        let config = self.controller.config().clone();
        let plan = capture_plan(
            config.capture.output.as_deref(),
            self.active_capture_output().as_deref(),
            self.capture_starting,
            self.capture.is_some(),
            config.capture.restore_token.is_some(),
        );
        match plan {
            CapturePlan::StartWithToken => self.begin_capture(true),
            CapturePlan::StartFresh => self.begin_capture(false),
            CapturePlan::Starting | CapturePlan::AlreadyActive => {}
        }
    }

    pub(super) fn request_capture(&mut self) {
        self.capture_failed = false;
        let config = self.controller.config().clone();
        let active = self.active_capture_output();
        let has_token = config.capture.restore_token.is_some();
        let use_token = has_token
            && !token_target_mismatch(
                config.capture.output.as_deref(),
                self.last_capture_output.as_deref(),
            );
        match capture_plan(
            config.capture.output.as_deref(),
            active.as_deref(),
            self.capture_starting,
            self.capture.is_some(),
            use_token,
        ) {
            CapturePlan::Starting => {
                self.status = TrayStatus::StartingCapture;
            }
            CapturePlan::AlreadyActive => {
                let name = active.as_deref().unwrap_or("the current monitor");
                self.status = TrayStatus::Capturing;
                info!("capture is already active on {name}");
            }
            CapturePlan::StartFresh => {
                if self.capture.is_some() || self.capture_starting || has_token {
                    // A token or an active session belongs to the previous
                    // monitor and must not be reused for the new target.
                    self.stop_capture_session();
                    self.clear_capture_grant("Game monitor changed: grant capture again");
                }
                self.begin_capture(false);
            }
            CapturePlan::StartWithToken => self.begin_capture(true),
        }
    }

    pub(super) fn active_capture_output(&self) -> Option<String> {
        self.capture_output.clone().or_else(|| {
            self.capture_info
                .as_ref()
                .and_then(CaptureInfo::mapping)
                .map(str::to_owned)
        })
    }

    fn begin_capture(&mut self, use_token: bool) {
        if self.capture_starting {
            return;
        }
        let config = self.controller.config().clone();
        let used_token = use_token && config.capture.restore_token.is_some();
        let token = used_token
            .then(|| {
                config
                    .capture
                    .restore_token
                    .as_ref()
                    .map(overglot_core::SecretString::expose)
            })
            .flatten();
        let Ok(request) = build_capture_request(
            config.capture.fps,
            config.region,
            config.capture.output.as_deref(),
            token,
        ) else {
            self.set_error("capture settings are invalid");
            return;
        };
        let requested_output = config.capture.output.clone();
        self.capture_generation = self.capture_generation.wrapping_add(1);
        let generation = self.capture_generation;
        self.capture_used_token = used_token;
        self.capture_frames_seen = 0;
        let commands = self.commands.clone();
        self.capture_starting = true;
        self.status = TrayStatus::StartingCapture;
        info!("starting portal capture");
        thread::Builder::new()
            .name("overglot-capture-start".into())
            .spawn(move || {
                let result = (|| -> Result<StartedCapture, CaptureError> {
                    let mut backend: Box<dyn CaptureBackend> = Box::new(PortalBackend::new());
                    let source = backend.start(request)?;
                    let info = source.info().clone();
                    let (mapping, calibration) = match query_outputs() {
                        Ok(outputs) => {
                            validate_configured_output(
                                &info,
                                &outputs,
                                requested_output.as_deref(),
                            )?;
                            match calibrate(&info, &outputs, requested_output.as_deref(), None) {
                                Ok(mapping) => (Some(mapping), None),
                                Err(error) => (None, Some(error.to_string())),
                            }
                        }
                        Err(error) => (None, Some(error.to_string())),
                    };
                    Ok(StartedCapture {
                        backend,
                        info,
                        source,
                        mapping,
                        calibration,
                        requested_output,
                    })
                })();
                let _ = commands.send(RuntimeCommand::CaptureStarted { generation, result });
            })
            .expect("spawn capture starter");
    }

    pub(super) fn on_capture_started(
        &mut self,
        generation: u64,
        result: Result<StartedCapture, CaptureError>,
    ) {
        if generation != self.capture_generation {
            info!("ignoring a stale capture start result");
            return;
        }
        self.capture_starting = false;
        match result {
            Ok(started) => {
                self.capture_granted.store(true, Ordering::SeqCst);
                self.capture_failed = false;
                if let Some(token) = started.info.restore_token() {
                    self.persist_restore_token(token.clone());
                }
                info!(
                    "capture stream {}x{} mapping={:?}",
                    started.info.stream_width(),
                    started.info.stream_height(),
                    started.info.mapping()
                );
                self.last_capture_output = started
                    .info
                    .mapping()
                    .map(str::to_owned)
                    .or_else(|| started.requested_output.clone());
                self.capture_info = Some(started.info);
                self.capture_output = started.requested_output;
                self.capture_backend = Some(started.backend);
                self.capture = Some(started.source);
                self.mapping = started.mapping;
                self.calibration_error = started.calibration;
                self.capture_frames_seen = 0;
                if let Some(error) = &self.calibration_error {
                    self.set_error(format!("overlay calibration failed: {error}"));
                } else {
                    self.status = TrayStatus::Capturing;
                }
                self.ensure_ready();
            }
            Err(error) => {
                self.capture_failed = true;
                self.capture_used_token = false;
                self.capture_frames_seen = 0;
                match error {
                    CaptureError::RestoreTokenRejected => self.clear_capture_grant(
                        "The stored capture permission was rejected; grant capture again",
                    ),
                    CaptureError::RestoreTimedOut => self.clear_capture_grant(
                        "The stored capture grant did not restore in time; grant capture again",
                    ),
                    CaptureError::WrongOutput { captured, expected } => self.clear_capture_grant(
                        format!(
                            "Portal captured {captured} but the game monitor is {expected}; grant capture again"
                        ),
                    ),
                    CaptureError::PermissionDenied(message) => {
                        self.set_error(format!("Capture permission was denied: {message}"));
                    }
                    other => self.set_error(format!("Capture failed: {other}")),
                }
            }
        }
    }

    pub(super) fn stop_capture_session(&mut self) {
        // Invalidate a start that may still be in flight.
        self.capture_generation = self.capture_generation.wrapping_add(1);
        self.capture_starting = false;
        self.capture_backend = None;
        self.capture = None;
        self.capture_info = None;
        self.capture_output = None;
        self.mapping = None;
        self.calibration_error = None;
        self.capture_used_token = false;
        self.capture_frames_seen = 0;
        if self.pipeline_active {
            self.handle_pipeline(PipelineEvent::SourceEnded {
                now_ms: self.now_ms(),
            });
        }
        self.pipeline_active = false;
        self.destroy_overlay();
    }

    fn clear_capture_grant(&mut self, message: impl Into<String>) {
        self.capture_granted.store(false, Ordering::SeqCst);
        if let Err(error) = self.controller.clear_restore_token() {
            warn!("could not clear the capture grant: {error}");
        }
        self.set_error(message);
    }

    pub(super) fn reset_capture_for_target_change(&mut self) {
        self.stop_capture_session();
        self.clear_capture_grant("Game monitor changed: grant capture again");
    }

    fn persist_restore_token(&mut self, token: overglot_core::SecretString) {
        // Reload first so a concurrently open settings window does not lose
        // its saved changes.
        self.controller.reload();
        let current = self
            .controller
            .config()
            .capture
            .restore_token
            .as_ref()
            .map(overglot_core::SecretString::expose);
        if current != Some(token.expose()) {
            if let Err(error) = self.controller.set_restore_token(Some(token.clone())) {
                warn!("could not store the capture token: {error}");
            } else {
                self.redactions.add_secret(&token);
                info!("capture restore token stored");
            }
        }
    }

    pub(super) fn recalibrate(&mut self) {
        let Some(info) = &self.capture_info else {
            return;
        };
        match query_outputs() {
            Ok(outputs) => match calibrate(
                info,
                &outputs,
                self.controller.config().capture.output.as_deref(),
                None,
            ) {
                Ok(mapping) => {
                    self.mapping = Some(mapping);
                    self.calibration_error = None;
                    self.ensure_ready();
                }
                Err(error) => {
                    self.mapping = None;
                    self.calibration_error = Some(error.to_string());
                    self.set_error(format!("overlay calibration failed: {error}"));
                }
            },
            Err(error) => {
                self.mapping = None;
                self.calibration_error = Some(error.to_string());
                self.set_error(format!("could not read output geometry: {error}"));
            }
        }
    }

    pub(super) fn poll_capture(&mut self) {
        let forwarding =
            self.picker.is_none() && self.pipeline_active && !self.paused.load(Ordering::SeqCst);
        let now = self.now_ms();
        // The static-content idle mode stretches the sampling interval through
        // its ladder. When a pull is not due, the newest frame stays in the
        // latest-frame slot and intermediate frames are missed, which is the
        // slot's designed behavior. The capture session itself stays up.
        let sampling_due = now >= self.next_sample_due_ms;
        let mut latest = None;
        let mut ended = None;
        if let Some(source) = &mut self.capture {
            if !forwarding || sampling_due {
                latest = source.latest();
            }
            if source.is_ended() {
                ended = Some(
                    source
                        .ended_reason()
                        .unwrap_or_else(|| "capture stream ended".into()),
                );
            }
        }
        if let Some(frame) = latest {
            self.capture_frames_seen = self.capture_frames_seen.saturating_add(1);
            if forwarding {
                let interval = self
                    .pipeline
                    .as_ref()
                    .map(|pipeline| pipeline.sampling_interval_ms())
                    .unwrap_or(0);
                self.next_sample_due_ms = now.saturating_add(interval);
                // OCR and translation work on the confirmed subtitle region,
                // never on the whole monitor.
                match crop_region(&frame, self.controller.config().region) {
                    Ok(cropped) => {
                        self.handle_pipeline(PipelineEvent::Frame {
                            now_ms: self.now_ms(),
                            frame: cropped,
                        });
                        self.refresh_status_from_pipeline();
                    }
                    Err(error) => {
                        warn!("could not crop the subtitle region: {error}");
                    }
                }
            }
        }
        if let Some(reason) = ended {
            self.capture_backend = None;
            self.capture = None;
            self.capture_info = None;
            self.capture_output = None;
            self.mapping = None;
            self.capture_failed = true;
            if self.pipeline_active {
                self.handle_pipeline(PipelineEvent::SourceEnded {
                    now_ms: self.now_ms(),
                });
            }
            self.pipeline_active = false;
            self.destroy_overlay();
            if self.capture_used_token && self.capture_frames_seen == 0 {
                // KWin can accept a restore token but fail to recreate the
                // PipeWire stream. Drop the dead token so the next attempt
                // opens a fresh permission dialog instead of hanging on it.
                self.capture_granted.store(false, Ordering::SeqCst);
                if let Err(error) = self.controller.clear_restore_token() {
                    warn!("could not clear the stale capture token: {error}");
                }
                self.set_error(format!(
                    "{reason}; the stored capture permission did not restore the stream, grant capture again"
                ));
            } else {
                self.set_error(reason);
            }
            self.capture_used_token = false;
            self.capture_frames_seen = 0;
        }
    }

    pub(super) fn poll_picker(&mut self) {
        let Some(picker) = self.picker.as_mut() else {
            return;
        };
        let Some(result) = picker.try_result() else {
            return;
        };
        self.picker = None;
        let restore = self.latest_panel.clone();
        match result {
            Ok(PickerOutcome::Confirmed(region)) => match self.controller.set_region(region) {
                Ok(()) => {
                    self.on_settings_changed();
                    self.with_picker_state(|state| {
                        mark_picker_finished(state, true, "Subtitle region saved");
                    });
                    info!("subtitle region updated by the on-screen picker");
                }
                Err(error) => {
                    self.fail_picker(format!("could not save the subtitle region: {error}"));
                }
            },
            Ok(PickerOutcome::Cancelled) => {
                self.with_picker_state(|state| {
                    mark_picker_finished(state, false, "Region selection cancelled");
                });
            }
            Err(error) => self.fail_picker(error),
        }
        if let Some(panel) = restore {
            self.show_overlay(&panel);
        }
    }

    pub(super) fn start_picker(&mut self) {
        if self.picker.is_some() {
            info!("region picker is already open");
            return;
        }
        let config = self.controller.config().clone();
        let outputs = match query_outputs() {
            Ok(outputs) => outputs,
            Err(error) => {
                self.fail_picker(format!(
                    "on-screen region selection is unavailable: {error}"
                ));
                return;
            }
        };
        let mapped = self
            .mapping
            .as_ref()
            .map(|mapping| mapping.output().clone());
        let capture_stream = self
            .capture_info
            .as_ref()
            .map(|info| (info.stream_width(), info.stream_height()));
        let request = match picker_request(
            &outputs,
            config.capture.output.as_deref(),
            mapped.as_ref(),
            capture_stream,
            config.region,
        ) {
            Ok(request) => request,
            Err(error) => {
                self.fail_picker(error);
                return;
            }
        };
        match PickerSession::start(request) {
            Ok(session) => {
                self.hide_overlay_surface();
                self.picker = Some(Box::new(session));
                self.with_picker_state(|state| {
                    mark_picker_active(state, "Drag over the subtitle area on the game screen");
                });
                info!("on-screen region picker opened");
            }
            Err(error) => self.fail_picker(error),
        }
    }

    fn fail_picker(&mut self, message: impl ToString) {
        let message = message.to_string();
        warn!("{message}");
        self.with_picker_state(|state| {
            mark_picker_finished(state, false, message.clone());
        });
    }

    fn with_picker_state(&self, edit: impl FnOnce(&mut PickerUiState)) {
        let mut state = self
            .picker_state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        edit(&mut state);
    }
}

#[cfg(test)]
mod tests {
    use std::{collections::VecDeque, time::Duration};

    use overglot_core::{CaptureError, Frame, Region, SecretString};
    use overglot_overlay::picker::PickerError;
    use overglot_settings::SettingsController;

    use super::*;
    use crate::pipeline::state::Pipeline;
    use crate::runtime::test_support::{frame, set_capture, set_grant};

    /// A frame source that hands out pre-queued frames on demand so tests can
    /// drive `poll_capture` deterministically.
    struct QueuedCapture {
        info: CaptureInfo,
        frames: VecDeque<Frame>,
    }

    impl overglot_core::FrameSource for QueuedCapture {
        fn info(&self) -> &CaptureInfo {
            &self.info
        }

        fn latest(&mut self) -> Option<Frame> {
            self.frames.pop_front()
        }

        fn is_ended(&self) -> bool {
            false
        }
    }

    fn queued_runtime(idle_enabled: bool, idle_sample_ms: u64) -> Runtime {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime
            .controller
            .update(|config| {
                config.capture.fps = 10;
                config.dialogue.static_content_idle = idle_enabled;
                config.pipeline.idle_sample_ms = idle_sample_ms;
                config.pipeline.idle_deep_sample_ms = (idle_sample_ms * 2).max(500);
            })
            .unwrap();
        let mut pipeline = Pipeline::new(runtime.pipeline_config());
        let _ = pipeline.start();
        runtime.pipeline = Some(pipeline);
        runtime.pipeline_active = true;
        runtime
    }

    fn forwarded_frames(runtime: &Runtime) -> u64 {
        runtime
            .pipeline
            .as_ref()
            .expect("test runtime has a pipeline")
            .diagnostics()
            .frames_seen
    }

    fn queued_capture(count: usize) -> QueuedCapture {
        QueuedCapture {
            info: CaptureInfo::new(2560, 1440, Some("DP-1".into()), None),
            frames: VecDeque::from(std::iter::repeat_n(frame(0), count).collect::<Vec<_>>()),
        }
    }

    #[test]
    fn capture_polling_paces_frame_forwarding_by_the_sampling_interval() {
        let mut runtime = queued_runtime(false, 300);
        runtime.capture = Some(Box::new(queued_capture(3)));
        runtime.poll_capture();
        assert_eq!(forwarded_frames(&runtime), 1);
        runtime.poll_capture();
        assert_eq!(forwarded_frames(&runtime), 1, "inside the interval");
        // The active interval is 100 ms at the test's fps of 10.
        std::thread::sleep(Duration::from_millis(120));
        runtime.poll_capture();
        assert_eq!(forwarded_frames(&runtime), 2);
    }

    #[test]
    fn capture_polling_stretches_with_the_idle_ladder() {
        let mut runtime = queued_runtime(true, 300);
        runtime.capture = Some(Box::new(queued_capture(8)));
        // Walk the ladder to the idle level: the first sample counts as a
        // change, four identical samples stretch the interval to 300 ms.
        for expected in 1..=5u64 {
            runtime.poll_capture();
            assert_eq!(forwarded_frames(&runtime), expected);
            std::thread::sleep(Duration::from_millis(110));
        }
        // Inside the stretched interval no frame is forwarded.
        runtime.poll_capture();
        let seen = forwarded_frames(&runtime);
        std::thread::sleep(Duration::from_millis(150));
        runtime.poll_capture();
        assert_eq!(forwarded_frames(&runtime), seen, "still inside 300 ms");
        std::thread::sleep(Duration::from_millis(200));
        runtime.poll_capture();
        assert_eq!(forwarded_frames(&runtime), seen + 1);
    }

    #[test]
    fn only_a_different_explicit_monitor_is_a_target_change() {
        assert!(capture_target_changed(
            Some("DP-1"),
            Some("HDMI-A-1"),
            Some("DP-1")
        ));
        assert!(!capture_target_changed(
            Some("DP-1"),
            Some("DP-1"),
            Some("DP-1")
        ));
        assert!(!capture_target_changed(Some("DP-1"), None, Some("DP-1")));
        assert!(!capture_target_changed(
            None,
            Some("HDMI-A-1"),
            Some("HDMI-A-1")
        ));
        assert!(capture_target_changed(None, Some("HDMI-A-1"), None));
        assert!(capture_target_changed(None, Some("HDMI-A-1"), Some("DP-1")));
    }

    #[test]
    fn capture_plan_keeps_same_targets_and_forces_a_fresh_grant_for_changes() {
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), Some("HDMI-A-1"), false, true, true),
            CapturePlan::AlreadyActive
        );
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), Some("DP-1"), false, true, true),
            CapturePlan::StartFresh
        );
        assert_eq!(
            capture_plan(None, Some("DP-1"), false, true, true),
            CapturePlan::AlreadyActive
        );
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), None, false, false, true),
            CapturePlan::StartWithToken
        );
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), None, false, false, false),
            CapturePlan::StartFresh
        );
        assert_eq!(
            capture_plan(Some("HDMI-A-1"), None, true, false, false),
            CapturePlan::Starting
        );
    }

    #[test]
    fn a_previous_monitor_makes_the_stored_token_unusable() {
        assert!(token_target_mismatch(Some("HDMI-A-1"), Some("DP-1")));
        assert!(!token_target_mismatch(Some("HDMI-A-1"), Some("HDMI-A-1")));
        assert!(!token_target_mismatch(None, Some("DP-1")));
        assert!(!token_target_mismatch(Some("HDMI-A-1"), None));
    }

    #[test]
    fn a_fresh_capture_request_omits_the_previous_token() {
        let token = SecretString::new("old-token");
        let with_token =
            build_capture_request(4, Region::default(), Some("HDMI-A-1"), Some(token.expose()))
                .unwrap();
        assert_eq!(
            with_token.restore_token().map(SecretString::expose),
            Some("old-token")
        );

        let fresh = build_capture_request(4, Region::default(), Some("HDMI-A-1"), None).unwrap();
        assert!(fresh.restore_token().is_none());
        assert_eq!(fresh.output(), Some("HDMI-A-1"));
    }

    #[test]
    fn changing_the_monitor_stops_capture_hides_the_overlay_and_clears_the_grant() {
        let (mut runtime, _shown, hides) = crate::runtime::test_support::test_runtime();
        runtime
            .controller
            .update(|config| config.capture.output = Some("DP-1".into()))
            .unwrap();
        set_grant(&mut runtime, "old-token");
        set_capture(&mut runtime, "DP-1");

        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.capture.output = Some("HDMI-A-1".into()))
            .unwrap();

        runtime.on_settings_changed();

        assert!(runtime.capture.is_none());
        assert!(runtime.capture_info.is_none());
        assert!(runtime.capture_output.is_none());
        assert!(runtime.controller.config().capture.restore_token.is_none());
        assert!(!runtime.capture_granted.load(Ordering::SeqCst));
        assert!(*hides.lock().unwrap() >= 1);
        assert!(runtime.status.label().contains("monitor"));
        assert!(runtime.status.label().contains("grant capture again"));

        // The incomplete setup must suppress the automatic capture path; the
        // user has to request the new grant explicitly.
        runtime.ensure_ready();
        assert!(runtime.capture.is_none());
        assert!(!runtime.capture_starting);
    }

    #[test]
    fn reselecting_the_same_monitor_keeps_capture_and_the_grant() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime
            .controller
            .update(|config| config.capture.output = Some("DP-1".into()))
            .unwrap();
        set_grant(&mut runtime, "old-token");
        set_capture(&mut runtime, "DP-1");

        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.pipeline.settle_ms = 250)
            .unwrap();

        runtime.on_settings_changed();

        assert!(runtime.capture.is_some());
        assert_eq!(runtime.capture_output.as_deref(), Some("DP-1"));
        assert_eq!(
            runtime
                .controller
                .config()
                .capture
                .restore_token
                .as_ref()
                .map(SecretString::expose),
            Some("old-token")
        );
        assert!(runtime.capture_granted.load(Ordering::SeqCst));
    }

    #[test]
    fn selecting_auto_keeps_the_active_capture_and_grant() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime
            .controller
            .update(|config| config.capture.output = Some("DP-1".into()))
            .unwrap();
        set_grant(&mut runtime, "old-token");
        set_capture(&mut runtime, "DP-1");

        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.capture.output = None)
            .unwrap();

        runtime.on_settings_changed();

        assert!(runtime.capture.is_some());
        assert_eq!(runtime.capture_output.as_deref(), Some("DP-1"));
        assert!(runtime.controller.config().capture.restore_token.is_some());
        assert!(runtime.capture_granted.load(Ordering::SeqCst));
    }

    #[test]
    fn stale_grant_and_wrong_output_errors_clear_the_grant() {
        for error in [
            CaptureError::RestoreTokenRejected,
            CaptureError::RestoreTimedOut,
            CaptureError::WrongOutput {
                captured: "DP-1".into(),
                expected: "HDMI-A-1".into(),
            },
        ] {
            let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
            set_grant(&mut runtime, "old-token");
            runtime.capture_starting = true;

            let generation = runtime.capture_generation;
            runtime.on_capture_started(generation, Err(error));

            assert!(!runtime.capture_starting);
            assert!(runtime.capture.is_none());
            assert!(runtime.controller.config().capture.restore_token.is_none());
            assert!(!runtime.capture_granted.load(Ordering::SeqCst));
            assert!(runtime.status.label().contains("grant capture again"));
        }
    }

    #[test]
    fn picker_confirmation_saves_the_region_and_bumps_the_revision() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        let region = Region::new(0.2, 0.7, 0.6, 0.2).expect("region");
        runtime.picker = Some(crate::runtime::test_support::fake_picker(Some(Ok(
            PickerOutcome::Confirmed(region),
        ))));

        runtime.poll_picker();

        assert!(runtime.picker.is_none());
        assert_eq!(runtime.controller.config().region, region);
        assert!(runtime.controller.config().setup.region_confirmed);
        let state = runtime.picker_state.lock().unwrap().clone();
        assert!(!state.active);
        assert_eq!(state.revision, 1);
        assert_eq!(state.status.as_deref(), Some("Subtitle region saved"));
    }

    #[test]
    fn picker_cancel_keeps_the_region_and_the_revision() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        let previous = runtime.controller.config().region;
        runtime.picker = Some(crate::runtime::test_support::fake_picker(Some(Ok(
            PickerOutcome::Cancelled,
        ))));

        runtime.poll_picker();

        assert!(runtime.picker.is_none());
        assert_eq!(runtime.controller.config().region, previous);
        assert!(!runtime.controller.config().setup.region_confirmed);
        let state = runtime.picker_state.lock().unwrap().clone();
        assert!(!state.active);
        assert_eq!(state.revision, 0);
        assert_eq!(state.status.as_deref(), Some("Region selection cancelled"));
    }

    #[test]
    fn picker_error_is_reported_without_saving() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        let previous = runtime.controller.config().region;
        runtime.picker = Some(crate::runtime::test_support::fake_picker(Some(Err(
            PickerError::Unavailable("layer-shell".into()),
        ))));

        runtime.poll_picker();

        assert!(runtime.picker.is_none());
        assert_eq!(runtime.controller.config().region, previous);
        assert!(!runtime.controller.config().setup.region_confirmed);
        let state = runtime.picker_state.lock().unwrap().clone();
        assert!(!state.active);
        assert_eq!(state.revision, 0);
        assert!(
            state
                .status
                .as_deref()
                .is_some_and(|status| status.contains("layer-shell"))
        );
    }

    #[test]
    fn duplicate_picker_start_is_ignored() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.picker = Some(crate::runtime::test_support::fake_picker(None));
        mark_picker_active(&mut runtime.picker_state.lock().unwrap(), "already open");

        runtime.start_picker();

        let state = runtime.picker_state.lock().unwrap().clone();
        assert!(state.active);
        assert_eq!(state.status.as_deref(), Some("already open"));
    }

    #[test]
    fn picker_suppresses_and_restores_the_dialogue_panel() {
        let (mut runtime, shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.picker = Some(crate::runtime::test_support::fake_picker(Some(Ok(
            PickerOutcome::Cancelled,
        ))));
        let panel =
            overglot_core::PanelContent::new(vec![overglot_core::PanelEntry::current("subtitle")]);

        runtime.show_overlay(&panel);
        assert!(
            shown.lock().unwrap().is_empty(),
            "the overlay must stay hidden while picking"
        );

        runtime.poll_picker();

        assert_eq!(
            shown.lock().unwrap().last(),
            Some(&panel),
            "the active panel must return after the picker closes"
        );
    }
}
