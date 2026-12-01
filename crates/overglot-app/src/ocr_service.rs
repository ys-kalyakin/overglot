use std::{
    sync::mpsc::{self, Receiver, SyncSender, TrySendError},
    thread::{self, JoinHandle},
    time::Instant,
};

use overglot_core::{Frame, OcrEngine, OcrError, OcrOutcome, Wake, WakingSender};

pub enum OcrEvent {
    Warmup(Result<(), OcrError>),
    Result {
        generation: u64,
        outcome: Result<OcrOutcome, OcrError>,
        duration_ms: u64,
    },
}

enum Command {
    Warmup { width: u32, height: u32 },
    Recognize { frame: Frame, generation: u64 },
    Shutdown,
}

/// A single blocking OCR worker. Jobs are processed in order; the pipeline is
/// responsible for keeping at most one in flight.
pub struct OcrService {
    jobs: SyncSender<Command>,
    events: Receiver<OcrEvent>,
    worker: Option<JoinHandle<()>>,
}

impl OcrService {
    pub fn start(engine: Box<dyn OcrEngine>) -> Self {
        Self::start_with_wake(engine, Wake::default())
    }

    pub fn start_with_wake(engine: Box<dyn OcrEngine>, wake: Wake) -> Self {
        let (jobs, job_rx) = mpsc::sync_channel(4);
        let (event_tx, events) = mpsc::channel();
        let event_tx = WakingSender::new(event_tx, wake);
        let worker = thread::Builder::new()
            .name("overglot-ocr".into())
            .spawn(move || {
                while let Ok(command) = job_rx.recv() {
                    match command {
                        Command::Warmup { width, height } => {
                            let _ = event_tx.send(OcrEvent::Warmup(engine.warmup(width, height)));
                        }
                        Command::Recognize { frame, generation } => {
                            let started = Instant::now();
                            let outcome = engine.recognize(&frame);
                            let _ = event_tx.send(OcrEvent::Result {
                                generation,
                                outcome,
                                duration_ms: started.elapsed().as_millis() as u64,
                            });
                        }
                        Command::Shutdown => break,
                    }
                }
            })
            .expect("spawn OCR worker");
        Self {
            jobs,
            events,
            worker: Some(worker),
        }
    }

    pub fn warmup(&self, width: u32, height: u32) {
        let _ = self.jobs.send(Command::Warmup { width, height });
    }

    /// Queues one recognition job. Returns false when the worker queue is
    /// full; the caller lets the next frame try again.
    pub fn submit(&self, frame: Frame, generation: u64) -> bool {
        match self.jobs.try_send(Command::Recognize { frame, generation }) {
            Ok(()) => true,
            Err(TrySendError::Full(_)) => false,
            Err(TrySendError::Disconnected(_)) => false,
        }
    }

    pub fn try_event(&self) -> Option<OcrEvent> {
        self.events.try_recv().ok()
    }
}

impl Drop for OcrService {
    fn drop(&mut self) {
        let _ = self.jobs.send(Command::Shutdown);
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };

    use overglot_core::Language;

    use super::*;

    struct FakeEngine {
        recognitions: Arc<AtomicUsize>,
        warmups: Arc<AtomicUsize>,
    }

    impl OcrEngine for FakeEngine {
        fn name(&self) -> &str {
            "fake"
        }

        fn warmup(&self, width: u32, height: u32) -> Result<(), OcrError> {
            assert!(width > 0 && height > 0);
            self.warmups.fetch_add(1, Ordering::SeqCst);
            Ok(())
        }

        fn recognize(&self, _frame: &Frame) -> Result<OcrOutcome, OcrError> {
            self.recognitions.fetch_add(1, Ordering::SeqCst);
            Ok(OcrOutcome::from_text("テスト", 0.9, Language::Ja).unwrap())
        }
    }

    fn frame() -> Frame {
        Frame::new(1, 1, 8, 8, vec![0u8; 8 * 8 * 4]).unwrap()
    }

    #[test]
    fn result_wakes_the_runtime() {
        let (wake, wake_rx) = Wake::channel();
        let service = OcrService::start_with_wake(
            Box::new(FakeEngine {
                recognitions: Arc::new(AtomicUsize::new(0)),
                warmups: Arc::new(AtomicUsize::new(0)),
            }),
            wake,
        );

        assert!(service.submit(frame(), 7));
        wake_rx
            .recv_timeout(std::time::Duration::from_secs(2))
            .expect("OCR result wake");
        assert!(matches!(service.try_event(), Some(OcrEvent::Result { .. })));
    }

    #[test]
    fn warmup_and_recognition_run_on_the_worker() {
        let recognitions = Arc::new(AtomicUsize::new(0));
        let warmups = Arc::new(AtomicUsize::new(0));
        let service = OcrService::start(Box::new(FakeEngine {
            recognitions: recognitions.clone(),
            warmups: warmups.clone(),
        }));
        service.warmup(64, 32);
        assert!(service.submit(frame(), 7));

        let mut saw_warmup = false;
        let mut saw_result = false;
        for _ in 0..100 {
            while let Some(event) = service.try_event() {
                match event {
                    OcrEvent::Warmup(result) => {
                        result.unwrap();
                        saw_warmup = true;
                    }
                    OcrEvent::Result {
                        generation,
                        outcome,
                        ..
                    } => {
                        assert_eq!(generation, 7);
                        assert!(matches!(outcome.unwrap(), OcrOutcome::Text { .. }));
                        saw_result = true;
                    }
                }
            }
            if saw_warmup && saw_result {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(saw_warmup);
        assert!(saw_result);
        assert_eq!(warmups.load(Ordering::SeqCst), 1);
        assert_eq!(recognitions.load(Ordering::SeqCst), 1);
    }
}
