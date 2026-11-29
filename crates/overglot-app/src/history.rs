//! Bounded in-memory history of dialogue lines shown in the overlay.

use std::collections::VecDeque;

use overglot_core::HistoryEntry;
use overglot_i18n::Language;

/// A history reader session the runtime polls without depending on Wayland.
pub trait ActiveHistoryReader {
    /// Returns the close result once the session ends.
    fn try_result(&mut self) -> Option<Result<(), String>>;
    /// Replaces the displayed entries and interface language.
    fn update(&mut self, entries: Vec<HistoryEntry>, language: Language);
    fn cancel(&mut self);
}

impl ActiveHistoryReader for overglot_overlay::history::HistorySession {
    fn try_result(&mut self) -> Option<Result<(), String>> {
        overglot_overlay::history::HistorySession::try_result(self)
            .map(|result| result.map(|_| ()).map_err(|error| error.to_string()))
    }

    fn update(&mut self, entries: Vec<HistoryEntry>, language: Language) {
        overglot_overlay::history::HistorySession::update(self, entries, language);
    }

    fn cancel(&mut self) {
        overglot_overlay::history::HistorySession::cancel(self);
    }
}

/// Number of dialogue lines retained for the history reader.
pub const HISTORY_CAPACITY: usize = 200;

/// A bounded, ordered record of displayed dialogue lines.
///
/// Records are keyed by the pipeline's recognition sequence so a translation
/// that finishes after the line left the overlay can still update the record.
#[derive(Debug)]
pub struct HistoryBuffer {
    capacity: usize,
    entries: VecDeque<(u64, HistoryEntry)>,
}

impl Default for HistoryBuffer {
    fn default() -> Self {
        Self::new(HISTORY_CAPACITY)
    }
}

impl HistoryBuffer {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: VecDeque::new(),
        }
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Records a line that entered the visible overlay history.
    ///
    /// Returns whether the buffer changed. The entry carries any translation
    /// that was already available while the line waited in the display queue.
    /// Repeating a display event for the same sequence replaces the record
    /// without changing its position.
    pub fn displayed(&mut self, seq: u64, entry: HistoryEntry) -> bool {
        if let Some((_, existing)) = self.entries.iter_mut().find(|(id, _)| *id == seq) {
            if *existing == entry {
                return false;
            }
            *existing = entry;
            return true;
        }
        self.entries.push_back((seq, entry));
        while self.entries.len() > self.capacity {
            self.entries.pop_front();
        }
        true
    }

    /// Applies a finished translation to a retained record.
    pub fn translated(&mut self, seq: u64, translation: impl Into<String>) -> bool {
        let Some((_, entry)) = self.entries.iter_mut().find(|(id, _)| *id == seq) else {
            return false;
        };
        let updated = HistoryEntry::ready(entry.source().to_owned(), translation);
        if *entry == updated {
            return false;
        }
        *entry = updated;
        true
    }

    /// Marks a retained record as failed.
    pub fn failed(&mut self, seq: u64) -> bool {
        let Some((_, entry)) = self.entries.iter_mut().find(|(id, _)| *id == seq) else {
            return false;
        };
        let updated = HistoryEntry::failed(entry.source().to_owned());
        if *entry == updated {
            return false;
        }
        *entry = updated;
        true
    }

    /// Returns the retained entry for a sequence, if it is still buffered.
    pub fn get(&self, seq: u64) -> Option<&HistoryEntry> {
        self.entries
            .iter()
            .find(|(id, _)| *id == seq)
            .map(|(_, entry)| entry)
    }

    /// Ordered snapshot, oldest record first.
    pub fn entries(&self) -> Vec<HistoryEntry> {
        self.entries
            .iter()
            .map(|(_, entry)| entry.clone())
            .collect()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capacity_evicts_the_oldest_record_first() {
        let mut history = HistoryBuffer::new(2);
        history.displayed(1, HistoryEntry::pending("one"));
        history.displayed(2, HistoryEntry::pending("two"));
        history.displayed(3, HistoryEntry::pending("three"));

        assert_eq!(history.len(), 2);
        assert_eq!(history.get(1), None);
        assert_eq!(history.entries()[0].source(), "two");
        assert_eq!(history.entries()[1].source(), "three");
    }

    #[test]
    fn a_display_event_can_carry_a_queued_translation() {
        let mut history = HistoryBuffer::default();
        history.displayed(7, HistoryEntry::ready("source", "перевод"));

        let entry = history.get(7).expect("record");
        assert_eq!(entry.source(), "source");
        assert_eq!(entry.translation(), Some("перевод"));
    }

    #[test]
    fn a_late_translation_updates_a_retained_record() {
        let mut history = HistoryBuffer::default();
        history.displayed(9, HistoryEntry::pending("source"));
        history.translated(9, "перевод");

        let entry = history.get(9).expect("record");
        assert_eq!(entry.translation(), Some("перевод"));
        assert!(!entry.is_failed());
    }

    #[test]
    fn a_failure_keeps_the_source_without_a_translation() {
        let mut history = HistoryBuffer::default();
        history.displayed(4, HistoryEntry::pending("source"));
        history.failed(4);

        let entry = history.get(4).expect("record");
        assert!(entry.is_failed());
        assert_eq!(entry.source(), "source");
        assert_eq!(entry.translation(), None);
    }

    #[test]
    fn updates_for_an_unknown_sequence_are_ignored() {
        let mut history = HistoryBuffer::default();
        history.displayed(1, HistoryEntry::pending("one"));
        history.translated(2, "late");
        history.failed(3);

        assert_eq!(history.len(), 1);
        assert_eq!(history.entries()[0].source(), "one");
    }

    #[test]
    fn repeating_a_display_event_replaces_the_record_in_place() {
        let mut history = HistoryBuffer::default();
        history.displayed(1, HistoryEntry::pending("first"));
        history.displayed(2, HistoryEntry::pending("second"));
        history.displayed(1, HistoryEntry::ready("first", "перевод"));

        let entries = history.entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].translation(), Some("перевод"));
    }

    #[test]
    fn clear_removes_every_record() {
        let mut history = HistoryBuffer::default();
        history.displayed(1, HistoryEntry::pending("one"));
        history.clear();

        assert!(history.is_empty());
        assert!(history.entries().is_empty());
    }
}
