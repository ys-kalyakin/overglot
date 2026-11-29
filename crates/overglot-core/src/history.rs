//! One dialogue line retained for the in-game translation-history reader.

/// The translation state of a history record.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HistoryState {
    /// The line has been displayed but its translation has not finished.
    Pending,
    /// The line has a finished translation.
    Ready,
    /// The translation failed; the source text stays available.
    Failed,
}

/// A dialogue line that entered the visible overlay history.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HistoryEntry {
    source: String,
    translation: Option<String>,
    state: HistoryState,
}

impl HistoryEntry {
    /// A line that is visible but still waiting for its translation.
    pub fn pending(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            translation: None,
            state: HistoryState::Pending,
        }
    }

    /// A line with a finished translation.
    pub fn ready(source: impl Into<String>, translation: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            translation: Some(translation.into()),
            state: HistoryState::Ready,
        }
    }

    /// A line whose translation failed.
    pub fn failed(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            translation: None,
            state: HistoryState::Failed,
        }
    }

    /// The recognized source text.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// The finished translation, when one exists.
    pub fn translation(&self) -> Option<&str> {
        self.translation.as_deref()
    }

    pub fn state(&self) -> HistoryState {
        self.state
    }

    pub fn is_failed(&self) -> bool {
        self.state == HistoryState::Failed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_keeps_only_the_source() {
        let entry = HistoryEntry::pending("source line");
        assert_eq!(entry.state(), HistoryState::Pending);
        assert_eq!(entry.source(), "source line");
        assert_eq!(entry.translation(), None);
        assert!(!entry.is_failed());
    }

    #[test]
    fn ready_carries_source_and_translation() {
        let entry = HistoryEntry::ready("source line", "перевод");
        assert_eq!(entry.state(), HistoryState::Ready);
        assert_eq!(entry.source(), "source line");
        assert_eq!(entry.translation(), Some("перевод"));
        assert!(!entry.is_failed());
    }

    #[test]
    fn failed_keeps_the_source_without_a_translation() {
        let entry = HistoryEntry::failed("source line");
        assert_eq!(entry.state(), HistoryState::Failed);
        assert_eq!(entry.source(), "source line");
        assert_eq!(entry.translation(), None);
        assert!(entry.is_failed());
    }
}
