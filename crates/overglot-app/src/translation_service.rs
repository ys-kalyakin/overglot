use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use overglot_core::{TranslationError, TranslationRequest, Translator};
use overglot_translation::{hygiene::clean_output, translator::OpenAiTranslator};

use crate::pipeline::state::TranslationTag;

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
/// request; cancel-all aborts the whole pool.
pub struct TranslationService {
    runtime: Option<tokio::runtime::Runtime>,
    translator: Arc<dyn Translator>,
    results: mpsc::Receiver<TranslationEvent>,
    result_tx: mpsc::Sender<TranslationEvent>,
    in_flight: HashMap<TranslationTag, tokio::task::JoinHandle<()>>,
    queued: VecDeque<(TranslationRequest, TranslationTag)>,
    max_in_flight: usize,
}

impl TranslationService {
    pub fn new(
        translator: Arc<dyn Translator>,
        max_in_flight: usize,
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
        Ok(Self {
            runtime: Some(runtime),
            translator,
            results,
            result_tx,
            in_flight: HashMap::new(),
            queued: VecDeque::new(),
            max_in_flight: max_in_flight.clamp(1, 5),
        })
    }

    /// Warms the TLS connection. Failures are ignored by design.
    pub fn warmup(&self, translator: &OpenAiTranslator) {
        if let Some(runtime) = &self.runtime {
            let _ = runtime.block_on(translator.client().warmup());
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
            let translator = self.translator.clone();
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
                let result = translator
                    .translate_stream(&request, &sink)
                    .await
                    .and_then(|raw| clean_output(&raw));
                let _ = result_tx.send(TranslationEvent::Finished {
                    tag,
                    result,
                    duration_ms: started.elapsed().as_millis() as u64,
                });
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
    use std::time::Duration;

    use async_trait::async_trait;
    use overglot_core::{TranslationContext, TranslationDeltaSink, TranslationRequest};

    use super::*;

    struct FakeTranslator;

    #[async_trait]
    impl Translator for FakeTranslator {
        fn name(&self) -> &str {
            "fake"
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
            Ok(format!("  translated: {}  ", request.source_text()))
        }
    }

    struct StreamingTranslator;

    #[async_trait]
    impl Translator for StreamingTranslator {
        fn name(&self) -> &str {
            "streaming"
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
        let mut deltas = Vec::new();
        for _ in 0..400 {
            service.poll();
            while let Some(event) = service.try_event() {
                match event {
                    TranslationEvent::Delta { text, .. } => deltas.push(text),
                    TranslationEvent::Finished { tag, result, .. } => {
                        return (tag, result, deltas);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no finished translation event");
    }

    #[test]
    fn a_translation_result_is_cleaned_and_tagged() {
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 2).unwrap();
        service.start(request("こんにちは"), tag(7));
        let (event_tag, result, deltas) = wait_finished(&mut service);
        assert_eq!(event_tag, tag(7));
        assert_eq!(result.unwrap(), "translated: こんにちは");
        assert!(deltas.is_empty(), "non-streaming translator emitted deltas");
    }

    #[test]
    fn streaming_deltas_are_forwarded_before_the_finished_event() {
        let mut service = TranslationService::new(Arc::new(StreamingTranslator), 2).unwrap();
        service.start(request("こんにちは"), tag(7));
        let (event_tag, result, deltas) = wait_finished(&mut service);
        assert_eq!(event_tag, tag(7));
        assert_eq!(result.unwrap(), "Привет");
        assert_eq!(deltas, vec!["При", "вет"]);
    }

    #[test]
    fn a_mid_stream_failure_finishes_with_an_error_and_keeps_deltas() {
        let mut service = TranslationService::new(Arc::new(FailingStreamTranslator), 2).unwrap();
        service.start(request("こんにちは"), tag(7));
        let (event_tag, result, deltas) = wait_finished(&mut service);
        assert_eq!(event_tag, tag(7));
        assert!(result.is_err());
        assert_eq!(deltas, vec!["part"]);
    }

    #[test]
    fn two_requests_run_concurrently_and_deliver_out_of_order() {
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 2).unwrap();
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
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 1).unwrap();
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
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 2).unwrap();
        service.start(request("slow line"), tag(1));
        service.start(request("fast line"), tag(2));
        service.cancel(tag(1));

        let (event_tag, _, _) = wait_finished(&mut service);
        assert_eq!(event_tag, tag(2));
        assert!(service.try_event().is_none());
    }

    #[test]
    fn cancel_all_stops_in_flight_and_queued_work() {
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 1).unwrap();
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
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 1).unwrap();
        service.set_max_in_flight(3);
        assert_eq!(service.max_in_flight(), 3);
        service.start(request("slow 1"), tag(1));
        service.start(request("slow 2"), tag(2));
        service.start(request("slow 3"), tag(3));
        assert_eq!(service.in_flight(), 3);
        service.set_max_in_flight(1);
        assert_eq!(service.max_in_flight(), 1);
    }
}
