use std::sync::{Arc, Mutex, MutexGuard};

use overglot_core::Frame;

/// A latest-frame-only slot shared between a capture thread and the pipeline.
///
/// A slow consumer misses intermediate frames instead of building a backlog.
/// The slot also carries the stream-end flag and the reason the stream ended.
#[derive(Clone, Debug)]
pub struct LatestFrame {
    inner: Arc<Mutex<LatestInner>>,
}

#[derive(Debug, Default)]
struct LatestInner {
    pending: Option<Frame>,
    ended: bool,
    end_reason: Option<String>,
}

impl Default for LatestFrame {
    fn default() -> Self {
        Self {
            inner: Arc::new(Mutex::new(LatestInner::default())),
        }
    }
}

impl LatestFrame {
    pub fn new() -> Self {
        Self::default()
    }

    /// Replaces the pending frame with `frame`. Publishing after the stream has
    /// ended keeps the ended flag; the frame is still delivered once.
    pub fn publish(&self, frame: Frame) {
        let mut inner = self.lock();
        inner.pending = Some(frame);
    }

    /// Takes the newest frame if one arrived since the last call.
    pub fn take(&self) -> Option<Frame> {
        self.lock().pending.take()
    }

    /// Marks the stream as ended. The flag is sticky; an existing reason is
    /// kept.
    pub fn mark_ended(&self) {
        self.lock().ended = true;
    }

    /// Marks the stream as ended and records why. The first reason wins so a
    /// later shutdown does not hide the real failure.
    pub fn mark_ended_with(&self, reason: impl Into<String>) {
        let mut inner = self.lock();
        inner.ended = true;
        if inner.end_reason.is_none() {
            inner.end_reason = Some(reason.into());
        }
    }

    pub fn is_ended(&self) -> bool {
        self.lock().ended
    }

    pub fn ended_reason(&self) -> Option<String> {
        self.lock().end_reason.clone()
    }

    fn lock(&self) -> MutexGuard<'_, LatestInner> {
        // A panic while holding the lock cannot corrupt the slot: the inner
        // value is a plain Option and two flags.
        self.inner.lock().unwrap_or_else(|error| error.into_inner())
    }
}
