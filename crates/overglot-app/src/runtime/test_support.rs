//! Shared fixtures for the runtime's unit tests. `cfg(test)`-only.

use std::time::Duration;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use async_trait::async_trait;
use overglot_capture::mapping::{GeometryMapping, calibrate};
use overglot_core::{
    CaptureInfo, EngineKind, Frame, HistoryEntry, InPlaceContent, OverlayBackend, OverlayError,
    OverlayEvent, OverlayHandle, OverlayRequest, PanelContent, RedactionRegistry, TranslationError,
    TranslationRequest, Translator,
};
use overglot_i18n::Language;
use overglot_overlay::picker::{PickerError, PickerOutcome};
use overglot_overlay::positioner::{PositionOutcome, PositionerError};
use overglot_settings::SettingsController;
use std::sync::atomic::Ordering;

use super::Runtime;
use crate::history::ActiveHistoryReader;
use crate::overlay_positioner::ActivePositioner;
use crate::region_picker::ActivePicker;
use crate::translation_service::TranslationService;

pub(super) type ShownPanels = Arc<Mutex<Vec<PanelContent>>>;
pub(super) type ShownInPlace = Arc<Mutex<Vec<InPlaceContent>>>;
pub(super) type HideCount = Arc<Mutex<usize>>;
pub(super) type OverlayEvents = Arc<Mutex<VecDeque<OverlayEvent>>>;
pub(super) type OverlayCreates = Arc<Mutex<usize>>;
pub(super) type OverlayPollGate = Arc<Mutex<usize>>;
pub(super) type OverlayRequests = Arc<Mutex<Vec<OverlayRequest>>>;

pub(super) struct FakeOverlay {
    shown: ShownPanels,
    shown_in_place: ShownInPlace,
    hides: HideCount,
    events: OverlayEvents,
    poll_gate: OverlayPollGate,
}

impl OverlayHandle for FakeOverlay {
    fn show(&mut self, panel: &PanelContent) -> Result<(), OverlayError> {
        self.shown.lock().unwrap().push(panel.clone());
        Ok(())
    }

    fn show_in_place(&mut self, content: &InPlaceContent) -> Result<(), OverlayError> {
        self.shown_in_place.lock().unwrap().push(content.clone());
        Ok(())
    }

    fn hide(&mut self) -> Result<(), OverlayError> {
        *self.hides.lock().unwrap() += 1;
        Ok(())
    }

    fn destroy(&mut self) {
        *self.hides.lock().unwrap() += 1;
    }

    fn poll_event(&mut self) -> Option<OverlayEvent> {
        let mut gate = self.poll_gate.lock().unwrap();
        if *gate > 0 {
            *gate -= 1;
            return None;
        }
        drop(gate);
        self.events.lock().unwrap().pop_front()
    }
}

pub(super) struct FakeOverlayBackend {
    shown: ShownPanels,
    shown_in_place: ShownInPlace,
    hides: HideCount,
    events: OverlayEvents,
    poll_gate: OverlayPollGate,
    creates: OverlayCreates,
    requests: OverlayRequests,
}

impl OverlayBackend for FakeOverlayBackend {
    fn name(&self) -> &'static str {
        "fake-overlay"
    }

    fn create(&mut self, request: OverlayRequest) -> Result<Box<dyn OverlayHandle>, OverlayError> {
        *self.creates.lock().unwrap() += 1;
        self.requests.lock().unwrap().push(request);
        Ok(Box::new(FakeOverlay {
            shown: Arc::clone(&self.shown),
            shown_in_place: Arc::clone(&self.shown_in_place),
            hides: Arc::clone(&self.hides),
            events: Arc::clone(&self.events),
            poll_gate: Arc::clone(&self.poll_gate),
        }))
    }
}

pub(super) struct FakeCapture {
    info: CaptureInfo,
}

impl overglot_core::FrameSource for FakeCapture {
    fn info(&self) -> &CaptureInfo {
        &self.info
    }

    fn latest(&mut self) -> Option<Frame> {
        None
    }

    fn is_ended(&self) -> bool {
        false
    }
}

pub(super) fn fake_capture(output: &str) -> Box<dyn overglot_core::FrameSource> {
    Box::new(FakeCapture {
        info: CaptureInfo::new(2560, 1440, Some(output.into()), None),
    })
}

pub(super) fn set_capture(runtime: &mut Runtime, output: &str) {
    runtime.capture = Some(fake_capture(output));
    runtime.capture_info = Some(CaptureInfo::new(2560, 1440, Some(output.into()), None));
    runtime.capture_output = Some(output.into());
}

pub(super) fn set_grant(runtime: &mut Runtime, token: &str) {
    runtime
        .controller
        .set_restore_token(Some(overglot_core::SecretString::new(token)))
        .unwrap();
    runtime.capture_granted.store(true, Ordering::SeqCst);
}

pub(super) struct FakeTranslator;

pub(super) struct FakePicker {
    result: Option<Result<PickerOutcome, PickerError>>,
    cancelled: bool,
}

impl ActivePicker for FakePicker {
    fn try_result(&mut self) -> Option<Result<PickerOutcome, PickerError>> {
        self.result.take()
    }

    fn cancel(&mut self) {
        self.cancelled = true;
    }
}

pub(super) fn fake_picker(
    result: Option<Result<PickerOutcome, PickerError>>,
) -> Box<dyn ActivePicker> {
    Box::new(FakePicker {
        result,
        cancelled: false,
    })
}

pub(super) struct FakePositioner {
    result: Option<Result<PositionOutcome, PositionerError>>,
    cancelled: bool,
}

impl ActivePositioner for FakePositioner {
    fn try_result(&mut self) -> Option<Result<PositionOutcome, PositionerError>> {
        self.result.take()
    }

    fn cancel(&mut self) {
        self.cancelled = true;
    }
}

pub(super) fn fake_positioner(
    result: Option<Result<PositionOutcome, PositionerError>>,
) -> Box<dyn ActivePositioner> {
    Box::new(FakePositioner {
        result,
        cancelled: false,
    })
}

pub(super) type HistoryReaderUpdates = Arc<Mutex<Vec<(usize, Language)>>>;
pub(super) type HistoryReaderCancels = Arc<Mutex<usize>>;
pub(super) type HistoryReaderResults = Arc<Mutex<VecDeque<Result<(), String>>>>;

pub(super) struct FakeHistoryReader {
    updates: HistoryReaderUpdates,
    cancels: HistoryReaderCancels,
    results: HistoryReaderResults,
}

impl ActiveHistoryReader for FakeHistoryReader {
    fn try_result(&mut self) -> Option<Result<(), String>> {
        self.results.lock().unwrap().pop_front()
    }

    fn update(&mut self, entries: Vec<HistoryEntry>, language: Language) {
        self.updates.lock().unwrap().push((entries.len(), language));
    }

    fn cancel(&mut self) {
        *self.cancels.lock().unwrap() += 1;
    }
}

pub(super) fn fake_history_reader() -> (
    Box<dyn ActiveHistoryReader>,
    HistoryReaderUpdates,
    HistoryReaderCancels,
    HistoryReaderResults,
) {
    let updates = Arc::new(Mutex::new(Vec::new()));
    let cancels = Arc::new(Mutex::new(0));
    let results = Arc::new(Mutex::new(VecDeque::new()));
    (
        Box::new(FakeHistoryReader {
            updates: Arc::clone(&updates),
            cancels: Arc::clone(&cancels),
            results: Arc::clone(&results),
        }),
        updates,
        cancels,
        results,
    )
}

#[async_trait]
impl Translator for FakeTranslator {
    fn name(&self) -> &str {
        "fake"
    }

    fn kind(&self) -> EngineKind {
        EngineKind::OpenAi
    }

    async fn translate(&self, request: &TranslationRequest) -> Result<String, TranslationError> {
        Ok(format!("переведено {}", request.source_text()))
    }
}

pub(super) fn frame(seed: u8) -> Frame {
    let mut bytes = vec![seed; 20 * 20 * 4];
    for (index, byte) in bytes.iter_mut().enumerate() {
        if index % 4 == 3 {
            *byte = 255;
        }
    }
    Frame::new(1, 1, 20, 20, bytes).unwrap()
}

fn test_runtime_fixture() -> (
    Runtime,
    ShownPanels,
    HideCount,
    OverlayEvents,
    OverlayCreates,
    OverlayPollGate,
    OverlayRequests,
    ShownInPlace,
) {
    let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let path = std::env::temp_dir()
        .join(format!("overglot-runtime-test-{nonce}"))
        .join("config.toml");
    let controller = SettingsController::load(path);
    let mut runtime = Runtime::new(controller, RedactionRegistry::default());
    let shown = Arc::new(Mutex::new(Vec::new()));
    let shown_in_place = Arc::new(Mutex::new(Vec::new()));
    let hides = Arc::new(Mutex::new(0));
    let events = Arc::new(Mutex::new(VecDeque::new()));
    let creates = Arc::new(Mutex::new(0));
    let poll_gate = Arc::new(Mutex::new(0));
    let requests = Arc::new(Mutex::new(Vec::new()));
    runtime.overlay = Some(Box::new(FakeOverlay {
        shown: shown.clone(),
        shown_in_place: shown_in_place.clone(),
        hides: hides.clone(),
        events: events.clone(),
        poll_gate: poll_gate.clone(),
    }));
    runtime.overlay_backend = Box::new(FakeOverlayBackend {
        shown: shown.clone(),
        shown_in_place: shown_in_place.clone(),
        hides: hides.clone(),
        events: events.clone(),
        poll_gate: poll_gate.clone(),
        creates: creates.clone(),
        requests: requests.clone(),
    });
    runtime.translation = Some(
        TranslationService::new(
            vec![Arc::new(FakeTranslator)],
            None,
            Duration::from_secs(10),
            2,
        )
        .expect("translation service"),
    );
    (
        runtime,
        shown,
        hides,
        events,
        creates,
        poll_gate,
        requests,
        shown_in_place,
    )
}

pub(super) fn test_runtime_with_overlay() -> (
    Runtime,
    ShownPanels,
    HideCount,
    OverlayEvents,
    OverlayCreates,
    OverlayPollGate,
) {
    let (runtime, shown, hides, events, creates, poll_gate, _, _) = test_runtime_fixture();
    (runtime, shown, hides, events, creates, poll_gate)
}

pub(super) fn test_runtime_with_recorded_requests()
-> (Runtime, ShownPanels, HideCount, OverlayRequests) {
    let (runtime, shown, hides, _, _, _, requests, _) = test_runtime_fixture();
    (runtime, shown, hides, requests)
}

pub(super) fn test_runtime_with_in_place_overlay()
-> (Runtime, ShownPanels, ShownInPlace, OverlayRequests) {
    let (runtime, shown, _, _, _, _, requests, shown_in_place) = test_runtime_fixture();
    (runtime, shown, shown_in_place, requests)
}

pub(super) fn test_runtime() -> (Runtime, ShownPanels, HideCount) {
    let (runtime, shown, hides, _, _, _) = test_runtime_with_overlay();
    (runtime, shown, hides)
}

pub(super) fn test_mapping() -> GeometryMapping {
    let info = CaptureInfo::new(2560, 1440, Some("HDMI-A-1".into()), None);
    let output = overglot_core::OutputInfo::new("HDMI-A-1", 2560, 1440, 1.0).unwrap();
    calibrate(&info, &[output], None, None).unwrap()
}
