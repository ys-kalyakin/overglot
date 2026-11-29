//! Pure text heuristics used by the pipeline state machine: growth and jitter
//! detection, duplicate collapse, truncation, and similarity helpers.

use overglot_core::{PanelEntry, PlaceholderMode};

use super::state::Line;

pub(super) fn line_visible_since(line: &Line) -> Option<u64> {
    match (line.visible_since_ms, line.ready_since_ms) {
        (Some(visible), Some(ready)) => Some(visible.max(ready)),
        (Some(visible), None) => Some(visible),
        (None, Some(ready)) => Some(ready),
        (None, None) => None,
    }
}

pub(super) fn is_growth(previous: &str, current: &str) -> bool {
    let previous_chars: Vec<char> = previous.chars().collect();
    let current_chars: Vec<char> = current.chars().collect();
    if current_chars.len() <= previous_chars.len() {
        return false;
    }
    if current.starts_with(previous) {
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
            (placeholder == PlaceholderMode::Source).then(|| collapse_whitespace(entry.text()))
        } else {
            Some(collapse_whitespace(entry.text()))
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

/// OCR often changes only the word spacing of the same subtitle, joining or
/// splitting words while keeping the same visible characters. Those variants
/// are one dialogue line, not a new occurrence.
pub(super) fn same_text_ignoring_whitespace(left: &str, right: &str) -> bool {
    left.chars()
        .filter(|character| !character.is_whitespace())
        .eq(right.chars().filter(|character| !character.is_whitespace()))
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
    collapse_whitespace(trimmed)
}

pub(super) fn is_truncation(previous: &str, current: &str) -> bool {
    let previous = collapse_whitespace(previous);
    let current = collapse_whitespace(current);
    !current.is_empty()
        && current.chars().count() < previous.chars().count()
        && previous.starts_with(&current)
}

fn collapse_whitespace(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub(super) fn is_jitter(previous: &str, current: &str, similarity: f32) -> bool {
    let previous_chars: Vec<char> = previous.chars().collect();
    let current_chars: Vec<char> = current.chars().collect();
    if current_chars.len() > previous_chars.len() {
        return false;
    }
    let max = previous_chars.len().max(current_chars.len());
    if max < 10 {
        return edit_distance(&previous_chars, &current_chars) <= 1;
    }
    text_similarity(previous, current) >= similarity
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
    fn whitespace_only_variants_share_one_line_identity() {
        assert!(same_text_ignoring_whitespace(
            "Collectsixhookers and take them tothepicketlineatPortland Docks.",
            "Collectsix hookers and take them to the picketlineatPortland Docks."
        ));
        assert!(same_text_ignoring_whitespace(
            "Collectsix hookers and take them to the picketlineatPortland Docks.",
            "Collect six hookers and take them to the picketline atPortland Docks."
        ));
        assert!(!same_text_ignoring_whitespace(
            "Collect six hookers.",
            "Collect seven hookers."
        ));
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
}
