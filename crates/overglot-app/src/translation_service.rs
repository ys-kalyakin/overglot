use std::sync::mpsc;
use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
    time::{Duration, Instant},
};

use overglot_core::{
    EngineKind, TranslationError, TranslationRequest, Translator, Wake, WakingSender,
};
use overglot_translation::client::OpenAiClient;
use overglot_translation::engine::{ChainFailure, translate_chain};
use overglot_translation::gigachat::GigaChatClient;
use overglot_translation::hygiene::clean_output;

use crate::pipeline::state::TranslationTag;

/// One failed engine attempt inside the chain, with its reason.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EngineFailure {
    pub engine: EngineKind,
    pub reason: String,
}

impl From<&ChainFailure> for EngineFailure {
    fn from(failure: &ChainFailure) -> Self {
        Self {
            engine: failure.engine,
            reason: failure.reason.clone(),
        }
    }
}

pub enum TranslationEvent {
    Delta {
        tag: TranslationTag,
        text: String,
        elapsed_ms: u64,
    },
    Finished {
        tag: TranslationTag,
        result: Result<String, TranslationError>,
        duration_ms: u64,
        /// The engine that served the line: `Some` on success, `None` when
        /// the whole chain failed.
        engine: Option<EngineKind>,
        /// How many fallback attempts the chain made after the primary.
        fallbacks: u32,
        /// The failure reason of each attempted engine, in chain order.
        failures: Vec<EngineFailure>,
    },
}

impl TranslationEvent {
    pub fn tag(&self) -> TranslationTag {
        match self {
            Self::Delta { tag, .. } | Self::Finished { tag, .. } => *tag,
        }
    }
}

/// Runs up to `max_in_flight` translation futures on a private Tokio runtime
/// and keeps the rest in a FIFO queue. Cancelling one tag aborts only that
/// request; cancel-all aborts the whole pool. Each request walks the ordered
/// engine chain inside one slot, falling through on any engine failure.
#[derive(Clone)]
pub enum WarmupClient {
    OpenAi(OpenAiClient),
    GigaChat(GigaChatClient),
}

impl WarmupClient {
    async fn warmup(&self) {
        match self {
            Self::OpenAi(client) => {
                let _ = client.warmup().await;
            }
            Self::GigaChat(client) => {
                let _ = client.warmup().await;
            }
        }
    }
}

pub struct TranslationService {
    runtime: Option<tokio::runtime::Runtime>,
    engines: Vec<Arc<dyn Translator>>,
    /// The primary network engine's client for connection warmup, when the
    /// chain has one. Kept outside the trait objects because warmup is
    /// engine-specific.
    warmup_client: Option<WarmupClient>,
    deadline: Duration,
    results: mpsc::Receiver<TranslationEvent>,
    result_tx: WakingSender<TranslationEvent>,
    in_flight: HashMap<TranslationTag, tokio::task::JoinHandle<()>>,
    queued: VecDeque<(TranslationRequest, TranslationTag)>,
    max_in_flight: usize,
}

impl TranslationService {
    pub fn new(
        engines: Vec<Arc<dyn Translator>>,
        warmup_client: Option<WarmupClient>,
        deadline: Duration,
        max_in_flight: usize,
    ) -> Result<Self, TranslationError> {
        Self::with_wake(
            engines,
            warmup_client,
            deadline,
            max_in_flight,
            Wake::default(),
        )
    }

    pub fn with_wake(
        engines: Vec<Arc<dyn Translator>>,
        warmup_client: Option<WarmupClient>,
        deadline: Duration,
        max_in_flight: usize,
        wake: Wake,
    ) -> Result<Self, TranslationError> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(max_in_flight.clamp(1, 5))
            .enable_all()
            .build()
            .map_err(|error| {
                TranslationError::Provider(format!(
                    "could not start the translation worker: {error}"
                ))
            })?;
        let (result_tx, results) = mpsc::channel();
        let result_tx = WakingSender::new(result_tx, wake);
        Ok(Self {
            runtime: Some(runtime),
            engines,
            warmup_client,
            deadline,
            results,
            result_tx,
            in_flight: HashMap::new(),
            queued: VecDeque::new(),
            max_in_flight: max_in_flight.clamp(1, 5),
        })
    }

    /// Warms the TLS connection of the `openai` engine when the chain has
    /// one. Failures are ignored by design.
    pub fn warmup(&self) {
        if let (Some(runtime), Some(client)) = (&self.runtime, &self.warmup_client) {
            runtime.block_on(client.warmup());
        }
    }

    pub fn set_max_in_flight(&mut self, limit: usize) {
        self.max_in_flight = limit.clamp(1, 5);
        self.reap();
        self.pump();
    }

    pub fn max_in_flight(&self) -> usize {
        self.max_in_flight
    }

    pub fn start(&mut self, request: TranslationRequest, tag: TranslationTag) {
        self.queued.push_back((request, tag));
        self.reap();
        self.pump();
    }

    /// Aborts one request and removes it from the queue.
    pub fn cancel(&mut self, tag: TranslationTag) {
        if let Some(handle) = self.in_flight.remove(&tag) {
            handle.abort();
        }
        self.queued.retain(|(_, queued)| *queued != tag);
        self.pump();
    }

    /// Aborts the request for a line, whatever its session generation.
    pub fn cancel_line(&mut self, seq: u64, revision: u64) {
        let tag = self
            .in_flight
            .keys()
            .find(|tag| tag.seq == seq && tag.revision == revision)
            .copied();
        if let Some(tag) = tag {
            self.cancel(tag);
            return;
        }
        let before = self.queued.len();
        self.queued
            .retain(|(_, tag)| !(tag.seq == seq && tag.revision == revision));
        if self.queued.len() != before {
            self.pump();
        }
    }

    /// Aborts every request and clears the queue.
    pub fn cancel_all(&mut self) {
        for (_, handle) in self.in_flight.drain() {
            handle.abort();
        }
        self.queued.clear();
    }

    pub fn in_flight(&self) -> usize {
        self.in_flight.len()
    }

    pub fn queued(&self) -> usize {
        self.queued.len()
    }

    pub fn try_event(&mut self) -> Option<TranslationEvent> {
        self.reap();
        let event = self.results.try_recv().ok();
        self.pump();
        event
    }

    /// Reaps finished tasks and starts queued work in freed slots.
    pub fn poll(&mut self) {
        self.reap();
        self.pump();
    }

    fn reap(&mut self) {
        let finished: Vec<TranslationTag> = self
            .in_flight
            .iter()
            .filter(|(_, handle)| handle.is_finished())
            .map(|(tag, _)| *tag)
            .collect();
        for tag in finished {
            self.in_flight.remove(&tag);
        }
    }

    fn pump(&mut self) {
        let Some(runtime) = &self.runtime else {
            return;
        };
        while self.in_flight.len() < self.max_in_flight {
            let Some((request, tag)) = self.queued.pop_front() else {
                break;
            };
            let engines = self.engines.clone();
            let deadline = self.deadline;
            let result_tx = self.result_tx.clone();
            let delta_tx = self.result_tx.clone();
            let handle = runtime.spawn(async move {
                let started = Instant::now();
                let sink = move |delta: &str| {
                    let _ = delta_tx.send(TranslationEvent::Delta {
                        tag,
                        text: delta.to_owned(),
                        elapsed_ms: started.elapsed().as_millis() as u64,
                    });
                };
                // One slot walks the whole chain; streaming partials only
                // come from attempts whose engine streams.
                let chain = translate_chain(&engines, &request, Some(deadline), Some(&sink)).await;
                let event = match chain {
                    Ok(result) => {
                        let engine = result.engine;
                        let fallbacks = result.fallbacks;
                        let failures: Vec<EngineFailure> =
                            result.failures.iter().map(EngineFailure::from).collect();
                        match clean_output(&result.text) {
                            Ok(text) => TranslationEvent::Finished {
                                tag,
                                result: Ok(text),
                                duration_ms: started.elapsed().as_millis() as u64,
                                engine: Some(engine),
                                fallbacks,
                                failures,
                            },
                            Err(error) => TranslationEvent::Finished {
                                tag,
                                result: Err(error),
                                duration_ms: started.elapsed().as_millis() as u64,
                                engine: Some(engine),
                                fallbacks,
                                failures,
                            },
                        }
                    }
                    Err(error) => TranslationEvent::Finished {
                        tag,
                        result: Err(error),
                        duration_ms: started.elapsed().as_millis() as u64,
                        engine: None,
                        fallbacks: 0,
                        failures: Vec::new(),
                    },
                };
                let _ = result_tx.send(event);
            });
            self.in_flight.insert(tag, handle);
        }
    }
}

impl Drop for TranslationService {
    fn drop(&mut self) {
        self.cancel_all();
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(Duration::from_millis(500));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{
            Arc,
            atomic::{AtomicUsize, Ordering},
        },
        time::Duration,
    };

    use async_trait::async_trait;
    use overglot_core::{EngineKind, TranslationContext, TranslationDeltaSink, TranslationRequest};

    use super::*;

    struct FakeTranslator;

    #[async_trait]
    impl Translator for FakeTranslator {
        fn name(&self) -> &str {
            "fake"
        }

        fn kind(&self) -> EngineKind {
            EngineKind::OpenAi
        }

        async fn translate(
            &self,
            request: &TranslationRequest,
        ) -> Result<String, TranslationError> {
            let delay = if request.source_text().contains("slow") {
                150
            } else {
                10
            };
            tokio::time::sleep(Duration::from_millis(delay)).await;
            Ok(format!("  переведено: {}  ", request.source_text()))
        }
    }

    struct StreamingTranslator;

    #[async_trait]
    impl Translator for StreamingTranslator {
        fn name(&self) -> &str {
            "streaming"
        }

        fn kind(&self) -> EngineKind {
            EngineKind::OpenAi
        }

        async fn translate(
            &self,
            request: &TranslationRequest,
        ) -> Result<String, TranslationError> {
            Ok(request.source_text().to_owned())
        }

        async fn translate_stream(
            &self,
            _request: &TranslationRequest,
            sink: &dyn TranslationDeltaSink,
        ) -> Result<String, TranslationError> {
            sink.send("При");
            sink.send("вет");
            Ok("  Привет  ".to_owned())
        }
    }

    struct FailingStreamTranslator;

    #[async_trait]
    impl Translator for FailingStreamTranslator {
        fn name(&self) -> &str {
            "failing-stream"
        }

        fn kind(&self) -> EngineKind {
            EngineKind::OpenAi
        }

        async fn translate(
            &self,
            _request: &TranslationRequest,
        ) -> Result<String, TranslationError> {
            Err(TranslationError::Provider("stream failed".into()))
        }

        async fn translate_stream(
            &self,
            _request: &TranslationRequest,
            sink: &dyn TranslationDeltaSink,
        ) -> Result<String, TranslationError> {
            sink.send("part");
            Err(TranslationError::Provider("stream failed".into()))
        }
    }

    /// Fails with a provider error after a short delay.
    struct FailingTranslator(Arc<AtomicUsize>);

    #[async_trait]
    impl Translator for FailingTranslator {
        fn name(&self) -> &str {
            "failing"
        }

        fn kind(&self) -> EngineKind {
            EngineKind::Deepl
        }

        async fn translate(
            &self,
            _request: &TranslationRequest,
        ) -> Result<String, TranslationError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(10)).await;
            Err(TranslationError::Provider("deepl refused".into()))
        }
    }

    /// A plain-text engine: never streams, echoes final text only.
    struct PlainTextTranslator(Arc<AtomicUsize>);

    #[async_trait]
    impl Translator for PlainTextTranslator {
        fn name(&self) -> &str {
            "plain"
        }

        fn kind(&self) -> EngineKind {
            EngineKind::Google
        }

        async fn translate(
            &self,
            request: &TranslationRequest,
        ) -> Result<String, TranslationError> {
            self.0.fetch_add(1, Ordering::SeqCst);
            tokio::time::sleep(Duration::from_millis(5)).await;
            Ok(format!("просто: {}", request.source_text()))
        }
    }

    fn tag(seq: u64) -> TranslationTag {
        TranslationTag {
            generation: 1,
            seq,
            revision: 1,
        }
    }

    fn request(text: &str) -> TranslationRequest {
        TranslationRequest::new(
            text,
            TranslationContext::new(Vec::new(), "", "ru").unwrap(),
            tag(1).generation,
        )
        .unwrap()
    }

    fn wait_finished(
        service: &mut TranslationService,
    ) -> (
        TranslationTag,
        Result<String, TranslationError>,
        Vec<String>,
    ) {
        wait_full(service)
            .map(|(tag, result, deltas, _)| (tag, result, deltas))
            .unwrap()
    }

    /// The tag, result, streamed deltas and engine metadata of one finish.
    type FullEvent = (
        TranslationTag,
        Result<String, TranslationError>,
        Vec<String>,
        FinishedMeta,
    );

    /// Waits for the next finished event and returns it whole.
    fn wait_full(service: &mut TranslationService) -> Option<FullEvent> {
        let mut deltas = Vec::new();
        for _ in 0..400 {
            service.poll();
            while let Some(event) = service.try_event() {
                match event {
                    TranslationEvent::Delta { text, .. } => deltas.push(text),
                    TranslationEvent::Finished {
                        tag,
                        result,
                        engine,
                        fallbacks,
                        failures,
                        ..
                    } => {
                        return Some((
                            tag,
                            result,
                            deltas,
                            FinishedMeta {
                                engine,
                                fallbacks,
                                failures,
                            },
                        ));
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    struct FinishedMeta {
        engine: Option<EngineKind>,
        fallbacks: u32,
        failures: Vec<EngineFailure>,
    }

    #[test]
    fn a_translation_result_is_cleaned_and_tagged() {
        let mut service = TranslationService::new(
            vec![Arc::new(FakeTranslator)],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();
        service.start(request("こんにちは"), tag(7));
        let (event_tag, result, deltas) = wait_finished(&mut service);
        assert_eq!(event_tag, tag(7));
        assert_eq!(result.unwrap(), "переведено: こんにちは");
        assert!(deltas.is_empty(), "non-streaming translator emitted deltas");
    }

    #[test]
    fn streaming_deltas_are_forwarded_before_the_finished_event() {
        let mut service = TranslationService::new(
            vec![Arc::new(StreamingTranslator)],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();
        service.start(request("こんにちは"), tag(7));
        let (event_tag, result, deltas) = wait_finished(&mut service);
        assert_eq!(event_tag, tag(7));
        assert_eq!(result.unwrap(), "Привет");
        assert_eq!(deltas, vec!["При", "вет"]);
    }

    #[test]
    fn streamed_and_finished_events_wake_the_runtime() {
        let (wake, wake_rx) = Wake::channel();
        let mut service = TranslationService::with_wake(
            vec![Arc::new(StreamingTranslator)],
            None,
            Duration::from_secs(10),
            2,
            wake,
        )
        .unwrap();
        service.start(request("こんにちは"), tag(7));

        let mut deltas = Vec::new();
        let mut finished = None;
        for _ in 0..100 {
            let _ = wake_rx.recv_timeout(Duration::from_secs(1));
            service.poll();
            while let Some(event) = service.try_event() {
                match event {
                    TranslationEvent::Delta { text, .. } => deltas.push(text),
                    TranslationEvent::Finished { result, .. } => {
                        finished = Some(result);
                    }
                }
            }
            if finished.is_some() {
                break;
            }
        }

        assert_eq!(deltas, vec!["При", "вет"]);
        assert_eq!(finished.unwrap().unwrap(), "Привет");
    }

    #[test]
    fn a_mid_stream_failure_finishes_with_an_error_and_keeps_deltas() {
        let mut service = TranslationService::new(
            vec![Arc::new(FailingStreamTranslator)],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();
        service.start(request("こんにちは"), tag(7));
        let (event_tag, result, deltas) = wait_finished(&mut service);
        assert_eq!(event_tag, tag(7));
        assert!(result.is_err());
        assert_eq!(deltas, vec!["part"]);
    }

    #[test]
    fn two_requests_run_concurrently_and_deliver_out_of_order() {
        let mut service = TranslationService::new(
            vec![Arc::new(FakeTranslator)],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();
        service.start(request("slow line"), tag(1));
        service.start(request("fast line"), tag(2));
        assert_eq!(service.in_flight(), 2);
        assert_eq!(service.queued(), 0);

        let (first, _, _) = wait_finished(&mut service);
        assert_eq!(first, tag(2), "the fast request should finish first");
        let (second, _, _) = wait_finished(&mut service);
        assert_eq!(second, tag(1));
    }

    #[test]
    fn the_configured_limit_queues_extra_requests() {
        let mut service = TranslationService::new(
            vec![Arc::new(FakeTranslator)],
            None,
            Duration::from_secs(10),
            1,
        )
        .unwrap();
        service.start(request("slow line"), tag(1));
        service.start(request("fast line"), tag(2));
        assert_eq!(service.in_flight(), 1);
        assert_eq!(service.queued(), 1);

        let (first, _, _) = wait_finished(&mut service);
        assert_eq!(first, tag(1));
        let (second, _, _) = wait_finished(&mut service);
        assert_eq!(second, tag(2));
    }

    #[test]
    fn cancelling_one_tag_does_not_cancel_another_request() {
        let mut service = TranslationService::new(
            vec![Arc::new(FakeTranslator)],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();
        service.start(request("slow line"), tag(1));
        service.start(request("fast line"), tag(2));
        service.cancel(tag(1));

        let (event_tag, _, _) = wait_finished(&mut service);
        assert_eq!(event_tag, tag(2));
        assert!(service.try_event().is_none());
    }

    #[test]
    fn cancel_all_stops_in_flight_and_queued_work() {
        let mut service = TranslationService::new(
            vec![Arc::new(FakeTranslator)],
            None,
            Duration::from_secs(10),
            1,
        )
        .unwrap();
        service.start(request("slow line"), tag(1));
        service.start(request("fast line"), tag(2));
        service.cancel_all();
        assert_eq!(service.in_flight(), 0);
        assert_eq!(service.queued(), 0);
        std::thread::sleep(Duration::from_millis(200));
        assert!(service.try_event().is_none());
    }

    #[test]
    fn the_limit_can_be_raised_and_lowered_while_running() {
        let mut service = TranslationService::new(
            vec![Arc::new(FakeTranslator)],
            None,
            Duration::from_secs(10),
            1,
        )
        .unwrap();
        service.set_max_in_flight(3);
        assert_eq!(service.max_in_flight(), 3);
        service.start(request("slow 1"), tag(1));
        service.start(request("slow 2"), tag(2));
        service.start(request("slow 3"), tag(3));
        assert_eq!(service.in_flight(), 3);
        service.set_max_in_flight(1);
        assert_eq!(service.max_in_flight(), 1);
    }

    /// 2.3 + 2.5: a failing primary falls through to a working fallback, the
    /// finished event names the serving engine, and a later line starts from
    /// the primary again (per-request fallback, no permanent switchover).
    #[test]
    fn fallback_serves_each_line_but_the_next_line_starts_from_the_primary() {
        let primary_calls = Arc::new(AtomicUsize::new(0));
        let mut service = TranslationService::new(
            vec![
                Arc::new(FailingTranslator(Arc::clone(&primary_calls))),
                Arc::new(PlainTextTranslator(Arc::new(AtomicUsize::new(0)))),
            ],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();

        service.start(request("first line"), tag(1));
        let (event_tag, result, deltas, meta) = wait_full(&mut service).unwrap();
        assert_eq!(event_tag, tag(1));
        assert_eq!(result.unwrap(), "просто: first line");
        assert!(deltas.is_empty(), "the fallback is plain-text: no deltas");
        assert_eq!(meta.engine, Some(EngineKind::Google));
        assert_eq!(meta.fallbacks, 1);
        assert_eq!(
            meta.failures,
            vec![EngineFailure {
                engine: EngineKind::Deepl,
                reason: "translation provider failed: deepl refused".into(),
            }]
        );

        // The next line starts from the primary again: the failing engine is
        // attempted once more before the fallback serves it.
        service.start(request("second line"), tag(2));
        let (_, result, _, meta) = wait_full(&mut service).unwrap();
        assert_eq!(result.unwrap(), "просто: second line");
        assert_eq!(meta.engine, Some(EngineKind::Google));
        assert_eq!(
            primary_calls.load(Ordering::SeqCst),
            2,
            "per-request fallback"
        );
    }

    /// 2.4: streaming is restricted to attempts whose engine streams. A
    /// plain-text primary with streaming enabled delivers a final-only
    /// result; a fallback after partial text keeps the deltas but replaces
    /// them with the final text.
    #[test]
    fn streaming_comes_only_from_attempts_that_stream() {
        // Plain-text primary + streaming fallback: no deltas at all because
        // the primary succeeds without streaming.
        let mut service = TranslationService::new(
            vec![
                Arc::new(PlainTextTranslator(Arc::new(AtomicUsize::new(0)))),
                Arc::new(StreamingTranslator),
            ],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();
        service.start(request("こんにちは"), tag(1));
        let (_, result, deltas, meta) = wait_full(&mut service).unwrap();
        assert_eq!(result.unwrap(), "просто: こんにちは");
        assert!(deltas.is_empty(), "a plain-text primary never streams");
        assert_eq!(meta.engine, Some(EngineKind::Google));

        // Failing streaming primary + plain-text fallback: the partial text
        // is shown and the fallback's final result replaces it.
        let mut service = TranslationService::new(
            vec![
                Arc::new(FailingStreamTranslator),
                Arc::new(PlainTextTranslator(Arc::new(AtomicUsize::new(0)))),
            ],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();
        service.start(request("こんにちは"), tag(2));
        let (_, result, deltas, meta) = wait_full(&mut service).unwrap();
        assert_eq!(result.unwrap(), "просто: こんにちは");
        assert_eq!(
            deltas,
            vec!["part"],
            "partial text was shown before the fallback"
        );
        assert_eq!(meta.engine, Some(EngineKind::Google));
        assert_eq!(meta.fallbacks, 1);
    }

    /// The whole chain failing surfaces the last failure with no serving
    /// engine.
    #[test]
    fn an_exhausted_chain_reports_no_serving_engine() {
        let mut service = TranslationService::new(
            vec![
                Arc::new(FailingTranslator(Arc::new(AtomicUsize::new(0)))),
                Arc::new(FailingTranslator(Arc::new(AtomicUsize::new(0)))),
            ],
            None,
            Duration::from_secs(10),
            2,
        )
        .unwrap();
        service.start(request("こんにちは"), tag(3));
        let (_, result, _, meta) = wait_full(&mut service).unwrap();
        assert!(result.is_err());
        assert_eq!(meta.engine, None);
        assert_eq!(
            meta.fallbacks, 0,
            "the failure event carries no fallback count"
        );
    }
}
