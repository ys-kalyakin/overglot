use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

use overglot_core::{TranslationError, TranslationRequest, Translator};
use overglot_translation::{hygiene::clean_output, translator::DeepSeekTranslator};

use crate::pipeline::state::TranslationTag;

pub struct TranslationEvent {
    pub tag: TranslationTag,
    pub result: Result<String, TranslationError>,
    pub duration_ms: u64,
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
    pub fn warmup(&self, translator: &DeepSeekTranslator) {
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
            let handle = runtime.spawn(async move {
                let started = Instant::now();
                let result = translator
                    .translate(&request)
                    .await
                    .and_then(|raw| clean_output(&raw));
                let _ = result_tx.send(TranslationEvent {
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
    use overglot_core::{TranslationContext, TranslationRequest};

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

    fn wait_event(service: &mut TranslationService) -> TranslationEvent {
        for _ in 0..400 {
            service.poll();
            if let Some(event) = service.try_event() {
                return event;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("no translation event");
    }

    #[test]
    fn a_translation_result_is_cleaned_and_tagged() {
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 2).unwrap();
        service.start(request("こんにちは"), tag(7));
        let event = wait_event(&mut service);
        assert_eq!(event.tag, tag(7));
        assert_eq!(event.result.unwrap(), "translated: こんにちは");
    }

    #[test]
    fn two_requests_run_concurrently_and_deliver_out_of_order() {
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 2).unwrap();
        service.start(request("slow line"), tag(1));
        service.start(request("fast line"), tag(2));
        assert_eq!(service.in_flight(), 2);
        assert_eq!(service.queued(), 0);

        let first = wait_event(&mut service);
        assert_eq!(first.tag, tag(2), "the fast request should finish first");
        let second = wait_event(&mut service);
        assert_eq!(second.tag, tag(1));
    }

    #[test]
    fn the_configured_limit_queues_extra_requests() {
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 1).unwrap();
        service.start(request("slow line"), tag(1));
        service.start(request("fast line"), tag(2));
        assert_eq!(service.in_flight(), 1);
        assert_eq!(service.queued(), 1);

        let first = wait_event(&mut service);
        assert_eq!(first.tag, tag(1));
        let second = wait_event(&mut service);
        assert_eq!(second.tag, tag(2));
    }

    #[test]
    fn cancelling_one_tag_does_not_cancel_another_request() {
        let mut service = TranslationService::new(Arc::new(FakeTranslator), 2).unwrap();
        service.start(request("slow line"), tag(1));
        service.start(request("fast line"), tag(2));
        service.cancel(tag(1));

        let event = wait_event(&mut service);
        assert_eq!(event.tag, tag(2));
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
