use std::sync::{Arc, Mutex, MutexGuard};

use overglot_core::{Frame, Wake};

/// A latest-frame-only slot shared between a capture thread and the pipeline.
///
/// A slow consumer misses intermediate frames instead of building a backlog.
/// The slot also carries the stream-end flag and the reason the stream ended.
#[derive(Clone, Debug)]
pub struct LatestFrame {
    inner: Arc<Mutex<LatestInner>>,
    wake: Wake,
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
            wake: Wake::default(),
        }
    }
}

impl LatestFrame {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_wake(wake: Wake) -> Self {
        Self {
            inner: Arc::new(Mutex::new(LatestInner::default())),
            wake,
        }
    }

    /// Replaces the pending frame with `frame`. Publishing after the stream has
    /// ended keeps the ended flag; the frame is still delivered once.
    pub fn publish(&self, frame: Frame) {
        let mut inner = self.lock();
        inner.pending = Some(frame);
        drop(inner);
        self.wake.wake();
    }

    /// Takes the newest frame if one arrived since the last call.
    pub fn take(&self) -> Option<Frame> {
        self.lock().pending.take()
    }

    /// Marks the stream as ended. The flag is sticky; an existing reason is
    /// kept.
    pub fn mark_ended(&self) {
        self.lock().ended = true;
        self.wake.wake();
    }

    /// Marks the stream as ended and records why. The first reason wins so a
    /// later shutdown does not hide the real failure.
    pub fn mark_ended_with(&self, reason: impl Into<String>) {
        let mut inner = self.lock();
        inner.ended = true;
        if inner.end_reason.is_none() {
            inner.end_reason = Some(reason.into());
        }
        drop(inner);
        self.wake.wake();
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
