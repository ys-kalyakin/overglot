//! Coalescing wake signal shared by the runtime and its producers.

use std::sync::mpsc::{Receiver, SendError, Sender, SyncSender, TrySendError};

/// A cloneable handle that wakes the runtime without carrying an event payload.
///
/// The channel has capacity one, so repeated signals coalesce while the runtime
/// is busy. Producers must publish their event before calling [`Wake::wake`].
#[derive(Clone, Debug, Default)]
pub struct Wake {
    tx: Option<SyncSender<()>>,
}

impl Wake {
    /// Creates a wake handle and the receiver the runtime blocks on.
    pub fn channel() -> (Self, Receiver<()>) {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        (Self { tx: Some(tx) }, rx)
    }

    /// Signals the runtime. A full or closed channel is harmless: the runtime
    /// drains all event sources after any wake, and a closed runtime is gone.
    pub fn wake(&self) {
        if let Some(tx) = &self.tx {
            match tx.try_send(()) {
                Ok(()) | Err(TrySendError::Full(())) | Err(TrySendError::Disconnected(())) => {}
            }
        }
    }
}

/// Sends a value and then wakes the runtime, making the ordering structural.
#[derive(Debug)]
pub struct WakingSender<T> {
    tx: Sender<T>,
    wake: Wake,
}

impl<T> WakingSender<T> {
    pub fn new(tx: Sender<T>, wake: Wake) -> Self {
        Self { tx, wake }
    }

    pub fn send(&self, value: T) -> Result<(), SendError<T>> {
        self.tx.send(value)?;
        self.wake.wake();
        Ok(())
    }
}

impl<T> Clone for WakingSender<T> {
    fn clone(&self) -> Self {
        Self {
            tx: self.tx.clone(),
            wake: self.wake.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, TryRecvError};

    use super::*;

    #[test]
    fn coalesces_repeated_signals() {
        let (wake, rx) = Wake::channel();
        wake.wake();
        wake.wake();
        wake.wake();

        assert!(rx.try_recv().is_ok());
        assert_eq!(rx.try_recv(), Err(TryRecvError::Empty));
    }

    #[test]
    fn clones_share_the_signal() {
        let (wake, rx) = Wake::channel();
        let clone = wake.clone();
        clone.wake();

        assert!(rx.try_recv().is_ok());
    }

    #[test]
    fn default_and_disconnected_are_noops() {
        Wake::default().wake();

        let (wake, rx) = Wake::channel();
        drop(rx);
        wake.wake();
    }

    #[test]
    fn waking_sender_publishes_before_signalling() {
        let (wake, wake_rx) = Wake::channel();
        let (tx, rx) = mpsc::channel();
        let sender = WakingSender::new(tx, wake);

        sender.send("event").unwrap();
        assert!(wake_rx.try_recv().is_ok());
        assert_eq!(rx.try_recv(), Ok("event"));
    }
}
