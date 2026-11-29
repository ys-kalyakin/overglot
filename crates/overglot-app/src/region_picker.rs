//! App-side region-picker policy: which output to cover and which size the
//! 32x16 px minimum is evaluated against.

use std::sync::{Arc, Mutex};

use overglot_core::{OutputInfo, Region};
use overglot_overlay::picker::{PickerError, PickerOutcome, PickerRequest, PickerSession};

/// State the runtime shares with an open settings window.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PickerUiState {
    pub active: bool,
    /// Incremented after a confirmed region is saved.
    pub revision: u64,
    pub status: Option<String>,
}

pub type SharedPickerUiState = Arc<Mutex<PickerUiState>>;

pub fn new_picker_state() -> SharedPickerUiState {
    Arc::new(Mutex::new(PickerUiState::default()))
}

pub fn mark_picker_active(state: &mut PickerUiState, status: impl Into<String>) {
    state.active = true;
    state.status = Some(status.into());
}

pub fn mark_picker_finished(state: &mut PickerUiState, saved: bool, status: impl Into<String>) {
    state.active = false;
    if saved {
        state.revision = state.revision.saturating_add(1);
    }
    state.status = Some(status.into());
}

/// A picker session the runtime can poll without depending on Wayland in
/// tests.
pub trait ActivePicker {
    fn try_result(&mut self) -> Option<Result<PickerOutcome, PickerError>>;
    fn cancel(&mut self);
}

impl ActivePicker for PickerSession {
    fn try_result(&mut self) -> Option<Result<PickerOutcome, PickerError>> {
        PickerSession::try_result(self)
    }

    fn cancel(&mut self) {
        PickerSession::cancel(self);
    }
}

/// Picks the output the picker should cover.
///
/// Resolution order: the configured game monitor, the output matched to the
/// active capture stream, the only enabled output. Anything else is refused
/// instead of guessing.
pub fn resolve_picker_output(
    outputs: &[OutputInfo],
    configured: Option<&str>,
    mapped: Option<&OutputInfo>,
) -> Result<OutputInfo, PickerError> {
    if let Some(name) = configured {
        return outputs
            .iter()
            .find(|output| output.name() == name)
            .cloned()
            .ok_or_else(|| {
                PickerError::Unavailable(format!(
                    "output {name} is not connected; choose the game monitor in settings"
                ))
            });
    }
    if let Some(mapped) = mapped {
        return outputs
            .iter()
            .find(|output| output.name() == mapped.name())
            .cloned()
            .ok_or_else(|| {
                PickerError::Unavailable(format!(
                    "capture output {} is no longer connected; choose the game monitor in settings",
                    mapped.name()
                ))
            });
    }
    match outputs {
        [] => Err(PickerError::Unavailable(
            "no output is available for region selection".into(),
        )),
        [only] => Ok(only.clone()),
        _ => Err(PickerError::Unavailable(
            "several outputs are connected; choose the game monitor in settings".into(),
        )),
    }
}

/// Physical pixel size derived from the logical size and the effective scale.
/// Fractional scales are kept instead of being rounded to an integer buffer
/// scale, because this is the basis for the 32x16 minimum.
pub fn output_physical_size(output: &OutputInfo) -> (u32, u32) {
    let scale = output.scale_factor().max(0.01);
    let width = (f64::from(output.logical_width()) * scale)
        .round()
        .clamp(1.0, f64::from(u32::MAX)) as u32;
    let height = (f64::from(output.logical_height()) * scale)
        .round()
        .clamp(1.0, f64::from(u32::MAX)) as u32;
    (width, height)
}

/// Uses the live capture stream for the minimum-size check when available;
/// otherwise the physical output size is the best available basis.
pub fn picker_validation_size(
    capture_stream: Option<(u32, u32)>,
    output: &OutputInfo,
) -> (u32, u32) {
    capture_stream
        .filter(|(width, height)| *width > 0 && *height > 0)
        .unwrap_or_else(|| output_physical_size(output))
}

/// Builds a request after resolving the target and validation basis.
pub fn picker_request(
    outputs: &[OutputInfo],
    configured: Option<&str>,
    mapped: Option<&OutputInfo>,
    capture_stream: Option<(u32, u32)>,
    previous: Region,
    language: overglot_i18n::Language,
) -> Result<PickerRequest, PickerError> {
    let output = resolve_picker_output(outputs, configured, mapped)?;
    let (width, height) = picker_validation_size(capture_stream, &output);
    Ok(PickerRequest::new(output, previous, width, height)?.with_language(language))
}

#[cfg(test)]
mod tests {
    use super::*;
    use overglot_overlay::picker::physical_size;

    fn output(name: &str, scale: f64) -> OutputInfo {
        OutputInfo::new(name, 1920, 1080, scale).expect("output")
    }

    #[test]
    fn picker_output_prefers_the_configured_monitor() {
        let outputs = vec![output("DP-1", 1.0), output("HDMI-A-1", 1.0)];
        let mapped = output("HDMI-A-1", 1.0);
        let resolved =
            resolve_picker_output(&outputs, Some("DP-1"), Some(&mapped)).expect("resolved");
        assert_eq!(resolved.name(), "DP-1");
    }

    #[test]
    fn picker_output_reports_a_missing_configured_monitor() {
        let outputs = vec![output("DP-1", 1.0)];
        let error = resolve_picker_output(&outputs, Some("HDMI-A-1"), None)
            .expect_err("missing configured output");
        assert!(matches!(error, PickerError::Unavailable(_)));
        assert!(error.to_string().contains("HDMI-A-1"));
    }

    #[test]
    fn picker_output_uses_the_capture_mapping() {
        let outputs = vec![output("DP-1", 1.0), output("HDMI-A-1", 1.0)];
        let mapped = output("HDMI-A-1", 1.0);
        let resolved = resolve_picker_output(&outputs, None, Some(&mapped)).expect("resolved");
        assert_eq!(resolved.name(), "HDMI-A-1");
    }

    #[test]
    fn picker_output_refuses_a_mapping_that_is_gone() {
        let outputs = vec![output("DP-1", 1.0)];
        let mapped = output("HDMI-A-1", 1.0);
        let error = resolve_picker_output(&outputs, None, Some(&mapped))
            .expect_err("stale capture mapping");
        assert!(matches!(error, PickerError::Unavailable(_)));
        assert!(error.to_string().contains("HDMI-A-1"));
    }

    #[test]
    fn picker_output_uses_the_only_enabled_output() {
        let outputs = vec![output("DP-1", 1.0)];
        let resolved = resolve_picker_output(&outputs, None, None).expect("resolved");
        assert_eq!(resolved.name(), "DP-1");
    }

    #[test]
    fn picker_output_refuses_to_guess_between_outputs() {
        let outputs = vec![output("DP-1", 1.0), output("HDMI-A-1", 1.0)];
        let error = resolve_picker_output(&outputs, None, None).expect_err("ambiguous outputs");
        assert!(matches!(error, PickerError::Unavailable(_)));
        assert!(error.to_string().contains("game monitor"));
    }

    #[test]
    fn picker_output_refuses_when_no_output_is_advertised() {
        let error = resolve_picker_output(&[], None, None).expect_err("no outputs");
        assert!(matches!(error, PickerError::Unavailable(_)));
    }

    #[test]
    fn picker_validation_prefers_the_capture_stream() {
        let output = output("DP-1", 2.0);
        assert_eq!(
            picker_validation_size(Some((1280, 720)), &output),
            (1280, 720)
        );
    }

    #[test]
    fn picker_validation_falls_back_to_physical_output_pixels() {
        let output = output("DP-1", 2.0);
        assert_eq!(
            picker_validation_size(None, &output),
            physical_size(1920, 1080, 2)
        );
    }

    #[test]
    fn picker_validation_uses_the_effective_fractional_scale() {
        let output = output("DP-1", 1.5);
        assert_eq!(picker_validation_size(None, &output), (2880, 1620));
    }

    #[test]
    fn picker_request_combines_output_and_validation_basis() {
        let outputs = vec![output("DP-1", 2.0)];
        let request = picker_request(
            &outputs,
            None,
            None,
            Some((1280, 720)),
            Region::default(),
            overglot_i18n::Language::English,
        )
        .expect("request");
        assert_eq!(request.output().name(), "DP-1");
        assert_eq!(request.validation_size(), (1280, 720));
        assert_eq!(request.language(), overglot_i18n::Language::English);
    }

    #[test]
    fn picker_state_tracks_an_active_session() {
        let mut state = PickerUiState::default();
        mark_picker_active(&mut state, "drag");
        assert!(state.active);
        assert_eq!(state.revision, 0);
        assert_eq!(state.status.as_deref(), Some("drag"));
    }

    #[test]
    fn a_saved_region_bumps_the_revision() {
        let mut state = PickerUiState::default();
        mark_picker_active(&mut state, "drag");
        mark_picker_finished(&mut state, true, "saved");
        assert!(!state.active);
        assert_eq!(state.revision, 1);
        assert_eq!(state.status.as_deref(), Some("saved"));

        mark_picker_active(&mut state, "drag again");
        mark_picker_finished(&mut state, true, "saved again");
        assert_eq!(state.revision, 2);
    }

    #[test]
    fn cancellation_does_not_bump_the_revision() {
        let mut state = PickerUiState::default();
        mark_picker_active(&mut state, "drag");
        mark_picker_finished(&mut state, false, "cancelled");
        assert!(!state.active);
        assert_eq!(state.revision, 0);
        assert_eq!(state.status.as_deref(), Some("cancelled"));
    }
}
