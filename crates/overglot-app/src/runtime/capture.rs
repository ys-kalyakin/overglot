use std::{
    sync::atomic::Ordering,
    thread,
    time::{Duration, Instant},
};

use overglot_capture::{
    crop::{crop_region, mask_cutouts_in_crop},
    mapping::{GeometryMapping, calibrate, validate_configured_output},
    portal::{CaptureCancel, PortalBackend, start_deadline},
};
use overglot_core::{
    CaptureBackend, CaptureError, CaptureInfo, CaptureRequest, FrameSource, ManualPosition,
    OutputInfo, OverlayPlacement, OverlayPosition, OverlayStyle,
};
use overglot_i18n::Key;
use overglot_overlay::{
    history::{HistoryRequest, HistorySession},
    layout::PanelLayout,
    output::query_outputs,
    picker::{PickerOutcome, PickerSession},
    placement,
    positioner::{PositionOutcome, PositionSession},
};
use overglot_settings::CaptureReply;
use tracing::{info, warn};

use super::Runtime;
#[cfg(test)]
use super::commands::CommandSender;
use super::commands::RuntimeCommand;
use crate::history::ActiveHistoryReader;
use crate::kwin::{CaptureExclusionState, KwinCaptureExclusion};
use crate::overlay_positioner::{
    mark_position_active, mark_position_finished, request as position_request, sample_panel,
};
use crate::pipeline::state::PipelineEvent;
use crate::region_picker::{
    PickerUiState, mark_picker_active, mark_picker_finished, picker_request, resolve_picker_output,
};
use crate::tray::TrayStatus;

/// Retry delay when a sampling deadline passes before the frame arrives.
const FRAME_RETRY_MS: u64 = 20;
/// Bounded attempts to recreate a lost stream with the saved portal token.
const CAPTURE_RECONNECT_ATTEMPTS: u8 = 3;
const CAPTURE_RECONNECT_BACKOFF: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(3),
    Duration::from_secs(5),
];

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

/// Test hook that replaces the real portal thread so request-decision tests
/// never open a system dialog.
#[cfg(test)]
pub(super) type TestCaptureStarter = Box<
    dyn Fn(CaptureRequest, CaptureCancel, Option<String>, u64, CommandSender) -> Result<(), String>
        + Send,
>;

/// A capture start that has produced no first frame is stale after this.
const FIRST_FRAME_DEADLINE: Duration = Duration::from_secs(10);
/// A session that delivers no frames for this long is stale even without EOS.
const STALL_DEADLINE: Duration = Duration::from_secs(10);
/// Extra slack beyond the portal's own start deadline before the runtime
/// watchdog cancels a lost attempt.
const START_WATCHDOG_GRACE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
struct CaptureSnapshot {
    configured_output: Option<String>,
    observed_output: Option<String>,
    starting: bool,
    source_present: bool,
    source_ended: bool,
    last_frame_age: Option<Duration>,
    token_present: bool,
    token_matches_target: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CapturePlan {
    ReplaceStart,
    ReplaceSession,
    AlreadyActive,
    StartWithToken,
    StartFresh,
}

fn capture_plan(snapshot: &CaptureSnapshot) -> CapturePlan {
    if snapshot.starting {
        return CapturePlan::ReplaceStart;
    }
    if snapshot.source_present {
        if snapshot.source_ended {
            return CapturePlan::ReplaceSession;
        }
        let output_matches = snapshot.configured_output.is_none()
            || snapshot.observed_output == snapshot.configured_output;
        let recently_active = snapshot
            .last_frame_age
            .is_some_and(|age| age < STALL_DEADLINE);
        return if output_matches && recently_active {
            CapturePlan::AlreadyActive
        } else {
            CapturePlan::ReplaceSession
        };
    }
    if snapshot.token_present && snapshot.token_matches_target {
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

fn observed_output(info: &CaptureInfo, requested_output: Option<&str>) -> Option<String> {
    info.mapping()
        .map(str::to_owned)
        .or_else(|| requested_output.map(str::to_owned))
}

impl Runtime {
    pub(super) fn start_capture(&mut self) {
        if self.capture_starting || self.capture.is_some() {
            return;
        }
        let snapshot = self.capture_snapshot();
        let plan = capture_plan(&snapshot);
        match plan {
            CapturePlan::StartWithToken => {
                let _ = self.begin_capture(true);
            }
            CapturePlan::StartFresh => {
                if snapshot.token_present {
                    self.discard_capture_grant();
                }
                let _ = self.begin_capture(false);
            }
            CapturePlan::ReplaceStart
            | CapturePlan::ReplaceSession
            | CapturePlan::AlreadyActive => {}
        }
    }

    /// Handles an explicit user request. Unlike the automatic start path, a
    /// request always resolves to a new attempt, an authoritative already
    /// active result, or a specific error.
    pub(super) fn request_capture(&mut self) -> CaptureReply {
        self.cancel_capture_reconnect();
        self.capture_failed = false;
        let snapshot = self.capture_snapshot();
        let plan = capture_plan(&snapshot);
        info!(?snapshot, ?plan, "capture request decision");

        match plan {
            CapturePlan::ReplaceStart => {
                info!("replacing a pending capture start");
                self.stop_capture_session();
                self.discard_capture_grant();
                self.finish_capture_request(false)
            }
            CapturePlan::ReplaceSession => {
                let name = snapshot
                    .observed_output
                    .as_deref()
                    .unwrap_or("the previous monitor");
                info!("replacing the capture session on {name}");
                self.stop_capture_session();
                self.discard_capture_grant();
                self.finish_capture_request(false)
            }
            CapturePlan::AlreadyActive => {
                let name = snapshot
                    .observed_output
                    .as_deref()
                    .unwrap_or("the current monitor");
                self.status = TrayStatus::Capturing;
                info!("capture is already active on {name}");
                CaptureReply::AlreadyActive
            }
            CapturePlan::StartWithToken => self.finish_capture_request(true),
            CapturePlan::StartFresh => {
                if snapshot.token_present {
                    self.discard_capture_grant();
                }
                self.finish_capture_request(false)
            }
        }
    }

    fn finish_capture_request(&mut self, use_token: bool) -> CaptureReply {
        match self.begin_capture(use_token) {
            Ok(()) if use_token => CaptureReply::StartedWithToken,
            Ok(()) => CaptureReply::Started,
            Err(error) => {
                self.set_error(error.clone());
                CaptureReply::Error(error)
            }
        }
    }

    pub(super) fn active_capture_output(&self) -> Option<String> {
        self.capture_info
            .as_ref()
            .and_then(CaptureInfo::mapping)
            .map(str::to_owned)
            .or_else(|| self.capture_output.clone())
    }

    fn capture_snapshot(&self) -> CaptureSnapshot {
        let config = self.controller.config();
        let token_present = config.capture.restore_token.is_some();
        CaptureSnapshot {
            configured_output: config.capture.output.clone(),
            observed_output: self.active_capture_output(),
            starting: self.capture_starting,
            source_present: self.capture.is_some(),
            source_ended: self
                .capture
                .as_ref()
                .is_some_and(|source| source.is_ended()),
            last_frame_age: self.capture_last_frame_at.map(|instant| instant.elapsed()),
            token_present,
            token_matches_target: token_present
                && !token_target_mismatch(
                    config.capture.output.as_deref(),
                    self.last_capture_output.as_deref(),
                ),
        }
    }

    fn begin_capture(&mut self, use_token: bool) -> Result<(), String> {
        if self.capture_starting {
            return Err("capture is already starting".into());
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
        let request = build_capture_request(
            config.capture.fps,
            config.region,
            config.capture.output.as_deref(),
            token,
        )
        .map_err(|error| format!("capture settings are invalid: {error}"))?;
        let requested_output = config.capture.output.clone();
        let cancel = CaptureCancel::new();
        self.capture_generation = self.capture_generation.wrapping_add(1);
        let generation = self.capture_generation;
        self.capture_used_token = used_token;
        self.capture_frames_seen = 0;
        self.capture_connected_at = None;
        self.capture_last_frame_at = None;
        self.capture_cancel = Some(cancel.clone());
        self.capture_attempt_started_at = Some(Instant::now());
        self.capture_starting = true;
        self.status = TrayStatus::StartingCapture;
        info!("starting portal capture");
        #[cfg(test)]
        let spawned = match self.capture_starter.take() {
            Some(starter) => starter(
                request,
                cancel,
                requested_output,
                generation,
                self.commands.clone(),
            ),
            None => self.spawn_capture_start(request, cancel, requested_output, generation),
        };
        #[cfg(not(test))]
        let spawned = self.spawn_capture_start(request, cancel, requested_output, generation);
        if let Err(error) = spawned {
            self.capture_starting = false;
            self.capture_cancel = None;
            self.capture_attempt_started_at = None;
            self.capture_failed = true;
            return Err(error);
        }
        Ok(())
    }

    fn spawn_capture_start(
        &self,
        request: CaptureRequest,
        cancel: CaptureCancel,
        requested_output: Option<String>,
        generation: u64,
    ) -> Result<(), String> {
        let commands = self.commands.clone();
        let wake = self.wake.clone();
        thread::Builder::new()
            .name("overglot-capture-start".into())
            .spawn(move || {
                let result = (|| -> Result<StartedCapture, CaptureError> {
                    let mut backend = PortalBackend::new();
                    backend.set_wake(wake);
                    let source = backend.start_cancellable(request, cancel)?;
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
                        backend: Box::new(backend),
                        info,
                        source,
                        mapping,
                        calibration,
                        requested_output,
                    })
                })();
                let _ = commands.send(RuntimeCommand::CaptureStarted { generation, result });
            })
            .map(|_| ())
            .map_err(|error| format!("could not start the capture thread: {error}"))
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
        self.capture_cancel = None;
        self.capture_attempt_started_at = None;
        match result {
            Ok(started) => {
                self.cancel_capture_reconnect();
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
                let observed_output =
                    observed_output(&started.info, started.requested_output.as_deref());
                self.last_capture_output = observed_output.clone();
                self.capture_info = Some(started.info);
                self.capture_output = observed_output;
                self.capture_requested_output = started.requested_output;
                self.capture_backend = Some(started.backend);
                self.capture = Some(started.source);
                self.mapping = started.mapping;
                self.calibration_error = started.calibration;
                self.capture_frames_seen = 0;
                self.capture_connected_at = Some(Instant::now());
                self.capture_last_frame_at = None;
                if let Some(error) = &self.calibration_error {
                    self.set_error(format!("overlay calibration failed: {error}"));
                } else if self.paused.load(Ordering::SeqCst) {
                    // A reconnect must not hide the paused state: no pipeline
                    // is rebuilt until the user resumes.
                    self.status = TrayStatus::Paused;
                } else {
                    self.status = TrayStatus::Capturing;
                }
                self.ensure_ready();
            }
            Err(error) => {
                self.capture_failed = true;
                self.capture_used_token = false;
                self.capture_frames_seen = 0;
                self.capture_connected_at = None;
                self.capture_last_frame_at = None;
                self.capture_output = None;
                self.capture_requested_output = None;
                let reconnecting = self.capture_reconnect_attempts > 0;
                if reconnecting && Self::retryable_capture_error(&error) {
                    self.schedule_capture_reconnect(error.to_string());
                    return;
                }
                self.cancel_capture_reconnect();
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
                    CaptureError::Cancelled => {
                        self.discard_capture_grant();
                        self.set_error("Capture start was cancelled; grant capture again");
                    }
                    other => self.set_error(format!("Capture failed: {other}")),
                }
            }
        }
    }

    pub(super) fn stop_capture_session(&mut self) {
        // Cancel an attempt that may still be in flight and invalidate any
        // result it may send after this point.
        self.cancel_capture_start();
        self.capture_generation = self.capture_generation.wrapping_add(1);
        self.capture_backend = None;
        self.capture = None;
        self.capture_info = None;
        self.capture_output = None;
        self.capture_requested_output = None;
        self.mapping = None;
        self.calibration_error = None;
        self.capture_used_token = false;
        self.capture_frames_seen = 0;
        self.capture_connected_at = None;
        self.capture_last_frame_at = None;
        if self.pipeline_active {
            self.handle_pipeline(PipelineEvent::SourceEnded {
                now_ms: self.now_ms(),
            });
        }
        self.pipeline_active = false;
        // Release the persistent cache before the next pipeline opens it.
        self.pipeline = None;
        self.destroy_overlay();
    }

    fn cancel_capture_start(&mut self) -> bool {
        let had_attempt = self.capture_starting || self.capture_cancel.is_some();
        if let Some(cancel) = self.capture_cancel.take() {
            cancel.cancel();
        }
        self.capture_starting = false;
        self.capture_attempt_started_at = None;
        if had_attempt {
            self.capture_generation = self.capture_generation.wrapping_add(1);
        }
        had_attempt
    }

    fn discard_capture_grant(&mut self) {
        self.capture_granted.store(false, Ordering::SeqCst);
        if self.controller.config().capture.restore_token.is_some()
            && let Err(error) = self.controller.clear_restore_token()
        {
            warn!("could not clear the capture grant: {error}");
        }
    }

    fn clear_capture_grant(&mut self, message: impl Into<String>) {
        self.discard_capture_grant();
        self.set_error(message);
    }

    /// The next moment capture liveness, its watchdog, or a reconnect needs
    /// servicing.
    pub(super) fn capture_wait_deadline(&self) -> Option<Instant> {
        if let Some(due) = self.capture_reconnect_due {
            return Some(due);
        }
        if self.capture_starting {
            return self.capture_attempt_started_at.map(|started| {
                started + start_deadline(self.capture_used_token) + START_WATCHDOG_GRACE
            });
        }
        if self.capture.is_none()
            || self
                .capture
                .as_ref()
                .is_some_and(|source| source.is_ended())
        {
            return None;
        }
        match (self.capture_last_frame_at, self.capture_connected_at) {
            (Some(last), _) => Some(last + STALL_DEADLINE),
            (None, Some(connected)) => Some(connected + FIRST_FRAME_DEADLINE),
            (None, None) => None,
        }
    }

    pub(super) fn check_capture_liveness(&mut self) {
        if self.capture_starting {
            let deadline = start_deadline(self.capture_used_token) + START_WATCHDOG_GRACE;
            if self
                .capture_attempt_started_at
                .is_some_and(|started| started.elapsed() >= deadline)
            {
                warn!("capture start exceeded the watchdog deadline");
                let reconnecting = self.capture_reconnect_attempts > 0;
                let used_token = self.capture_used_token;
                self.stop_capture_session();
                if reconnecting && used_token {
                    self.schedule_capture_reconnect("Capture start did not finish");
                } else {
                    self.capture_failed = true;
                    self.clear_capture_grant("Capture start did not finish; grant capture again");
                }
            }
            return;
        }
        if self.capture.is_none()
            || self
                .capture
                .as_ref()
                .is_some_and(|source| source.is_ended())
        {
            return;
        }
        let now = Instant::now();
        let stale = match (self.capture_last_frame_at, self.capture_connected_at) {
            (Some(last), _) => now.duration_since(last) >= STALL_DEADLINE,
            (None, Some(connected)) => now.duration_since(connected) >= FIRST_FRAME_DEADLINE,
            (None, None) => false,
        };
        if stale {
            let output = self
                .active_capture_output()
                .unwrap_or_else(|| "the selected monitor".into());
            warn!(%output, "capture session stopped delivering frames");
            self.stop_capture_session();
            self.schedule_capture_reconnect(format!(
                "Capture stream from {output} stopped delivering frames"
            ));
        }
    }

    pub(super) fn cancel_capture_reconnect(&mut self) {
        self.capture_reconnect_attempts = 0;
        self.capture_reconnect_due = None;
    }

    fn retryable_capture_error(error: &CaptureError) -> bool {
        matches!(
            error,
            CaptureError::Unavailable(_) | CaptureError::Ended(_) | CaptureError::Backend(_)
        )
    }

    /// Schedules a bounded restart with the saved portal token. A missing token
    /// means the user must grant capture again, so no dialog is opened here.
    fn schedule_capture_reconnect(&mut self, reason: impl Into<String>) {
        let reason = reason.into();
        self.capture_failed = true;
        if self.controller.config().capture.restore_token.is_none() {
            self.cancel_capture_reconnect();
            self.set_error(reason);
            return;
        }
        if self.capture_reconnect_attempts >= CAPTURE_RECONNECT_ATTEMPTS {
            self.cancel_capture_reconnect();
            self.clear_capture_grant(format!(
                "{reason}; capture did not recover after {CAPTURE_RECONNECT_ATTEMPTS} attempts, grant capture again"
            ));
            return;
        }
        self.capture_reconnect_attempts += 1;
        let attempt = self.capture_reconnect_attempts;
        let delay = CAPTURE_RECONNECT_BACKOFF
            [(usize::from(attempt) - 1).min(CAPTURE_RECONNECT_BACKOFF.len() - 1)];
        self.capture_reconnect_due = Some(Instant::now() + delay);
        self.set_error(format!(
            "{reason}; reconnecting ({attempt}/{CAPTURE_RECONNECT_ATTEMPTS})"
        ));
    }

    pub(super) fn poll_capture_reconnect(&mut self) {
        let Some(due) = self.capture_reconnect_due else {
            return;
        };
        if Instant::now() < due {
            return;
        }
        if self.capture.is_some() || self.capture_starting {
            self.capture_reconnect_due = None;
            return;
        }
        if self.controller.config().capture.restore_token.is_none() {
            self.cancel_capture_reconnect();
            self.set_error("Capture reconnect needs a new grant; request capture again");
            return;
        }
        self.capture_reconnect_due = None;
        self.capture_failed = false;
        if let Err(error) = self.begin_capture(true) {
            self.schedule_capture_reconnect(error);
        }
    }

    pub(super) fn reset_capture_for_target_change(&mut self) {
        self.cancel_capture_reconnect();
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

    /// Whether frames should currently reach the pipeline.
    pub(super) fn capture_forwarding(&self) -> bool {
        self.capture.is_some()
            && self.picker.is_none()
            && self.positioner.is_none()
            && self.history_reader.is_none()
            && self.pipeline_active
            && !self.paused.load(Ordering::SeqCst)
    }

    pub(super) fn poll_capture(&mut self) {
        let forwarding = self.capture_forwarding();
        let now = self.now_ms();
        // Capture forwarding keeps the configured fps. The adaptive OCR
        // scheduler only decides whether a forwarded frame runs OCR; it does
        // not stretch capture or the overlay refresh cadence.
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
        if forwarding && sampling_due && latest.is_none() {
            // Retry soon: the frame may arrive just after the sampling deadline.
            self.next_sample_due_ms = now.saturating_add(FRAME_RETRY_MS);
        }
        if let Some(frame) = latest {
            self.capture_last_frame_at = Some(Instant::now());
            self.capture_frames_seen = self.capture_frames_seen.saturating_add(1);
            if forwarding {
                if self.overlay_mode == overglot_core::OverlayMode::InPlace
                    && self.overlay_overlap
                    && self.overlay_capture_excluded
                {
                    #[cfg(test)]
                    let health = if self.capture_exclusion_override.is_some() {
                        Ok(())
                    } else {
                        check_capture_exclusion_health(&mut self.capture_exclusion)
                    };
                    #[cfg(not(test))]
                    let health = check_capture_exclusion_health(&mut self.capture_exclusion);
                    if let Err(error) = health {
                        self.destroy_overlay();
                        self.set_error(format!(
                            "in-place overlay capture exclusion was lost: {error}"
                        ));
                    }
                }
                let interval = 1000 / u64::from(self.controller.config().capture.fps.max(1));
                self.next_sample_due_ms = now.saturating_add(interval);
                // OCR and translation work on the confirmed subtitle region,
                // never on the whole monitor. The portal usually crops at the
                // source; full-monitor frames stay supported as a fallback.
                let region = self.controller.config().region.clone();
                let pre_cropped = self.capture_info.as_ref().and_then(|info| {
                    let crop = info.frame_crop()?;
                    (frame.width() == crop.width() && frame.height() == crop.height())
                        .then_some((info, crop))
                });
                let cropped = if let Some((info, crop)) = pre_cropped {
                    Ok(mask_cutouts_in_crop(
                        &frame,
                        &region,
                        crop,
                        info.stream_width(),
                        info.stream_height(),
                    ))
                } else {
                    crop_region(&frame, region)
                };
                match cropped {
                    Ok(cropped) => {
                        #[cfg(test)]
                        {
                            self.forwarded_frames = self.forwarded_frames.saturating_add(1);
                        }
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
            self.stop_capture_session();
            self.schedule_capture_reconnect(reason);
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
        let restore = self.latest_overlay();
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
        self.restore_overlay_view(restore);
    }

    pub(super) fn start_picker(&mut self) {
        if self.picker.is_some() {
            info!("region picker is already open");
            return;
        }
        if self.positioner.is_some() {
            self.fail_picker("finish overlay positioning before selecting a region");
            return;
        }
        if self.history_reader.is_some() {
            self.fail_picker(Key::HistoryConflict.text(self.language));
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
            self.language,
        ) {
            Ok(request) => request,
            Err(error) => {
                self.fail_picker(error);
                return;
            }
        };
        match PickerSession::start_with_wake(request, self.wake.clone()) {
            Ok(session) => {
                self.hide_overlay_surface();
                self.picker = Some(Box::new(session));
                self.with_picker_state(|state| {
                    mark_picker_active(
                        state,
                        overglot_i18n::Key::PickerInstruction.text(self.language),
                    );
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

    pub(super) fn start_positioner(&mut self) -> Result<(), String> {
        if self.pending_capture_gate.take().is_some() {
            self.overlay_overlap = false;
            self.overlay_capture_excluded = false;
            if let Some(mut overlay) = self.overlay.take() {
                overlay.destroy();
            }
        }
        if self.positioner.is_some() {
            info!("overlay positioning is already open");
            self.with_position_state(|state| {
                state.status = Some("Overlay positioning is already active".into());
            });
            return Err("overlay positioning is already active".into());
        }
        if self.picker.is_some() {
            return self.positioner_error("finish region selection before positioning the overlay");
        }
        if self.history_reader.is_some() {
            return self.positioner_error(Key::HistoryConflict.text(self.language));
        }
        let config = self.controller.config().clone();
        let outputs = match query_outputs() {
            Ok(outputs) => outputs,
            Err(error) => {
                return self
                    .positioner_error(format!("overlay positioning is unavailable: {error}"));
            }
        };
        let mapped = self
            .mapping
            .as_ref()
            .map(|mapping| mapping.output().clone());
        let output = match resolve_picker_output(
            &outputs,
            config.capture.output.as_deref(),
            mapped.as_ref(),
        ) {
            Ok(output) => output,
            Err(error) => return self.positioner_error(error),
        };
        let region = match self
            .mapping
            .as_ref()
            .and_then(|mapping| mapping.logical_rect(config.region.clone()).ok())
        {
            Some(region) => region,
            None => match config
                .region
                .to_pixel_rect(output.logical_width(), output.logical_height())
            {
                Ok(region) => region,
                Err(error) => {
                    return self
                        .positioner_error(format!("could not map the subtitle region: {error}"));
                }
            },
        };
        if let Err(error) = self.ensure_capture_exclusion() {
            return self.positioner_error(error);
        }
        let panel = self
            .latest_panel
            .clone()
            .unwrap_or_else(|| sample_panel(&config.overlay.style));
        let request = match position_request(
            output,
            region,
            config.overlay.style.clone(),
            config.overlay.position,
            panel,
            self.language,
        ) {
            Ok(request) => request,
            Err(error) => return self.positioner_error(error),
        };
        let mark = self
            .capture_exclusion
            .as_ref()
            .map(KwinCaptureExclusion::report_count)
            .unwrap_or(0);
        match PositionSession::start_with_wake(request, self.wake.clone()) {
            Ok(session) => {
                if let Some(bridge) = &mut self.capture_exclusion
                    && let Err(error) = bridge.wait_for_exclusion_since(mark)
                {
                    session.cancel();
                    let message = format!(
                        "the positioning surface could not be excluded from capture: {error}"
                    );
                    self.fail_positioner(&message);
                    self.stop_capture_exclusion_if_unneeded();
                    return Err(message);
                }
                self.hide_overlay_surface();
                self.positioner = Some(Box::new(session));
                self.with_position_state(|state| {
                    mark_position_active(
                        state,
                        overglot_i18n::Key::PositionerDrag.text(self.language),
                    );
                });
                info!("on-screen overlay positioning opened");
                Ok(())
            }
            Err(error) => {
                self.fail_positioner(&error);
                self.stop_capture_exclusion_if_unneeded();
                Err(error.to_string())
            }
        }
    }

    pub(super) fn poll_positioner(&mut self) {
        let Some(positioner) = self.positioner.as_mut() else {
            return;
        };
        let Some(result) = positioner.try_result() else {
            return;
        };
        self.positioner = None;
        let restore = self.latest_overlay();
        match result {
            Ok(PositionOutcome::Confirmed(position)) => {
                let current = self.controller.config().overlay.position;
                let saved = OverlayPosition {
                    placement: OverlayPlacement::Manual,
                    gap_px: current.gap_px,
                    manual: Some(ManualPosition {
                        x: position.x.max(0),
                        y: position.y.max(0),
                    }),
                };
                match self.controller.set_overlay_position(saved) {
                    Ok(()) => {
                        self.on_settings_changed();
                        self.with_position_state(|state| {
                            mark_position_finished(state, true, "Overlay position saved");
                        });
                        info!(
                            x = saved.manual.map(|manual| manual.x).unwrap_or(0),
                            y = saved.manual.map(|manual| manual.y).unwrap_or(0),
                            "overlay position updated by the on-screen positioner"
                        );
                    }
                    Err(error) => {
                        self.fail_positioner(format!(
                            "could not save the overlay position: {error}"
                        ));
                    }
                }
            }
            Ok(PositionOutcome::Cancelled) => {
                self.with_position_state(|state| {
                    mark_position_finished(state, false, "Overlay positioning cancelled");
                });
            }
            Err(error) => self.fail_positioner(error),
        }
        self.restore_overlay_view(restore);
        self.stop_capture_exclusion_if_unneeded();
    }

    pub(super) fn toggle_history(&mut self) -> Result<(), String> {
        if let Some(mut reader) = self.history_reader.take() {
            reader.cancel();
            let restore = self.latest_overlay();
            self.restore_overlay_view(restore);
            info!("translation-history reader closed");
            return Ok(());
        }
        self.start_history()
    }

    pub(super) fn poll_history(&mut self) {
        let Some(reader) = self.history_reader.as_mut() else {
            return;
        };
        let Some(result) = reader.try_result() else {
            return;
        };
        self.history_reader = None;
        let restore = self.latest_overlay();
        match result {
            Ok(()) => info!("translation-history reader closed"),
            Err(error) => {
                warn!(%error, "translation-history reader failed");
                self.set_error(self.history_error(&error));
            }
        }
        self.restore_overlay_view(restore);
    }

    pub(super) fn start_history(&mut self) -> Result<(), String> {
        if self.history_reader.is_some() {
            return Ok(());
        }
        if self.picker.is_some() || self.positioner.is_some() {
            return Err(Key::HistoryConflict.text(self.language).to_owned());
        }
        let config = self.controller.config().clone();
        let outputs = query_outputs().map_err(|error| self.history_error(error.to_string()))?;
        let mapped = self
            .mapping
            .as_ref()
            .map(|mapping| mapping.output().clone());
        let output =
            resolve_picker_output(&outputs, config.capture.output.as_deref(), mapped.as_ref())
                .map_err(|error| self.history_error(error.to_string()))?;
        self.open_history(output, config.overlay.style.clone())
    }

    fn open_history(&mut self, output: OutputInfo, style: OverlayStyle) -> Result<(), String> {
        let request = HistoryRequest::new(output, style, self.language, self.history.entries())
            .map_err(|error| self.history_error(error.to_string()))?;
        let session = self.make_history_session(request)?;
        self.hide_overlay_surface();
        self.history_reader = Some(session);
        info!(
            entries = self.history.len(),
            "translation-history reader opened"
        );
        Ok(())
    }

    fn make_history_session(
        &mut self,
        request: HistoryRequest,
    ) -> Result<Box<dyn ActiveHistoryReader>, String> {
        #[cfg(test)]
        if let Some(starter) = &self.history_starter {
            return starter(request);
        }
        Ok(Box::new(
            HistorySession::start_with_wake(request, self.wake.clone())
                .map_err(|error| error.to_string())?,
        ))
    }

    fn history_error(&self, error: impl AsRef<str>) -> String {
        Key::HistoryUnavailable.format(self.language, &[("error", error.as_ref())])
    }

    fn fail_positioner(&mut self, message: impl ToString) {
        let message = message.to_string();
        warn!("{message}");
        self.with_position_state(|state| {
            mark_position_finished(state, false, message.clone());
        });
        self.set_error(message);
    }

    fn positioner_error(&mut self, message: impl ToString) -> Result<(), String> {
        let message = message.to_string();
        self.fail_positioner(&message);
        Err(message)
    }

    pub(super) fn with_position_state(
        &self,
        edit: impl FnOnce(&mut crate::overlay_positioner::PositionUiState),
    ) {
        let mut state = self
            .positioner_state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        edit(&mut state);
    }

    pub(super) fn ensure_capture_exclusion(&mut self) -> Result<(), String> {
        #[cfg(test)]
        if let Some(result) = &self.capture_exclusion_override {
            return result.clone();
        }
        if self.capture_exclusion.is_some() {
            return Ok(());
        }
        match KwinCaptureExclusion::start_with_wake(self.wake.clone()) {
            Ok(bridge) => {
                self.capture_exclusion_state = bridge.state().clone();
                self.capture_exclusion = Some(bridge);
                info!("KWin capture exclusion enabled for overlapping overlay placement");
                Ok(())
            }
            Err(error) => {
                let message = format!(
                    "overlapping overlay placement requires KWin capture exclusion: {error}"
                );
                self.capture_exclusion_state = CaptureExclusionState::Unavailable(message.clone());
                Err(message)
            }
        }
    }

    pub(super) fn stop_capture_exclusion_if_unneeded(&mut self) {
        if self.positioner.is_some() {
            return;
        }
        let Some(mapping) = &self.mapping else {
            self.capture_exclusion = None;
            return;
        };
        let config = self.controller.config();
        let Ok(region) = mapping.logical_rect(config.region.clone()) else {
            return;
        };
        if !overlay_would_overlap(mapping.output(), region, config) {
            self.capture_exclusion = None;
        }
    }
}

pub(super) fn overlay_would_overlap(
    output: &overglot_core::OutputInfo,
    region: overglot_core::PixelRect,
    config: &overglot_settings::Config,
) -> bool {
    let Ok(layout) = PanelLayout::new(&config.overlay.style, output.logical_width()) else {
        return false;
    };
    placement::maximum_rect(
        output,
        region,
        layout.width,
        layout.height,
        &config.overlay.position,
    )
    .map(|maximum| maximum.intersects(&region))
    .unwrap_or(false)
}

fn check_capture_exclusion_health(
    bridge: &mut Option<crate::kwin::KwinCaptureExclusion>,
) -> Result<(), crate::kwin::KwinError> {
    bridge.as_mut().map_or_else(
        || {
            Err(crate::kwin::KwinError::Unavailable(
                "the exclusion bridge is not ready".into(),
            ))
        },
        |bridge| bridge.check_health(),
    )
}

#[cfg(test)]
mod tests {
    use std::{
        collections::VecDeque,
        sync::{Arc, atomic::AtomicUsize},
        time::Duration,
    };

    use overglot_core::{CaptureError, Frame, Region, SecretString};
    use overglot_overlay::picker::PickerError;
    use overglot_settings::SettingsController;

    use super::*;
    use crate::pipeline::state::Pipeline;
    use crate::runtime::test_support::{frame, set_capture, set_grant, test_mapping};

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

    struct EndedCapture {
        info: CaptureInfo,
        reason: String,
    }

    impl overglot_core::FrameSource for EndedCapture {
        fn info(&self) -> &CaptureInfo {
            &self.info
        }

        fn latest(&mut self) -> Option<Frame> {
            None
        }

        fn is_ended(&self) -> bool {
            true
        }

        fn ended_reason(&self) -> Option<String> {
            Some(self.reason.clone())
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
    fn capture_polling_keeps_the_configured_fps_during_idle() {
        let mut runtime = queued_runtime(true, 300);
        runtime.capture = Some(Box::new(queued_capture(8)));
        // Walk the ladder to the idle level: four identical samples stretch
        // the OCR probe interval, but capture keeps forwarding at 10 fps.
        for expected in 1..=5u64 {
            runtime.poll_capture();
            assert_eq!(forwarded_frames(&runtime), expected);
            std::thread::sleep(Duration::from_millis(110));
        }
        let probe = runtime
            .pipeline
            .as_ref()
            .expect("pipeline")
            .ocr_probe_interval_ms();
        assert_eq!(probe, 300);
        let seen = forwarded_frames(&runtime);
        std::thread::sleep(Duration::from_millis(110));
        runtime.poll_capture();
        assert_eq!(
            forwarded_frames(&runtime),
            seen + 1,
            "capture keeps the active 100 ms cadence"
        );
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

    fn snapshot(
        configured: Option<&str>,
        observed: Option<&str>,
        source_present: bool,
        token_present: bool,
        token_matches: bool,
    ) -> CaptureSnapshot {
        CaptureSnapshot {
            configured_output: configured.map(str::to_owned),
            observed_output: observed.map(str::to_owned),
            starting: false,
            source_present,
            source_ended: false,
            last_frame_age: source_present.then_some(Duration::ZERO),
            token_present,
            token_matches_target: token_matches,
        }
    }

    #[test]
    fn capture_plan_only_keeps_a_healthy_session_for_the_configured_target() {
        assert_eq!(
            capture_plan(&snapshot(
                Some("HDMI-A-1"),
                Some("HDMI-A-1"),
                true,
                true,
                true
            )),
            CapturePlan::AlreadyActive
        );
        assert_eq!(
            capture_plan(&snapshot(None, Some("DP-1"), true, true, true)),
            CapturePlan::AlreadyActive
        );
        assert_eq!(
            capture_plan(&snapshot(Some("HDMI-A-1"), Some("DP-1"), true, true, true)),
            CapturePlan::ReplaceSession
        );

        let mut ended = snapshot(Some("HDMI-A-1"), Some("HDMI-A-1"), true, true, true);
        ended.source_ended = true;
        assert_eq!(capture_plan(&ended), CapturePlan::ReplaceSession);

        let mut silent = snapshot(Some("HDMI-A-1"), Some("HDMI-A-1"), true, true, true);
        silent.last_frame_age = Some(STALL_DEADLINE);
        assert_eq!(capture_plan(&silent), CapturePlan::ReplaceSession);

        let mut first_frame_missing =
            snapshot(Some("HDMI-A-1"), Some("HDMI-A-1"), true, true, true);
        first_frame_missing.last_frame_age = None;
        assert_eq!(
            capture_plan(&first_frame_missing),
            CapturePlan::ReplaceSession
        );
    }

    #[test]
    fn capture_plan_replaces_a_start_and_chooses_token_or_fresh_start() {
        let mut starting = snapshot(Some("HDMI-A-1"), None, false, false, false);
        starting.starting = true;
        assert_eq!(capture_plan(&starting), CapturePlan::ReplaceStart);

        assert_eq!(
            capture_plan(&snapshot(Some("HDMI-A-1"), None, false, true, true)),
            CapturePlan::StartWithToken
        );
        assert_eq!(
            capture_plan(&snapshot(Some("HDMI-A-1"), None, false, true, false)),
            CapturePlan::StartFresh
        );
        assert_eq!(
            capture_plan(&snapshot(Some("HDMI-A-1"), None, false, false, false)),
            CapturePlan::StartFresh
        );
    }

    fn recording_starter(starts: Arc<AtomicUsize>) -> TestCaptureStarter {
        Box::new(move |_request, _cancel, _output, _generation, _commands| {
            starts.fetch_add(1, Ordering::SeqCst);
            Ok(())
        })
    }

    fn failing_starter(starts: Arc<AtomicUsize>) -> TestCaptureStarter {
        Box::new(move |_request, _cancel, _output, _generation, _commands| {
            starts.fetch_add(1, Ordering::SeqCst);
            Err("portal unavailable".into())
        })
    }

    #[test]
    fn a_request_from_a_healthy_session_reports_already_active() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_capture(&mut runtime, "DP-1");
        set_grant(&mut runtime, "old-token");
        runtime.capture_connected_at = Some(Instant::now());
        runtime.capture_last_frame_at = Some(Instant::now());
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(recording_starter(starts.clone()));

        let reply = runtime.request_capture();

        assert_eq!(reply, CaptureReply::AlreadyActive);
        assert_eq!(starts.load(Ordering::SeqCst), 0);
        assert!(runtime.capture.is_some());
        assert!(runtime.controller.config().capture.restore_token.is_some());
    }

    #[test]
    fn a_request_while_a_start_is_pending_cancels_and_replaces_it() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        let old_cancel = CaptureCancel::new();
        runtime.capture_starting = true;
        runtime.capture_cancel = Some(old_cancel.clone());
        runtime.capture_attempt_started_at = Some(Instant::now());
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(recording_starter(starts.clone()));

        let reply = runtime.request_capture();

        assert_eq!(reply, CaptureReply::Started);
        assert!(old_cancel.is_cancelled());
        assert!(runtime.capture_starting);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(!runtime.capture_used_token);
        assert!(runtime.controller.config().capture.restore_token.is_none());
        runtime.stop_capture_session();
    }

    #[test]
    fn a_request_while_a_session_is_silent_stops_it_and_starts_fresh() {
        let (mut runtime, _shown, hides) = crate::runtime::test_support::test_runtime();
        set_capture(&mut runtime, "DP-1");
        set_grant(&mut runtime, "old-token");
        runtime.capture_connected_at = Some(Instant::now() - Duration::from_secs(20));
        runtime.capture_last_frame_at =
            Some(Instant::now() - STALL_DEADLINE - Duration::from_secs(1));
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(recording_starter(starts.clone()));

        let reply = runtime.request_capture();

        assert_eq!(reply, CaptureReply::Started);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(runtime.capture.is_none());
        assert!(runtime.capture_starting);
        assert!(runtime.controller.config().capture.restore_token.is_none());
        assert!(!runtime.capture_granted.load(Ordering::SeqCst));
        assert!(*hides.lock().unwrap() >= 1);
        runtime.stop_capture_session();
    }

    #[test]
    fn a_request_with_a_matching_token_reports_started_with_token() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(recording_starter(starts.clone()));

        let reply = runtime.request_capture();

        assert_eq!(reply, CaptureReply::StartedWithToken);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(runtime.capture_used_token);
        runtime.stop_capture_session();
    }

    #[test]
    fn a_request_without_a_token_starts_fresh() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(recording_starter(starts.clone()));

        let reply = runtime.request_capture();

        assert_eq!(reply, CaptureReply::Started);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(!runtime.capture_used_token);
        runtime.stop_capture_session();
    }

    #[test]
    fn a_request_that_cannot_start_returns_a_specific_error() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(failing_starter(starts.clone()));

        let reply = runtime.request_capture();

        assert_eq!(reply, CaptureReply::Error("portal unavailable".into()));
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(!runtime.capture_starting);
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("portal unavailable")
        );
    }

    #[test]
    fn a_stale_token_for_another_monitor_forces_a_fresh_start() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime
            .controller
            .update(|config| config.capture.output = Some("HDMI-A-1".into()))
            .unwrap();
        set_grant(&mut runtime, "old-token");
        runtime.last_capture_output = Some("DP-1".into());
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(recording_starter(starts.clone()));

        let snapshot = runtime.capture_snapshot();
        assert!(!snapshot.token_matches_target);
        assert_eq!(capture_plan(&snapshot), CapturePlan::StartFresh);

        let reply = runtime.request_capture();

        assert_eq!(reply, CaptureReply::Started);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(runtime.controller.config().capture.restore_token.is_none());
        runtime.stop_capture_session();
    }

    #[test]
    fn frames_refresh_liveness_even_when_forwarding_is_paused() {
        let mut runtime = queued_runtime(false, 300);
        runtime.capture = Some(Box::new(queued_capture(1)));
        runtime.capture_connected_at = Some(Instant::now());
        runtime.paused.store(true, Ordering::SeqCst);
        assert!(runtime.capture_last_frame_at.is_none());

        runtime.poll_capture();

        assert!(runtime.capture_last_frame_at.is_some());
        assert_eq!(runtime.capture_frames_seen, 1);
    }

    #[test]
    fn a_stalled_session_with_a_token_schedules_a_reconnect() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_capture(&mut runtime, "DP-1");
        set_grant(&mut runtime, "old-token");
        runtime.capture_connected_at = Some(Instant::now() - Duration::from_secs(30));
        runtime.capture_last_frame_at =
            Some(Instant::now() - STALL_DEADLINE - Duration::from_secs(1));

        runtime.check_capture_liveness();

        assert!(runtime.capture.is_none());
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
        assert_eq!(runtime.capture_reconnect_attempts, 1);
        assert!(runtime.capture_reconnect_due.is_some());
        assert!(runtime.capture_failed);
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("reconnecting")
        );
    }

    #[test]
    fn a_due_reconnect_starts_a_session_with_the_saved_token() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        runtime.capture_reconnect_attempts = 1;
        runtime.capture_reconnect_due = Some(Instant::now() - Duration::from_millis(1));
        runtime.capture_failed = true;
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(recording_starter(starts.clone()));

        runtime.poll_capture_reconnect();

        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert!(runtime.capture_starting);
        assert!(runtime.capture_used_token);
        assert!(runtime.capture_reconnect_due.is_none());
        assert_eq!(runtime.capture_reconnect_attempts, 1);
        runtime.stop_capture_session();
    }

    struct FakeCaptureBackend;

    impl CaptureBackend for FakeCaptureBackend {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn start(
            &mut self,
            _request: CaptureRequest,
        ) -> Result<Box<dyn FrameSource>, CaptureError> {
            Ok(Box::new(QueuedCapture {
                info: CaptureInfo::new(2560, 1440, Some("DP-1".into()), None),
                frames: VecDeque::new(),
            }))
        }

        fn stop(&mut self) {}
    }

    #[test]
    fn a_reconnect_while_paused_keeps_the_paused_status() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.paused.store(true, Ordering::SeqCst);
        runtime.status = TrayStatus::Paused;
        runtime.capture_starting = true;
        let generation = runtime.capture_generation;
        runtime.on_capture_started(
            generation,
            Ok(StartedCapture {
                backend: Box::new(FakeCaptureBackend),
                info: CaptureInfo::new(2560, 1440, Some("DP-1".into()), None),
                source: Box::new(QueuedCapture {
                    info: CaptureInfo::new(2560, 1440, Some("DP-1".into()), None),
                    frames: VecDeque::new(),
                }),
                mapping: Some(test_mapping()),
                calibration: None,
                requested_output: None,
            }),
        );

        assert_eq!(runtime.status, TrayStatus::Paused);
        assert!(runtime.pipeline.is_none());
    }

    #[test]
    fn a_reconnect_gives_up_and_clears_the_grant_after_the_limit() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        runtime.capture_reconnect_attempts = CAPTURE_RECONNECT_ATTEMPTS;
        runtime.capture_reconnect_due = Some(Instant::now() - Duration::from_millis(1));

        runtime.schedule_capture_reconnect("capture stream ended");

        assert!(runtime.controller.config().capture.restore_token.is_none());
        assert!(!runtime.capture_granted.load(Ordering::SeqCst));
        assert_eq!(runtime.capture_reconnect_attempts, 0);
        assert!(runtime.capture_reconnect_due.is_none());
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("grant capture again")
        );
    }

    #[test]
    fn a_rejected_token_during_a_reconnect_stops_retrying() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        runtime.capture_reconnect_attempts = 1;
        runtime.capture_starting = true;
        let generation = runtime.capture_generation;

        runtime.on_capture_started(generation, Err(CaptureError::RestoreTokenRejected));

        assert!(runtime.controller.config().capture.restore_token.is_none());
        assert_eq!(runtime.capture_reconnect_attempts, 0);
        assert!(runtime.capture_reconnect_due.is_none());
        assert!(runtime.status.label(runtime.language).contains("rejected"));
    }

    #[test]
    fn a_retryable_reconnect_error_schedules_another_attempt() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        runtime.capture_reconnect_attempts = 1;
        runtime.capture_starting = true;
        let generation = runtime.capture_generation;

        runtime.on_capture_started(generation, Err(CaptureError::Backend("pipewire".into())));

        assert_eq!(runtime.capture_reconnect_attempts, 2);
        assert!(runtime.capture_reconnect_due.is_some());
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
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("reconnecting")
        );
    }

    #[test]
    fn a_manual_request_cancels_a_pending_reconnect() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        runtime.capture_reconnect_attempts = 1;
        runtime.capture_reconnect_due = Some(Instant::now() + Duration::from_secs(5));
        runtime.capture_failed = true;
        let starts = Arc::new(AtomicUsize::new(0));
        runtime.capture_starter = Some(recording_starter(starts.clone()));

        let reply = runtime.request_capture();

        assert_eq!(reply, CaptureReply::StartedWithToken);
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        assert_eq!(runtime.capture_reconnect_attempts, 0);
        assert!(runtime.capture_reconnect_due.is_none());
        runtime.stop_capture_session();
    }

    #[test]
    fn an_ended_stream_with_a_token_schedules_a_reconnect() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        runtime.capture = Some(Box::new(EndedCapture {
            info: CaptureInfo::new(2560, 1440, Some("DP-1".into()), None),
            reason: "capture stream ended".into(),
        }));

        runtime.poll_capture();

        assert!(runtime.capture.is_none());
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
        assert_eq!(runtime.capture_reconnect_attempts, 1);
        assert!(runtime.capture_reconnect_due.is_some());
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("reconnecting")
        );
    }

    #[test]
    fn a_first_frame_timeout_with_a_token_schedules_a_reconnect() {
        let (mut runtime, _shown, hides) = crate::runtime::test_support::test_runtime();
        set_capture(&mut runtime, "DP-1");
        set_grant(&mut runtime, "old-token");
        runtime.capture_connected_at =
            Some(Instant::now() - FIRST_FRAME_DEADLINE - Duration::from_secs(1));

        runtime.check_capture_liveness();

        assert!(runtime.capture.is_none());
        assert!(runtime.capture_info.is_none());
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
        assert_eq!(runtime.capture_reconnect_attempts, 1);
        assert!(runtime.capture_reconnect_due.is_some());
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("reconnecting")
        );
        assert!(*hides.lock().unwrap() >= 1);
    }

    #[test]
    fn a_stalled_session_without_a_token_reports_without_scheduling() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_capture(&mut runtime, "DP-1");
        runtime.capture_connected_at = Some(Instant::now() - Duration::from_secs(30));
        runtime.capture_last_frame_at =
            Some(Instant::now() - STALL_DEADLINE - Duration::from_secs(1));

        runtime.check_capture_liveness();

        assert!(runtime.capture.is_none());
        assert_eq!(runtime.capture_reconnect_attempts, 0);
        assert!(runtime.capture_reconnect_due.is_none());
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("stopped delivering frames")
        );
    }

    #[test]
    fn a_healthy_session_survives_the_liveness_check() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_capture(&mut runtime, "DP-1");
        set_grant(&mut runtime, "old-token");
        runtime.capture_connected_at = Some(Instant::now());
        runtime.capture_last_frame_at = Some(Instant::now());

        runtime.check_capture_liveness();

        assert!(runtime.capture.is_some());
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
    }

    #[test]
    fn a_start_watchdog_cancels_a_lost_attempt() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        set_grant(&mut runtime, "old-token");
        let cancel = CaptureCancel::new();
        runtime.capture_starting = true;
        runtime.capture_used_token = true;
        runtime.capture_cancel = Some(cancel.clone());
        runtime.capture_attempt_started_at = Some(
            Instant::now() - start_deadline(true) - START_WATCHDOG_GRACE - Duration::from_secs(1),
        );

        runtime.check_capture_liveness();

        assert!(cancel.is_cancelled());
        assert!(!runtime.capture_starting);
        assert!(runtime.capture_cancel.is_none());
        assert!(runtime.controller.config().capture.restore_token.is_none());
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("did not finish")
        );
    }

    #[test]
    fn a_monitor_change_cancels_a_pending_start_and_ignores_its_late_result() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime
            .controller
            .update(|config| config.capture.output = Some("DP-1".into()))
            .unwrap();
        set_grant(&mut runtime, "old-token");
        set_capture(&mut runtime, "DP-1");
        let cancel = CaptureCancel::new();
        runtime.capture_starting = true;
        runtime.capture_cancel = Some(cancel.clone());
        runtime.capture_attempt_started_at = Some(Instant::now());

        let path = runtime.controller.path().to_path_buf();
        let mut external = SettingsController::load(&path);
        external
            .update(|config| config.capture.output = Some("HDMI-A-1".into()))
            .unwrap();
        runtime.on_settings_changed();

        assert!(cancel.is_cancelled());
        assert!(!runtime.capture_starting);
        assert!(runtime.capture.is_none());
        assert!(runtime.controller.config().capture.restore_token.is_none());
        assert!(!runtime.capture_granted.load(Ordering::SeqCst));
        assert!(runtime.status.label(runtime.language).contains("monitor"));

        let status = runtime.status.clone();
        runtime.on_capture_started(
            runtime.capture_generation.wrapping_sub(1),
            Err(CaptureError::Cancelled),
        );
        assert_eq!(runtime.status, status);
    }

    #[test]
    fn portal_mapping_is_the_observed_output_with_a_requested_fallback() {
        let mapped = CaptureInfo::new(2560, 1440, Some("DP-1".into()), None);
        assert_eq!(
            observed_output(&mapped, Some("HDMI-A-1")),
            Some("DP-1".into())
        );
        let unmapped = CaptureInfo::new(2560, 1440, None, None);
        assert_eq!(
            observed_output(&unmapped, Some("HDMI-A-1")),
            Some("HDMI-A-1".into())
        );
    }

    #[test]
    fn active_output_prefers_the_portal_mapping_over_the_recorded_request() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.capture_output = Some("HDMI-A-1".into());
        runtime.capture_requested_output = Some("HDMI-A-1".into());
        runtime.capture_info = Some(CaptureInfo::new(2560, 1440, Some("DP-1".into()), None));

        assert_eq!(runtime.active_capture_output().as_deref(), Some("DP-1"));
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
        assert!(runtime.status.label(runtime.language).contains("monitor"));
        assert!(
            runtime
                .status
                .label(runtime.language)
                .contains("grant capture again")
        );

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
            assert!(
                runtime
                    .status
                    .label(runtime.language)
                    .contains("grant capture again")
            );
        }
    }

    #[test]
    fn picker_confirmation_saves_the_region_and_bumps_the_revision() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        let region = Region::new(0.2, 0.7, 0.6, 0.2).expect("region");
        runtime.picker = Some(crate::runtime::test_support::fake_picker(Some(Ok(
            PickerOutcome::Confirmed(region.clone()),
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
        let previous = runtime.controller.config().region.clone();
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
        let previous = runtime.controller.config().region.clone();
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
    #[ignore = "requires a live KWin Wayland session"]
    fn live_runtime_confirms_capture_exclusion_without_blocking() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter("overglot_app::kwin=debug")
            .try_init();
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        runtime
            .controller
            .update(|config| {
                config.overlay.position = OverlayPosition {
                    placement: OverlayPlacement::Overlay,
                    gap_px: 24,
                    manual: None,
                };
            })
            .unwrap();
        runtime.overlay = None;
        runtime.overlay_backend =
            Box::new(overglot_overlay::backend::LayerShellOverlayBackend::new());
        let panel =
            overglot_core::PanelContent::new(vec![overglot_core::PanelEntry::current("overlay")]);
        let started = std::time::Instant::now();
        runtime.show_overlay(&panel);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "show_overlay blocked the runtime"
        );
        assert!(runtime.pending_capture_gate.is_some());
        for _ in 0..100 {
            runtime.poll_capture_gate();
            if runtime.pending_capture_gate.is_none() {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(
            runtime.pending_capture_gate.is_none(),
            "KWin did not confirm capture exclusion: {:?}",
            runtime.status
        );
        assert!(runtime.overlay.is_some());
        assert!(runtime.overlay_capture_excluded);

        // Hiding and showing the same surface must reuse the confirmation:
        // KWin reports exclusion once per surface, not once per draw.
        runtime.hide_overlay();
        let started = std::time::Instant::now();
        runtime.show_overlay(&panel);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "re-showing an excluded surface blocked the runtime"
        );
        assert!(
            runtime.pending_capture_gate.is_none(),
            "an already exclusion-confirmed surface waited for a new KWin report"
        );
        assert!(runtime.overlay_capture_excluded);
    }

    #[test]
    #[ignore = "requires a live KWin Wayland session"]
    fn live_runtime_starts_and_cancels_the_positioner() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        runtime.start_positioner().expect("positioner starts");
        assert!(runtime.positioner.is_some());
        let mut positioner = runtime.positioner.take().expect("positioner");
        positioner.cancel();
        runtime.positioner = Some(positioner);
        std::thread::sleep(Duration::from_millis(200));
        runtime.poll_positioner();
        assert!(runtime.positioner.is_none());
    }

    #[test]
    fn positioner_confirmation_saves_the_manual_position_and_restores_the_panel() {
        let (mut runtime, shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        let panel =
            overglot_core::PanelContent::new(vec![overglot_core::PanelEntry::current("subtitle")]);
        runtime.show_overlay(&panel);
        runtime.positioner = Some(crate::runtime::test_support::fake_positioner(Some(Ok(
            PositionOutcome::Confirmed(ManualPosition { x: 320, y: 640 }),
        ))));

        runtime.poll_positioner();

        let position = runtime.controller.config().overlay.position;
        assert_eq!(position.placement, OverlayPlacement::Manual);
        assert_eq!(position.manual, Some(ManualPosition { x: 320, y: 640 }));
        assert_eq!(
            shown.lock().unwrap().last(),
            Some(&panel),
            "the active panel must return after positioning"
        );
        let state = runtime.positioner_state.lock().unwrap().clone();
        assert!(!state.active);
        assert_eq!(state.revision, 1);
    }

    #[test]
    fn positioner_cancellation_restores_the_panel_without_changing_the_position() {
        let (mut runtime, shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        let before = runtime.controller.config().overlay.position;
        let panel =
            overglot_core::PanelContent::new(vec![overglot_core::PanelEntry::current("subtitle")]);
        runtime.show_overlay(&panel);
        runtime.positioner = Some(crate::runtime::test_support::fake_positioner(Some(Ok(
            PositionOutcome::Cancelled,
        ))));

        runtime.poll_positioner();

        assert_eq!(runtime.controller.config().overlay.position, before);
        assert_eq!(shown.lock().unwrap().last(), Some(&panel));
        let state = runtime.positioner_state.lock().unwrap().clone();
        assert!(!state.active);
        assert_eq!(state.revision, 0);
    }

    #[test]
    fn positioner_pauses_frame_forwarding() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        let mut pipeline = Pipeline::new(runtime.pipeline_config());
        let _ = pipeline.start();
        runtime.pipeline = Some(pipeline);
        runtime.pipeline_active = true;
        runtime.capture = Some(Box::new(queued_capture(2)));
        runtime.positioner = Some(crate::runtime::test_support::fake_positioner(None));

        runtime.poll_capture();
        assert_eq!(runtime.forwarded_frames, 0);

        runtime.positioner = None;
        runtime.poll_capture();
        assert_eq!(runtime.forwarded_frames, 1);
    }

    #[test]
    fn history_reader_pauses_frame_forwarding() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        let mut pipeline = Pipeline::new(runtime.pipeline_config());
        let _ = pipeline.start();
        runtime.pipeline = Some(pipeline);
        runtime.pipeline_active = true;
        runtime.capture = Some(Box::new(queued_capture(2)));
        runtime.history_reader = Some(crate::runtime::test_support::fake_history_reader().0);

        runtime.poll_capture();
        assert_eq!(runtime.forwarded_frames, 0);

        runtime.history_reader = None;
        runtime.poll_capture();
        assert_eq!(runtime.forwarded_frames, 1);
    }

    #[test]
    fn closing_history_does_not_resume_a_paused_pipeline() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        let mut pipeline = Pipeline::new(runtime.pipeline_config());
        let _ = pipeline.start();
        runtime.pipeline = Some(pipeline);
        runtime.pipeline_active = true;
        runtime.paused.store(true, Ordering::SeqCst);
        runtime.capture = Some(Box::new(queued_capture(1)));
        runtime.history_reader = Some(crate::runtime::test_support::fake_history_reader().0);

        runtime.history_reader = None;
        runtime.poll_capture();
        assert_eq!(runtime.forwarded_frames, 0);
    }

    #[test]
    fn a_pending_capture_gate_fails_without_blocking_the_pipeline() {
        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.pending_capture_gate = Some((
            0,
            std::time::Instant::now() - std::time::Duration::from_millis(1),
        ));
        runtime.capture_exclusion = None;
        let started = std::time::Instant::now();
        runtime.poll_capture_gate();
        assert!(started.elapsed() < Duration::from_millis(200));
        assert!(runtime.pending_capture_gate.is_none());
        assert!(runtime.overlay.is_none());
        assert!(matches!(runtime.status, crate::tray::TrayStatus::Error(_)));
    }

    #[test]
    fn overlapping_placement_is_refused_without_capture_exclusion() {
        let (mut runtime, shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        runtime
            .controller
            .update(|config| {
                config.overlay.position = OverlayPosition {
                    placement: OverlayPlacement::Overlay,
                    gap_px: 24,
                    manual: None,
                };
            })
            .unwrap();
        runtime.overlay = None;
        runtime.capture_exclusion_override = Some(Err("KWin is unavailable".into()));
        let panel =
            overglot_core::PanelContent::new(vec![overglot_core::PanelEntry::current("subtitle")]);

        runtime.show_overlay(&panel);

        assert!(runtime.overlay.is_none());
        assert!(shown.lock().unwrap().is_empty());
        assert!(matches!(runtime.status, crate::tray::TrayStatus::Error(_)));
    }

    #[test]
    fn overlapping_placement_is_shown_when_capture_exclusion_is_ready() {
        let (mut runtime, shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        runtime
            .controller
            .update(|config| {
                config.overlay.position = OverlayPosition {
                    placement: OverlayPlacement::Overlay,
                    gap_px: 24,
                    manual: None,
                };
            })
            .unwrap();
        runtime.overlay = None;
        runtime.capture_exclusion_override = Some(Ok(()));
        runtime.capture_exclusion_ready_override = true;
        let panel =
            overglot_core::PanelContent::new(vec![overglot_core::PanelEntry::current("subtitle")]);

        runtime.show_overlay(&panel);

        assert!(runtime.overlay.is_some());
        assert_eq!(shown.lock().unwrap().last(), Some(&panel));
    }

    #[test]
    fn overlay_overlap_detection_follows_the_configured_position() {
        let output = overglot_core::OutputInfo::new("HDMI-A-1", 2560, 1440, 1.0).unwrap();
        let region = overglot_core::PixelRect::new(384, 1123, 1792, 230).unwrap();
        let mut config = overglot_settings::Config::default();
        assert!(!overlay_would_overlap(&output, region, &config));
        config.overlay.position = OverlayPosition {
            placement: OverlayPlacement::Overlay,
            gap_px: 24,
            manual: None,
        };
        assert!(overlay_would_overlap(&output, region, &config));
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

    #[test]
    fn opening_and_toggling_history_hides_and_restores_the_overlay() {
        use std::cell::RefCell;
        use std::sync::{Arc, Mutex};

        use overglot_core::{HistoryEntry, OutputInfo, OverlayStyle, PanelContent, PanelEntry};

        use crate::runtime::test_support::fake_history_reader;

        let (mut runtime, shown, hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(crate::runtime::test_support::test_mapping());
        let panel = PanelContent::new(vec![PanelEntry::current("перевод")]);
        runtime.show_overlay(&panel);
        let shown_before = shown.lock().unwrap().len();
        let hides_before = *hides.lock().unwrap();

        let (reader, _updates, cancels, _results) = fake_history_reader();
        let cell = RefCell::new(Some(reader));
        let requested = Arc::new(Mutex::new(0usize));
        let requested_in = Arc::clone(&requested);
        runtime.history_starter = Some(Box::new(move |request| {
            *requested_in.lock().unwrap() = request.entries().len();
            Ok(cell.borrow_mut().take().expect("history session"))
        }));
        runtime
            .history
            .displayed(1, HistoryEntry::pending("source"));

        runtime
            .open_history(
                OutputInfo::new("HDMI-A-1", 2560, 1440, 1.0).unwrap(),
                OverlayStyle::default(),
            )
            .unwrap();

        assert!(runtime.history_reader.is_some());
        assert_eq!(*requested.lock().unwrap(), 1);
        assert_eq!(*hides.lock().unwrap(), hides_before + 1);
        assert_eq!(shown.lock().unwrap().len(), shown_before);

        runtime
            .controller
            .update(|config| config.ui.language = overglot_i18n::UiLanguage::English)
            .unwrap();
        runtime.on_settings_changed();
        assert!(
            runtime.history_reader.is_some(),
            "a language change keeps the reader open"
        );

        runtime.toggle_history().unwrap();
        assert!(runtime.history_reader.is_none());
        assert_eq!(*cancels.lock().unwrap(), 1);
        assert_eq!(shown.lock().unwrap().len(), shown_before + 1);
        assert_eq!(shown.lock().unwrap().last(), Some(&panel));
    }

    #[test]
    fn a_closed_history_reader_restores_the_overlay() {
        use crate::runtime::test_support::{fake_history_reader, test_mapping};

        let (mut runtime, shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.mapping = Some(test_mapping());
        let panel =
            overglot_core::PanelContent::new(vec![overglot_core::PanelEntry::current("перевод")]);
        runtime.show_overlay(&panel);
        let shown_before = shown.lock().unwrap().len();

        let (reader, _updates, _cancels, results) = fake_history_reader();
        results.lock().unwrap().push_back(Ok(()));
        runtime.history_reader = Some(reader);
        runtime.hide_overlay_surface();

        runtime.poll_history();

        assert!(runtime.history_reader.is_none());
        assert_eq!(shown.lock().unwrap().len(), shown_before + 1);
        assert_eq!(shown.lock().unwrap().last(), Some(&panel));
    }

    #[test]
    fn history_refuses_while_another_fullscreen_session_is_open() {
        use overglot_i18n::Key;

        use crate::runtime::test_support::{fake_history_reader, fake_picker};

        let (mut runtime, _shown, _hides) = crate::runtime::test_support::test_runtime();
        runtime.picker = Some(fake_picker(None));
        let error = runtime.start_history().unwrap_err();
        assert_eq!(error, Key::HistoryConflict.text(runtime.language));

        runtime.picker = None;
        let (reader, _updates, _cancels, _results) = fake_history_reader();
        runtime.history_reader = Some(reader);
        runtime.start_picker();
        assert!(
            runtime.picker.is_none(),
            "the picker must refuse while history is open"
        );
        let error = runtime.start_positioner().unwrap_err();
        assert_eq!(error, Key::HistoryConflict.text(runtime.language));
        assert!(runtime.positioner.is_none());
    }
}
