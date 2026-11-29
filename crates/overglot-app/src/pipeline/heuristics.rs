//! Pure text heuristics used by the pipeline state machine: growth and jitter
//! detection, duplicate collapse, truncation, similarity, and custom filter
//! removal helpers.

use std::ops::Range;

use overglot_core::{PanelEntry, PlaceholderMode};
use regex::Regex;

use super::state::Line;

pub(super) fn line_visible_since(line: &Line) -> Option<u64> {
    match (line.visible_since_ms, line.ready_since_ms) {
        (Some(visible), Some(ready)) => Some(visible.max(ready)),
        (Some(visible), None) => Some(visible),
        (None, Some(ready)) => Some(ready),
        (None, None) => None,
    }
}

/// Collapses every run of whitespace, including physical line breaks, into one
/// space. Growth, jitter, and truncation compare this form; display and
/// translation keep the original newline-preserving source.
pub(super) fn flatten_source(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Identity form for re-reported OCR text: every whitespace character,
/// including line breaks, is removed so spacing variants compare equal.
pub(super) fn identity_key(text: &str) -> String {
    text.chars()
        .filter(|character| !character.is_whitespace())
        .collect()
}

pub(super) const FRAGMENT_MERGE_WINDOW_MS: u64 = 1500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum FragmentMerge {
    /// The incoming fragment completes the current block.
    Merged(String),
    /// The incoming fragment is already represented by the current source.
    Contained,
    /// The current line looks like it could receive a continuation, but the
    /// incoming text does not fit it.
    Unmatched,
    /// The lines do not look related.
    None,
}

/// Merges a recognition that is the missing physical line of the current
/// block. The rules are deliberately conservative: a suffix/prefix that is
/// already present is a duplicate, a longer text that ends with the current
/// source is the completed block, and a lowercase/dash/ellipsis continuation
/// is merged only when the sentence is still open.
pub(super) fn merge_fragment(current: &str, incoming: &str) -> FragmentMerge {
    let current_flat = flatten_source(current);
    let incoming_flat = flatten_source(incoming);
    if current_flat.is_empty() || incoming_flat.is_empty() {
        return FragmentMerge::None;
    }
    if current_flat == incoming_flat
        || current_flat.ends_with(&incoming_flat)
        || current_flat.starts_with(&incoming_flat)
    {
        return FragmentMerge::Contained;
    }
    if incoming_flat.starts_with(&current_flat) {
        // A normal growth candidate; the growth path owns this shape.
        return FragmentMerge::None;
    }
    if incoming_flat.ends_with(&current_flat) {
        // The later pass contains the earlier fragment as its suffix, so it is
        // the completed block.
        return FragmentMerge::Merged(incoming.trim().to_owned());
    }
    if allows_continuation(&current_flat) && starts_continuation(&incoming_flat) {
        return FragmentMerge::Merged(format!("{}\n{}", current.trim_end(), incoming.trim_start()));
    }
    if starts_lowercase(&current_flat) && allows_continuation(&incoming_flat) {
        return FragmentMerge::Merged(format!("{}\n{}", incoming.trim_end(), current.trim_start()));
    }
    if allows_continuation(&current_flat) || starts_lowercase(&current_flat) {
        FragmentMerge::Unmatched
    } else {
        FragmentMerge::None
    }
}

fn allows_continuation(text: &str) -> bool {
    let trimmed = text.trim_end_matches(['"', '\'', '»', '”', ')', ']', '}']);
    if trimmed.ends_with("...") || trimmed.ends_with('…') {
        return true;
    }
    !matches!(
        trimmed.chars().last(),
        Some('.' | '!' | '?' | '。' | '！' | '？')
    )
}

fn starts_lowercase(text: &str) -> bool {
    text.trim_start()
        .chars()
        .next()
        .is_some_and(char::is_lowercase)
}

fn starts_continuation(text: &str) -> bool {
    let trimmed = text.trim_start();
    trimmed
        .chars()
        .next()
        .is_some_and(|character| character.is_lowercase() || matches!(character, '-' | '—' | '…'))
        || trimmed.starts_with("...")
}

pub(super) fn is_growth(previous: &str, current: &str) -> bool {
    let previous = flatten_source(previous);
    let current = flatten_source(current);
    let previous_chars: Vec<char> = previous.chars().collect();
    let current_chars: Vec<char> = current.chars().collect();
    if current_chars.len() <= previous_chars.len() {
        return false;
    }
    if current.starts_with(&previous) {
        return true;
    }
    if previous_chars.len() < 3 {
        return false;
    }
    let common = previous_chars
        .iter()
        .zip(current_chars.iter())
        .take_while(|(left, right)| left == right)
        .count();
    // OCR noise may replace a character in the prefix of a growing line, so
    // half of the previous line is enough to recognize growth.
    common * 2 >= previous_chars.len()
}

pub(super) fn collapse_adjacent_duplicate_entries(
    entries: Vec<PanelEntry>,
    placeholder: PlaceholderMode,
) -> Vec<PanelEntry> {
    let mut kept = Vec::with_capacity(entries.len());
    let mut previous: Option<String> = None;
    for entry in entries.into_iter().rev() {
        let meaningful = if entry.is_placeholder() {
            (placeholder == PlaceholderMode::Source).then(|| rendered_text_key(entry.text()))
        } else {
            Some(rendered_text_key(entry.text()))
        };
        if let Some(text) = meaningful {
            if previous.as_deref() == Some(text.as_str()) {
                continue;
            }
            previous = Some(text);
        } else {
            previous = None;
        }
        kept.push(entry);
    }
    kept.reverse();
    kept
}

/// The alphanumeric core of a subtitle: punctuation, separators, and word
/// spacing are ignored, but case and digits stay significant.
pub(super) fn phrase_key(text: &str) -> String {
    text.chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

/// Returns the source to keep when OCR re-reports the same phrase, or `None`
/// for a different subtitle. Besides punctuation and whitespace variants, one
/// short uppercase affix such as `GIN` or `HUD` is tolerated at either end.
pub(super) fn phrase_identity(previous: &str, candidate: &str) -> Option<String> {
    let previous_key = phrase_key(previous);
    if previous_key.is_empty() {
        return None;
    }
    if phrase_key(candidate) == previous_key {
        return Some(candidate.to_owned());
    }

    if let Some(range) = first_alphanumeric_run(candidate) {
        let affix = &candidate[range.clone()];
        if is_short_uppercase_affix(affix) {
            let core = candidate[range.end..]
                .trim_start_matches(|character: char| !character.is_alphanumeric());
            if is_same_phrase_core(&previous_key, core) {
                return Some(core.to_owned());
            }
        }
    }

    if ends_sentence(previous) {
        if let Some(range) = last_alphanumeric_run(candidate) {
            let affix = &candidate[range.clone()];
            if is_short_uppercase_affix(affix) {
                let core = candidate[..range.start].trim_end_matches(char::is_whitespace);
                if is_same_phrase_core(&previous_key, core) {
                    return Some(core.to_owned());
                }
            }
        }
    }

    None
}

fn is_same_phrase_core(previous_key: &str, core: &str) -> bool {
    let core_key = phrase_key(core);
    core_key == previous_key && core_key.chars().count() >= 8
}

fn is_short_uppercase_affix(text: &str) -> bool {
    let mut len = 0;
    for character in text.chars() {
        if !character.is_uppercase() || character.is_numeric() {
            return false;
        }
        len += 1;
        if len > 4 {
            return false;
        }
    }
    len > 0
}

fn first_alphanumeric_run(text: &str) -> Option<Range<usize>> {
    let mut start = None;
    for (index, character) in text.char_indices() {
        if character.is_alphanumeric() {
            if start.is_none() {
                start = Some(index);
            }
        } else if let Some(start) = start {
            return Some(start..index);
        }
    }
    start.map(|start| start..text.len())
}

fn last_alphanumeric_run(text: &str) -> Option<Range<usize>> {
    let mut end = None;
    for (index, character) in text.char_indices().rev() {
        if character.is_alphanumeric() {
            if end.is_none() {
                end = Some(index + character.len_utf8());
            }
        } else if let Some(end) = end {
            return Some((index + character.len_utf8())..end);
        }
    }
    end.map(|end| 0..end)
}

/// The shortest echoed translation that is treated as stale context. Short
/// interjections can legitimately share a translation with another line.
const MIN_ECHO_CHARS: usize = 8;

/// Removes leading lines that the translation model echoed from the previous
/// dialogue context. While a stream is arriving, a partial line that is still
/// a prefix of a context line is held back until it diverges or completes.
///
/// A repeated translation is kept when the current source is similar to the
/// context source: two different but similar dialogue lines may legitimately
/// translate to the same text.
pub(super) fn strip_leading_context_echo(
    text: &str,
    source_text: &str,
    context: &[(String, String)],
    hold_prefix: bool,
) -> String {
    let mut echoes: Vec<(String, &str)> = Vec::new();
    for (source, translation) in context {
        for line in translation.lines() {
            let key = echo_key(line);
            if key.chars().count() >= MIN_ECHO_CHARS {
                echoes.push((key, source.as_str()));
            }
        }
    }
    if echoes.is_empty() {
        return text.trim().to_owned();
    }

    let mut lines: Vec<&str> = text.lines().collect();
    while let Some(first) = lines.first() {
        let key = echo_key(first);
        if key.is_empty() {
            break;
        }
        let matching_source = echoes
            .iter()
            .find(|(context, _)| *context == key)
            .map(|(_, source)| *source);
        if let Some(context_source) = matching_source {
            if text_similarity(source_text, context_source) >= 0.6 {
                break;
            }
            lines.remove(0);
            continue;
        }
        let is_prefix = echoes.iter().any(|(context, _)| context.starts_with(&key));
        if is_prefix && (hold_prefix || lines.len() == 1) {
            let related = echoes.iter().any(|(context, source)| {
                context.starts_with(&key) && text_similarity(source_text, source) >= 0.6
            });
            if !related {
                return String::new();
            }
        }
        break;
    }
    lines.join("\n").trim().to_owned()
}

fn echo_key(text: &str) -> String {
    let trimmed = text.trim().trim_matches(|character: char| {
        matches!(character, '"' | '\'' | '«' | '»' | '“' | '”' | '‘' | '’')
    });
    rendered_text_key(trimmed)
}

/// Removes the union of all custom filter matches from `text` and returns the
/// remaining text with normalized whitespace plus the number of removed
/// fragments. Every expression is matched against the original text, so the
/// order of the filter list does not matter. Empty matches are ignored.
pub(super) fn remove_custom_filter_matches(text: &str, filters: &[Regex]) -> (String, usize) {
    if filters.is_empty() {
        return (text.to_owned(), 0);
    }
    let mut ranges: Vec<Range<usize>> = Vec::new();
    for filter in filters {
        for matched in filter.find_iter(text) {
            if matched.start() == matched.end() {
                continue;
            }
            tracing::debug!(
                pattern = filter.as_str(),
                matched = matched.as_str(),
                "custom OCR filter removed a fragment"
            );
            ranges.push(matched.start()..matched.end());
        }
    }
    if ranges.is_empty() {
        return (text.to_owned(), 0);
    }
    ranges.sort_by_key(|range| (range.start, range.end));
    let mut merged: Vec<Range<usize>> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match merged.last_mut() {
            Some(last) if range.start <= last.end => last.end = last.end.max(range.end),
            _ => merged.push(range),
        }
    }
    let mut remaining = String::with_capacity(text.len());
    let mut cursor = 0;
    for range in &merged {
        remaining.push_str(&text[cursor..range.start]);
        cursor = range.end;
    }
    remaining.push_str(&text[cursor..]);
    let normalized = remaining
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .filter(|line| !line.is_empty())
        .collect::<Vec<_>>()
        .join("\n");
    (normalized, merged.len())
}

pub(super) fn is_truncation(previous: &str, current: &str) -> bool {
    let previous = flatten_source(previous);
    let current = flatten_source(current);
    !current.is_empty()
        && current.chars().count() < previous.chars().count()
        && previous.starts_with(&current)
}

/// Normalizes text the way the overlay renders it: every whitespace run,
/// including a physical line break, becomes one space. Word boundaries stay
/// distinct, unlike `identity_key`, which removes whitespace entirely.
pub(super) fn rendered_text_key(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Drops rendered physical lines whose whitespace-insensitive identity matches
/// the previous line or an adjacent duplicate inside the same text. The kept
/// lines preserve their original spacing and punctuation. Returns `None` when
/// no line remains.
pub(super) fn filter_rendered_lines(text: &str, previous: Option<&str>) -> Option<String> {
    let mut previous = previous.map(identity_key);
    let mut kept = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let key = identity_key(line);
        if previous.as_deref() == Some(key.as_str()) {
            continue;
        }
        kept.push(line);
        previous = Some(key);
    }
    (!kept.is_empty()).then(|| kept.join("\n"))
}

pub(super) fn is_jitter(previous: &str, current: &str, similarity: f32) -> bool {
    let previous = flatten_source(previous);
    let current = flatten_source(current);
    let previous_chars: Vec<char> = previous.chars().collect();
    let current_chars: Vec<char> = current.chars().collect();
    if current_chars.len() > previous_chars.len() {
        return false;
    }
    let max = previous_chars.len().max(current_chars.len());
    if max < 10 {
        return edit_distance(&previous_chars, &current_chars) <= 1;
    }
    text_similarity(&previous, &current) >= similarity
}

fn edit_distance(left: &[char], right: &[char]) -> usize {
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current = vec![0usize; right.len() + 1];
    for i in 1..=left.len() {
        current[0] = i;
        for j in 1..=right.len() {
            let cost = usize::from(left[i - 1] != right[j - 1]);
            current[j] = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    previous[right.len()]
}

pub(super) fn ends_sentence(text: &str) -> bool {
    let trimmed = text.trim_end_matches(['"', '\'', '」', '』', '）', ')', ']', '}']);
    matches!(
        trimmed.chars().last(),
        Some('。' | '！' | '？' | '!' | '?' | '…' | '.')
    )
}

pub(super) fn text_similarity(left: &str, right: &str) -> f32 {
    let left: Vec<char> = left.chars().collect();
    let right: Vec<char> = right.chars().collect();
    let max = left.len().max(right.len());
    if max == 0 {
        return 1.0;
    }
    let mut previous: Vec<usize> = (0..=right.len()).collect();
    let mut current = vec![0usize; right.len() + 1];
    for i in 1..=left.len() {
        current[0] = i;
        for j in 1..=right.len() {
            let cost = usize::from(left[i - 1] != right[j - 1]);
            current[j] = (previous[j] + 1)
                .min(current[j - 1] + 1)
                .min(previous[j - 1] + cost);
        }
        std::mem::swap(&mut previous, &mut current);
    }
    1.0 - previous[right.len()] as f32 / max as f32
}

/// Rejects OCR text that cannot be a subtitle: HUD counters, minimap labels
/// and license plates that enter the configured region between dialogue
/// lines. Translating such strings makes the model invent dialogue (and the
/// cached invention reappears every time the same plate is OCR'd again).
pub(super) fn looks_like_dialogue(text: &str) -> bool {
    let letters = text
        .chars()
        .filter(|character| character.is_alphabetic())
        .count();
    if letters == 0 {
        return false;
    }
    // Non-ASCII scripts (CJK, Cyrillic) do not use letter case the way the
    // HUD heuristics below assume, and short CJK subtitles have no spaces.
    let ascii_only = text
        .chars()
        .all(|character| character.is_ascii() || character.is_whitespace());
    if !ascii_only {
        return true;
    }
    let has_lowercase = text.chars().any(|character| character.is_ascii_lowercase());
    if has_lowercase {
        return true;
    }
    let has_whitespace = text.chars().any(char::is_whitespace);
    let has_digit = text.chars().any(|character| character.is_ascii_digit());
    let has_hud_separator = text
        .chars()
        .any(|character| !character.is_ascii_alphanumeric() && !character.is_whitespace());
    // All-caps strings without spaces are HUD labels or plates: LC5241,
    // S50007/805, S-M. Single letters (N, S, M) are minimap labels.
    if !has_whitespace && (has_digit || has_hud_separator || letters <= 2) {
        return false;
    }
    // A plate split by OCR whitespace ("LC 5241") still has too few letters.
    if has_digit && letters <= 4 {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_source_placeholders_collapse_to_the_newest() {
        let entries = vec![
            PanelEntry::pending("Одинаковая строка"),
            PanelEntry::pending("Одинаковая  строка"),
        ];
        let collapsed = collapse_adjacent_duplicate_entries(entries, PlaceholderMode::Source);
        assert_eq!(collapsed.len(), 1);
        assert_eq!(collapsed[0].text(), "Одинаковая  строка");
    }

    #[test]
    fn whitespace_only_variants_share_one_phrase_identity() {
        assert!(
            phrase_identity(
                "Collectsixhookers and take them tothepicketlineatPortland Docks.",
                "Collectsix hookers and take them to the picketlineatPortland Docks."
            )
            .is_some()
        );
        assert!(
            phrase_identity(
                "Collect six hookers and take them to the picketline atPortland Docks.",
                "Collectsix hookers and take them to the picketlineatPortland Docks."
            )
            .is_some()
        );
        assert!(
            phrase_identity(
                "Collectsix hookers and take them to the picketlineatPortland Docks.",
                "Collect six hookers and take them to the picketline atPortland Docks."
            )
            .is_some()
        );
        assert!(phrase_identity("Collect six hookers.", "Collect seven hookers.").is_none());
    }

    #[test]
    fn phrase_identity_ignores_punctuation() {
        assert_eq!(
            phrase_identity("It's not good Sal.", "It's not good Sal").as_deref(),
            Some("It's not good Sal")
        );
        assert_eq!(
            phrase_identity("Hahahahahaha!", "Hahahahahaha").as_deref(),
            Some("Hahahahahaha")
        );
    }

    #[test]
    fn phrase_identity_strips_a_short_uppercase_prefix() {
        assert_eq!(
            phrase_identity(
                "Eliminate more than 8 targets for a new highscore!",
                "GIN Eliminate more than 8 targets for a new highscore!"
            )
            .as_deref(),
            Some("Eliminate more than 8 targets for a new highscore!")
        );
        assert_eq!(
            phrase_identity(
                "Eliminate more than 8 targets for a new highscore!",
                "GIN: Eliminate more than 8 targets for a new highscore!"
            )
            .as_deref(),
            Some("Eliminate more than 8 targets for a new highscore!")
        );
    }

    #[test]
    fn phrase_identity_strips_a_short_uppercase_suffix() {
        assert_eq!(
            phrase_identity("Hahahahahaha!", "Hahahahahaha! HUD").as_deref(),
            Some("Hahahahahaha!")
        );
    }

    #[test]
    fn phrase_identity_keeps_digit_changes_apart() {
        assert!(phrase_identity("Only 10", "Only 9").is_none());
        assert!(phrase_identity("Eliminate 8 targets.", "GIN Eliminate 9 targets.").is_none());
    }

    #[test]
    fn phrase_identity_keeps_case_changes_apart() {
        assert!(phrase_identity("Hello there.", "HELLO THERE.").is_none());
    }

    #[test]
    fn phrase_identity_rejects_ineligible_affixes() {
        assert!(phrase_identity("Open the door.", "Gin Open the door.").is_none());
        assert!(phrase_identity("Open the door.", "LCG374 Open the door.").is_none());
        assert!(phrase_identity("Open the door.", "POLICE Open the door.").is_none());
        assert!(phrase_identity("Open the door.", "GIN HUD Open the door.").is_none());
    }

    #[test]
    fn phrase_identity_rejects_short_cores() {
        assert!(phrase_identity("Hi!", "GIN Hi!").is_none());
        assert!(phrase_identity("Thanks!", "GIN Thanks!").is_none());
    }

    #[test]
    fn phrase_identity_requires_sentence_punctuation_for_a_suffix() {
        assert!(phrase_identity("Open the door", "Open the door HUD").is_none());
        assert!(phrase_identity("Open the door!", "Open the door! HUD").is_some());
    }

    #[test]
    fn dots_placeholders_keep_their_reserved_rows() {
        let entries = vec![PanelEntry::pending("Первая"), PanelEntry::pending("Вторая")];
        let collapsed = collapse_adjacent_duplicate_entries(entries, PlaceholderMode::Dots);
        assert_eq!(collapsed.len(), 2);
    }

    #[test]
    fn non_placeholder_duplicates_collapse_regardless_of_placeholder_mode() {
        let entries = vec![
            PanelEntry::previous("Одинаково"),
            PanelEntry::current("Одинаково"),
        ];
        let collapsed = collapse_adjacent_duplicate_entries(entries, PlaceholderMode::Dots);
        assert_eq!(collapsed.len(), 1);
        assert_eq!(collapsed[0].kind(), overglot_core::PanelEntryKind::Current);
    }

    #[test]
    fn hud_and_license_plate_text_is_not_dialogue() {
        for text in [
            "LC5241",
            "LC0374",
            "S-M",
            "N",
            "S50007/805",
            "296-30",
            "01:03",
            "1234",
            "LC 5241",
        ] {
            assert!(!looks_like_dialogue(text), "{text} must be rejected");
        }
    }

    fn custom_filters(patterns: &[&str]) -> Vec<Regex> {
        patterns
            .iter()
            .map(|pattern| Regex::new(pattern).unwrap())
            .collect()
    }

    #[test]
    fn custom_filter_removes_a_plate_inside_dialogue() {
        let filters = custom_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let (text, removed) = remove_custom_filter_matches("GET IN THE CAR LC 5241", &filters);

        assert_eq!(text, "GET IN THE CAR");
        assert_eq!(removed, 1);
    }

    #[test]
    fn custom_filter_union_is_independent_of_pattern_order() {
        let left = custom_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b", r"\bHUD\b"]);
        let right = custom_filters(&[r"\bHUD\b", r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);

        let (left_text, left_removed) =
            remove_custom_filter_matches("GET IN THE CAR LC 5241 HUD", &left);
        let (right_text, right_removed) =
            remove_custom_filter_matches("GET IN THE CAR LC 5241 HUD", &right);

        assert_eq!(left_text, "GET IN THE CAR");
        assert_eq!(right_text, left_text);
        assert_eq!(left_removed, 2);
        assert_eq!(right_removed, left_removed);
    }

    #[test]
    fn custom_filter_without_matches_leaves_text_unchanged() {
        let filters = custom_filters(&[r"\bHUD\b"]);
        let (text, removed) = remove_custom_filter_matches("Ready?", &filters);

        assert_eq!(text, "Ready?");
        assert_eq!(removed, 0);
    }

    #[test]
    fn custom_filter_handles_japanese_text() {
        let filters = custom_filters(&[r"(?i)LC\s?\d{4}"]);
        let (text, removed) = remove_custom_filter_matches("こんにちはLC 5241元気ですか", &filters);

        assert_eq!(text, "こんにちは元気ですか");
        assert_eq!(removed, 1);
    }

    #[test]
    fn custom_filter_ignores_empty_matches() {
        let filters = custom_filters(&["^"]);
        let (text, removed) = remove_custom_filter_matches("Ready?", &filters);

        assert_eq!(text, "Ready?");
        assert_eq!(removed, 0);
    }

    #[test]
    fn flatten_source_collapses_physical_line_breaks() {
        assert_eq!(
            flatten_source("  First physical line\nSecond   physical line  "),
            "First physical line Second physical line"
        );
    }

    #[test]
    fn rendered_text_key_collapses_all_whitespace_runs() {
        assert_eq!(
            rendered_text_key("  First\t line\nSecond   physical line  "),
            "First line Second physical line"
        );
    }

    #[test]
    fn rendered_text_key_keeps_word_boundaries() {
        assert_ne!(rendered_text_key("a b"), rendered_text_key("ab"));
    }

    #[test]
    fn filter_rendered_lines_collapses_adjacent_duplicates() {
        assert_eq!(
            filter_rendered_lines("Одинаковая строка\nОдинаковая строка", None),
            Some("Одинаковая строка".to_owned())
        );
    }

    #[test]
    fn filter_rendered_lines_drops_the_previous_displayed_line() {
        assert_eq!(
            filter_rendered_lines("Одинаковая строка\nНовая строка", Some("Одинаковая строка")),
            Some("Новая строка".to_owned())
        );
        assert_eq!(
            filter_rendered_lines("Одинаковая строка", Some("Одинаковая строка")),
            None
        );
    }

    #[test]
    fn filter_rendered_lines_keeps_distinct_lines() {
        assert_eq!(
            filter_rendered_lines("Первая строка\nВторая строка", None),
            Some("Первая строка\nВторая строка".to_owned())
        );
    }

    #[test]
    fn filter_rendered_lines_ignores_whitespace_in_line_identity() {
        assert_eq!(
            filter_rendered_lines("- Нет, нет...", Some("-Нет, нет...")),
            None
        );
        assert_eq!(
            filter_rendered_lines("- Нет, нет...\n-Нет, нет...", None),
            Some("- Нет, нет...".to_owned())
        );
    }

    #[test]
    fn merge_fragment_appends_a_lowercase_continuation() {
        assert_eq!(
            merge_fragment(
                "So listen, this is important...",
                "you no dick bullying wife beating piece of Italian shit."
            ),
            FragmentMerge::Merged(
                "So listen, this is important...\nyou no dick bullying wife beating piece of Italian shit."
                    .to_owned()
            )
        );
    }

    #[test]
    fn merge_fragment_prepends_a_missing_top_line() {
        assert_eq!(
            merge_fragment(
                "you no dick bullying wife beating piece of Italian shit.",
                "So listen, this is important..."
            ),
            FragmentMerge::Merged(
                "So listen, this is important...\nyou no dick bullying wife beating piece of Italian shit."
                    .to_owned()
            )
        );
    }

    #[test]
    fn merge_fragment_keeps_independent_sentences_separate() {
        assert_eq!(
            merge_fragment("Hello there.", "What are you doing?"),
            FragmentMerge::None
        );
    }

    #[test]
    fn custom_filter_preserves_physical_line_breaks() {
        let filters = custom_filters(&[r"LC\s?\d{4}"]);
        let (text, removed) =
            remove_custom_filter_matches("First line LC 5241\nSecond line", &filters);
        assert_eq!(text, "First line\nSecond line");
        assert_eq!(removed, 1);
    }

    #[test]
    fn real_subtitles_are_dialogue() {
        for text in [
            "Ready?",
            "Ну, что, парень, ты готов к этой игре?",
            "Collect six hookers and take them to the picket line.",
            "GET OUT OF HERE!",
            "STOP",
            "FBI",
            "Agent 47 is here.",
            "彼はここにいる",
            "Я здесь.",
        ] {
            assert!(looks_like_dialogue(text), "{text} must be accepted");
        }
    }
}
