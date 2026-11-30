use std::collections::HashSet;

use overglot_core::{Language, OcrBlock, OcrError, OcrOutcome, PixelRect, SourceLanguage};
use unicode_normalization::UnicodeNormalization;

use crate::lexicon::{self, Verdict};

/// One recognized line with its confidence and top-left position.
#[derive(Clone, Debug, PartialEq)]
pub struct TextLine {
    pub text: String,
    pub confidence: f32,
    pub x: f64,
    pub y: f64,
    /// Detection-box width in image pixels. Zero when the box is unknown.
    pub width: f64,
    /// Detection-box height in image pixels. Zero when the box is unknown.
    pub height: f64,
}

impl TextLine {
    pub fn new(text: impl Into<String>, confidence: f32, x: f64, y: f64) -> Self {
        Self {
            text: text.into(),
            confidence,
            x,
            y,
            width: 0.0,
            height: 0.0,
        }
    }

    /// Attaches the detection-box size used for duplicate suppression.
    pub fn with_box(mut self, width: f64, height: f64) -> Self {
        self.width = width.max(0.0);
        self.height = height.max(0.0);
        self
    }

    fn area(&self) -> f64 {
        self.width * self.height
    }
}

/// Filtering and normalization settings from the `[ocr]` and `[general]`
/// configuration sections.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextOptions {
    pub confidence_threshold: f32,
    pub min_chars: usize,
    pub source_language: SourceLanguage,
}

impl Default for TextOptions {
    fn default() -> Self {
        Self {
            confidence_threshold: 0.5,
            min_chars: 2,
            source_language: SourceLanguage::Auto,
        }
    }
}

/// Filters lines, assembles them in reading order, normalizes width forms and
/// whitespace, and infers the language. Returns `NoText` when nothing usable
/// remains.
pub fn assemble(mut lines: Vec<TextLine>, options: &TextOptions) -> Result<OcrOutcome, OcrError> {
    lines.retain(|line| {
        let text = line.text.trim();
        !text.is_empty()
            && line.confidence.is_finite()
            && line.confidence >= options.confidence_threshold
            && text.chars().count() >= options.min_chars
    });
    if lines.is_empty() {
        return Ok(OcrOutcome::NoText);
    }

    let raw: String = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join("");
    let language = match options.source_language {
        SourceLanguage::Auto => infer_language(&raw),
        SourceLanguage::Ja => Language::Ja,
        SourceLanguage::En => Language::En,
    };
    lines.retain(|line| is_plausible_line(&line.text, language));
    if lines.is_empty() {
        return Ok(OcrOutcome::NoText);
    }

    lines = deduplicate_lines(lines);
    lines.sort_by(|a, b| {
        a.y.partial_cmp(&b.y)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then(a.x.partial_cmp(&b.x).unwrap_or(std::cmp::Ordering::Equal))
    });

    let confidence =
        lines.iter().map(|line| line.confidence as f64).sum::<f64>() / lines.len() as f64;
    let blocks = assemble_blocks(&lines, language);
    let text = assemble_physical_lines(lines, language);
    if text.is_empty() {
        return Ok(OcrOutcome::NoText);
    }
    // English blocks get a final lexical plausibility check on the whole
    // assembled subtitle; Japanese keeps the existing filters (design D2).
    let flattened = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if language == Language::En && lexicon::english_block_verdict(&flattened) == Verdict::Reject {
        return Ok(OcrOutcome::NoText);
    }
    OcrOutcome::from_text(text, confidence as f32, language)
        .map(|outcome| outcome.with_blocks(blocks))
}

/// Builds in-place blocks from retained detections. A physical line is split
/// into separate blocks when the horizontal gap between boxes is large enough
/// to be a different label rather than a fragment of one label.
fn assemble_blocks(lines: &[TextLine], language: Language) -> Vec<OcrBlock> {
    let inline_separator = if language == Language::Ja { "" } else { " " };
    let vertical_scale = vertical_group_scale(lines);
    let horizontal_gap = (vertical_scale * 1.25).clamp(8.0, 64.0);
    let mut rows: Vec<Vec<&TextLine>> = Vec::new();
    for line in lines {
        match rows.last_mut() {
            Some(row)
                if (line.y - row.first().map_or(line.y, |first| first.y)).abs()
                    <= vertical_scale =>
            {
                row.push(line);
            }
            _ => rows.push(vec![line]),
        }
    }

    let mut blocks = Vec::new();
    for row in rows {
        let mut cluster: Vec<&TextLine> = Vec::new();
        for line in row {
            let adjacent = cluster.last().is_none_or(|previous| {
                previous.width <= 0.0
                    || line.width <= 0.0
                    || line.x - (previous.x + previous.width) <= horizontal_gap
            });
            if !adjacent && !cluster.is_empty() {
                push_block(&cluster, inline_separator, &mut blocks);
                cluster.clear();
            }
            cluster.push(line);
        }
        if !cluster.is_empty() {
            push_block(&cluster, inline_separator, &mut blocks);
        }
    }
    blocks
}

fn push_block(lines: &[&TextLine], separator: &str, blocks: &mut Vec<OcrBlock>) {
    let joined = lines
        .iter()
        .map(|line| line.text.as_str())
        .collect::<Vec<_>>()
        .join(separator);
    let normalized: String = joined.nfkc().collect();
    let text = if separator.is_empty() {
        normalized
            .chars()
            .filter(|character| !character.is_whitespace())
            .collect::<String>()
    } else {
        normalized.split_whitespace().collect::<Vec<_>>().join(" ")
    };
    if text.is_empty() {
        return;
    }
    let left = lines
        .iter()
        .map(|line| line.x)
        .fold(f64::INFINITY, f64::min);
    let top = lines
        .iter()
        .map(|line| line.y)
        .fold(f64::INFINITY, f64::min);
    let right = lines
        .iter()
        .map(|line| line.x + line.width)
        .fold(f64::NEG_INFINITY, f64::max);
    let bottom = lines
        .iter()
        .map(|line| line.y + line.height)
        .fold(f64::NEG_INFINITY, f64::max);
    let width = (right - left).max(1.0).round() as u32;
    let height = (bottom - top).max(1.0).round() as u32;
    let Ok(rect) = PixelRect::new(
        left.max(0.0).round() as u32,
        top.max(0.0).round() as u32,
        width,
        height,
    ) else {
        return;
    };
    let confidence =
        lines.iter().map(|line| line.confidence as f64).sum::<f64>() / lines.len() as f64;
    if let Ok(block) = OcrBlock::new(text, confidence as f32, rect) {
        blocks.push(block);
    }
}

/// Joins boxes that share a physical text line with the language's inline
/// separator, then joins the physical lines with `\n`. Boxes are already in
/// reading order; the vertical scale comes from the detected box heights.
fn assemble_physical_lines(lines: Vec<TextLine>, language: Language) -> String {
    let inline_separator = if language == Language::Ja { "" } else { " " };
    let scale = vertical_group_scale(&lines);
    let mut groups: Vec<Vec<TextLine>> = Vec::new();
    for line in lines {
        match groups.last_mut() {
            Some(group)
                if (line.y - group.first().map_or(line.y, |first| first.y)).abs() <= scale =>
            {
                group.push(line);
            }
            _ => groups.push(vec![line]),
        }
    }

    groups
        .into_iter()
        .filter_map(|group| {
            let joined = group
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>()
                .join(inline_separator);
            let normalized: String = joined.nfkc().collect();
            let text = if language == Language::Ja {
                normalized
                    .chars()
                    .filter(|character| !character.is_whitespace())
                    .collect()
            } else {
                normalized.split_whitespace().collect::<Vec<_>>().join(" ")
            };
            (!text.is_empty()).then_some(text)
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Vertical distance that still counts as the same physical line. Real
/// detector boxes provide heights; synthetic tests and box-less callers use a
/// conservative default.
fn vertical_group_scale(lines: &[TextLine]) -> f64 {
    let mut heights: Vec<f64> = lines
        .iter()
        .map(|line| line.height)
        .filter(|height| *height > 0.0 && height.is_finite())
        .collect();
    if heights.is_empty() {
        return 20.0;
    }
    heights.sort_by(|left, right| left.partial_cmp(right).unwrap_or(std::cmp::Ordering::Equal));
    let median = heights[heights.len() / 2];
    (median * 0.6).clamp(8.0, 64.0)
}

/// Keeps one occurrence of each recognized line. Exact normalized duplicates
/// are always collapsed; near-duplicates are collapsed only when their boxes
/// overlap. The highest-confidence line wins.
fn deduplicate_lines(lines: Vec<TextLine>) -> Vec<TextLine> {
    let mut kept: Vec<TextLine> = Vec::with_capacity(lines.len());
    'candidate: for candidate in lines {
        let candidate_key = comparison_key(&candidate.text);
        for existing in &mut kept {
            let same_text = comparison_key(&existing.text) == candidate_key;
            let near_duplicate = overlap_ratio(existing, &candidate) >= 0.5
                && text_similarity(&existing.text, &candidate.text) >= 0.85;
            if same_text || near_duplicate {
                if higher_quality(&candidate, existing) {
                    *existing = candidate;
                }
                continue 'candidate;
            }
        }
        kept.push(candidate);
    }
    kept
}

fn comparison_key(text: &str) -> String {
    text.nfkc()
        .filter(|character| !character.is_whitespace())
        .collect()
}

fn higher_quality(candidate: &TextLine, existing: &TextLine) -> bool {
    candidate.confidence > existing.confidence
        || (candidate.confidence == existing.confidence && candidate.area() > existing.area())
}

fn overlap_ratio(left: &TextLine, right: &TextLine) -> f64 {
    if left.width <= 0.0 || left.height <= 0.0 || right.width <= 0.0 || right.height <= 0.0 {
        return 0.0;
    }
    let x1 = left.x.max(right.x);
    let y1 = left.y.max(right.y);
    let x2 = (left.x + left.width).min(right.x + right.width);
    let y2 = (left.y + left.height).min(right.y + right.height);
    if x2 <= x1 || y2 <= y1 {
        return 0.0;
    }
    let intersection = (x2 - x1) * (y2 - y1);
    let union = left.area() + right.area() - intersection;
    if union <= 0.0 {
        0.0
    } else {
        intersection / union
    }
}

fn text_similarity(left: &str, right: &str) -> f32 {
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

/// Rejects text that is not credible subtitle content. The check runs on the
/// NFKC-normalized line so full-width Latin and punctuation do not look like
/// unknown scripts.
fn is_plausible_line(text: &str, language: Language) -> bool {
    let trimmed = text.trim();
    if is_dialogue_pattern(trimmed) {
        return true;
    }
    let normalized: String = trimmed.nfkc().collect();
    let chars: Vec<char> = normalized
        .chars()
        .filter(|character| !character.is_whitespace())
        .collect();
    if chars.is_empty() {
        return false;
    }
    if chars.iter().any(|character| is_forbidden(*character)) {
        return false;
    }

    let allowed = chars
        .iter()
        .filter(|character| is_allowed_character(**character, language))
        .count();
    if allowed as f32 / (chars.len() as f32) < 0.7 {
        return false;
    }

    let semantic = chars
        .iter()
        .filter(|character| is_semantic(**character))
        .count();
    if semantic as f32 / (chars.len() as f32) < 0.5 {
        return false;
    }

    let longest_run = longest_run(&chars);
    if longest_run >= 5 && longest_run * 2 >= chars.len() {
        return false;
    }

    // A long English sentence naturally uses a small alphabet (roughly two
    // dozen distinct characters). Only reject sequences built from a tiny
    // set, which are genuinely degenerate rather than natural prose.
    let distinct: HashSet<char> = chars.iter().copied().collect();
    !(chars.len() >= 8 && distinct.len() <= 3 && distinct.len() * 3 < chars.len())
}

fn is_dialogue_pattern(text: &str) -> bool {
    matches!(
        text,
        "…" | "……"
            | "………"
            | "——"
            | "――"
            | "!?"
            | "?!"
            | "!!"
            | "??"
            | "…!"
            | "…?"
            | "……!"
            | "……?"
    )
}

fn is_forbidden(character: char) -> bool {
    character.is_control()
        || matches!(
            character,
            '\u{E000}'..='\u{F8FF}'
                | '\u{F0000}'..='\u{FFFFD}'
                | '\u{100000}'..='\u{10FFFD}'
                | '\u{FFFD}'
                | '\u{200B}'..='\u{200F}'
                | '\u{202A}'..='\u{202E}'
                | '\u{2060}'..='\u{206F}'
                | '\u{FEFF}'
        )
}

fn is_allowed_character(character: char, language: Language) -> bool {
    if is_semantic(character) {
        return match language {
            Language::Ja => is_latin(character) || character.is_numeric() || is_japanese(character),
            Language::En => is_latin(character) || character.is_numeric(),
        };
    }
    is_allowed_punctuation(character)
}

fn is_semantic(character: char) -> bool {
    character.is_alphanumeric() || is_japanese(character)
}

fn is_latin(character: char) -> bool {
    character.is_ascii_alphabetic()
        || ('\u{00C0}'..='\u{024F}').contains(&character)
        || ('\u{1E00}'..='\u{1EFF}').contains(&character)
}

fn is_japanese(character: char) -> bool {
    matches!(
        character,
        '\u{3040}'..='\u{30FF}' // hiragana, katakana, prolonged sound mark
            | '\u{3400}'..='\u{4DBF}' // CJK extension A
            | '\u{4E00}'..='\u{9FFF}' // CJK unified ideographs
            | '\u{F900}'..='\u{FAFF}' // CJK compatibility ideographs
            | '\u{3005}' // ideographic iteration mark
            | '\u{3006}' // ideographic closing mark
            | '\u{3007}' // ideographic number zero
    )
}

fn is_allowed_punctuation(character: char) -> bool {
    character.is_ascii_punctuation()
        || matches!(
            character,
            '、' | '。'
                | '，'
                | '．'
                | '・'
                | '：'
                | '；'
                | '！'
                | '？'
                | '「'
                | '」'
                | '『'
                | '』'
                | '（'
                | '）'
                | '【'
                | '】'
                | '〜'
                | '～'
                | '…'
                | '—'
                | '―'
                | '“'
                | '”'
                | '‘'
                | '’'
                | '《'
                | '》'
                | '〈'
                | '〉'
                | '〔'
                | '〕'
                | '［'
                | '］'
                | '｛'
                | '｝'
                | '♪'
                | '♡'
                | '♥'
        )
}

fn longest_run(chars: &[char]) -> usize {
    let mut longest = 0;
    let mut current = 0;
    let mut previous = None;
    for &character in chars {
        if Some(character) == previous {
            current += 1;
        } else {
            current = 1;
            previous = Some(character);
        }
        longest = longest.max(current);
    }
    longest
}

/// Script-based language inference. Kana or CJK ideographs imply Japanese;
/// otherwise English. Latin names inside Japanese text do not change this.
pub fn infer_language(text: &str) -> Language {
    let has_japanese = text.chars().any(|character| {
        matches!(character,
            '\u{3040}'..='\u{30FF}' // hiragana + katakana
            | '\u{3400}'..='\u{4DBF}' // CJK extension A
            | '\u{4E00}'..='\u{9FFF}' // CJK unified ideographs
            | '\u{F900}'..='\u{FAFF}' // CJK compatibility ideographs
        )
    });
    if has_japanese {
        Language::Ja
    } else {
        Language::En
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_english_dialogue_line_is_not_dropped_as_degenerate() {
        let text =
            "If I can't get that bitchof a union boss on my side, I can sure as shit get her";
        let outcome = assemble(
            vec![TextLine::new(text, 0.97, 81.0, 153.0).with_box(2107.0, 74.0)],
            &TextOptions {
                confidence_threshold: 0.5,
                min_chars: 3,
                source_language: SourceLanguage::En,
            },
        )
        .unwrap();
        assert_eq!(outcome.text(), Some(text));
    }

    #[test]
    fn two_line_subtitle_is_assembled_top_to_bottom() {
        let outcome = assemble(
            vec![
                TextLine::new("下の行です", 0.9, 100.0, 200.0),
                TextLine::new("上の行です", 0.9, 100.0, 100.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("上の行です\n下の行です"));
        assert_eq!(outcome.language(), Some(Language::Ja));
    }

    #[test]
    fn full_width_characters_are_normalized() {
        let outcome = assemble(
            vec![TextLine::new("ＡＢＣ１２３", 0.9, 10.0, 10.0)],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("ABC123"));
        assert_eq!(outcome.language(), Some(Language::En));
    }

    #[test]
    fn full_width_normalization_preserves_line_boundaries() {
        let outcome = assemble(
            vec![
                TextLine::new("ＡＢＣ１２３", 0.9, 10.0, 10.0).with_box(180.0, 30.0),
                TextLine::new("ＤＥＦ４５６", 0.9, 10.0, 50.0).with_box(180.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("ABC123\nDEF456"));
    }

    #[test]
    fn single_line_has_no_artificial_newline() {
        let outcome = assemble(
            vec![TextLine::new("Hello", 0.9, 10.0, 10.0)],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("Hello"));
    }

    #[test]
    fn low_confidence_and_short_fragments_are_dropped() {
        assert_eq!(
            assemble(
                vec![TextLine::new("noise", 0.2, 10.0, 10.0)],
                &TextOptions::default()
            )
            .unwrap(),
            OcrOutcome::NoText
        );
        assert_eq!(
            assemble(
                vec![TextLine::new("あ", 0.99, 10.0, 10.0)],
                &TextOptions::default()
            )
            .unwrap(),
            OcrOutcome::NoText
        );
        let outcome = assemble(
            vec![
                TextLine::new("noise", 0.2, 10.0, 10.0),
                TextLine::new("残すテキスト", 0.9, 10.0, 20.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("残すテキスト"));
    }

    #[test]
    fn mixed_scripts_stay_japanese_and_keep_latin_content() {
        let outcome = assemble(
            vec![
                TextLine::new("こんにちは", 0.9, 10.0, 10.0),
                TextLine::new("Joker", 0.9, 200.0, 10.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("こんにちはJoker"));
        assert_eq!(outcome.language(), Some(Language::Ja));
    }

    #[test]
    fn source_language_override_wins() {
        let outcome = assemble(
            vec![TextLine::new("Hello", 0.9, 10.0, 10.0)],
            &TextOptions {
                source_language: SourceLanguage::Ja,
                ..TextOptions::default()
            },
        )
        .unwrap();
        assert_eq!(outcome.language(), Some(Language::Ja));
        assert_eq!(outcome.text(), Some("Hello"));
    }

    #[test]
    fn confidence_is_the_mean_of_kept_lines() {
        let outcome = assemble(
            vec![
                TextLine::new("first", 0.6, 10.0, 10.0),
                TextLine::new("second", 0.9, 10.0, 20.0),
                TextLine::new("noise", 0.1, 10.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert!((outcome.confidence().unwrap() - 0.75).abs() < 1e-6);
    }

    #[test]
    fn english_physical_lines_are_joined_with_a_newline() {
        let outcome = assemble(
            vec![
                TextLine::new("Yongen-Jaya", 0.9, 10.0, 10.0).with_box(180.0, 30.0),
                TextLine::new("Backstreets", 0.9, 10.0, 50.0).with_box(180.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("Yongen-Jaya\nBackstreets"));
    }

    #[test]
    fn boxes_on_the_same_physical_line_share_one_output_line() {
        let outcome = assemble(
            vec![
                TextLine::new("Yongen-Jaya", 0.9, 10.0, 10.0).with_box(180.0, 30.0),
                TextLine::new("Backstreets", 0.9, 200.0, 12.0).with_box(180.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("Yongen-Jaya Backstreets"));
    }

    #[test]
    fn box_geometry_survives_the_builder() {
        let line = TextLine::new("text", 0.9, 10.0, 20.0).with_box(100.0, 30.0);
        assert_eq!(line.x, 10.0);
        assert_eq!(line.y, 20.0);
        assert_eq!(line.width, 100.0);
        assert_eq!(line.height, 30.0);
    }

    #[test]
    fn duplicate_detection_boxes_are_collapsed() {
        let outcome = assemble(
            vec![
                TextLine::new("同じ台詞です", 0.80, 10.0, 20.0).with_box(200.0, 40.0),
                TextLine::new("同じ台詞です", 0.95, 12.0, 21.0).with_box(200.0, 40.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("同じ台詞です"));
        assert!((outcome.confidence().unwrap() - 0.95).abs() < 1e-6);
    }

    #[test]
    fn identical_physical_lines_collapse_before_line_join() {
        let outcome = assemble(
            vec![
                TextLine::new("Same line", 0.9, 10.0, 10.0).with_box(180.0, 30.0),
                TextLine::new("Same line", 0.95, 10.0, 50.0).with_box(180.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("Same line"));
    }

    #[test]
    fn disjoint_identical_text_is_collapsed() {
        let outcome = assemble(
            vec![
                TextLine::new("同じ台詞です", 0.80, 10.0, 20.0).with_box(100.0, 30.0),
                TextLine::new("同じ台詞です", 0.90, 500.0, 20.0).with_box(100.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("同じ台詞です"));
        assert!((outcome.confidence().unwrap() - 0.90).abs() < 1e-6);
    }

    #[test]
    fn overlapping_near_duplicates_keep_the_higher_confidence_line() {
        let outcome = assemble(
            vec![
                TextLine::new("こんにちは世界です", 0.75, 10.0, 10.0).with_box(200.0, 40.0),
                TextLine::new("こんにちは世界でず", 0.95, 12.0, 11.0).with_box(200.0, 40.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("こんにちは世界でず"));
        assert!((outcome.confidence().unwrap() - 0.95).abs() < 1e-6);
    }

    #[test]
    fn overlapping_different_text_is_not_merged() {
        let outcome = assemble(
            vec![
                TextLine::new("こんにちは", 0.9, 10.0, 10.0).with_box(200.0, 40.0),
                TextLine::new("さようなら", 0.9, 12.0, 11.0).with_box(200.0, 40.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("こんにちはさようなら"));
    }

    #[test]
    fn control_private_use_and_replacement_characters_are_rejected() {
        for text in ["\u{0001}abc", "abc\u{E000}", "abc\u{FFFD}"] {
            assert_eq!(
                assemble(
                    vec![TextLine::new(text, 0.9, 10.0, 10.0)],
                    &TextOptions::default()
                )
                .unwrap(),
                OcrOutcome::NoText,
                "{text:?}"
            );
        }
    }

    #[test]
    fn symbol_garbage_is_rejected() {
        assert_eq!(
            assemble(
                vec![TextLine::new("◆◇■□▲△", 0.9, 10.0, 10.0)],
                &TextOptions::default()
            )
            .unwrap(),
            OcrOutcome::NoText
        );
    }

    #[test]
    fn degenerate_repetition_is_rejected() {
        for text in ["ああああああ", "kkkkkk", "ababababab", "abcabcabcabc"] {
            assert_eq!(
                assemble(
                    vec![TextLine::new(text, 0.9, 10.0, 10.0)],
                    &TextOptions::default()
                )
                .unwrap(),
                OcrOutcome::NoText,
                "{text:?}"
            );
        }
    }

    #[test]
    fn valid_short_interjections_are_preserved() {
        for text in ["はい", "No"] {
            assert_eq!(
                assemble(
                    vec![TextLine::new(text, 0.9, 10.0, 10.0)],
                    &TextOptions::default()
                )
                .unwrap()
                .text(),
                Some(text)
            );
        }
    }

    #[test]
    fn dialogue_punctuation_patterns_are_preserved() {
        for (text, normalized) in [("……", "......"), ("——", "——"), ("!?", "!?")] {
            assert_eq!(
                assemble(
                    vec![TextLine::new(text, 0.9, 10.0, 10.0)],
                    &TextOptions::default()
                )
                .unwrap()
                .text(),
                Some(normalized),
                "{text:?}"
            );
        }
    }

    #[test]
    fn wrong_script_is_rejected() {
        assert_eq!(
            assemble(
                vec![TextLine::new("Привет мир", 0.9, 10.0, 10.0)],
                &TextOptions {
                    source_language: SourceLanguage::Ja,
                    ..TextOptions::default()
                }
            )
            .unwrap(),
            OcrOutcome::NoText
        );
        assert_eq!(
            assemble(
                vec![TextLine::new("こんにちは世界", 0.9, 10.0, 10.0)],
                &TextOptions {
                    source_language: SourceLanguage::En,
                    ..TextOptions::default()
                }
            )
            .unwrap(),
            OcrOutcome::NoText
        );
    }

    #[test]
    fn valid_text_survives_next_to_noise() {
        let outcome = assemble(
            vec![
                TextLine::new("◆◇■□", 0.9, 10.0, 10.0),
                TextLine::new("残すテキスト", 0.9, 10.0, 20.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("残すテキスト"));
    }

    #[test]
    fn short_laughter_is_not_degenerate() {
        assert_eq!(
            assemble(
                vec![TextLine::new("ははは", 0.9, 10.0, 10.0)],
                &TextOptions::default()
            )
            .unwrap()
            .text(),
            Some("ははは")
        );
    }

    #[test]
    fn configured_confidence_and_min_chars_still_filter() {
        let options = TextOptions {
            confidence_threshold: 0.9,
            min_chars: 5,
            ..TextOptions::default()
        };
        assert_eq!(
            assemble(
                vec![TextLine::new("こんにちは世界", 0.8, 10.0, 10.0)],
                &options
            )
            .unwrap(),
            OcrOutcome::NoText
        );
        assert_eq!(
            assemble(vec![TextLine::new("はい", 0.99, 10.0, 10.0)], &options).unwrap(),
            OcrOutcome::NoText
        );
        assert_eq!(
            assemble(
                vec![TextLine::new("こんにちは", 0.95, 10.0, 10.0)],
                &options
            )
            .unwrap()
            .text(),
            Some("こんにちは")
        );
    }

    /// Skips English lexical scenario tests when the dictionary was not
    /// fetched before building; CI and prepared checkouts always install it.
    fn require_lexicon() -> bool {
        if lexicon::lexicon_available() {
            return true;
        }
        eprintln!("skipping: lexicon not installed; run scripts/fetch-lexicon.sh");
        false
    }

    #[test]
    fn observed_garbage_blocks_produce_no_text() {
        if !require_lexicon() {
            return;
        }
        for text in [
            "IFONFSFNTINFI",
            "AMRUL ANCE",
            "AMRIIIANCE",
            "LC9028 IFONFSFNTINFI",
            "LCOOG TAYI",
        ] {
            assert_eq!(
                assemble(
                    vec![TextLine::new(text, 0.9, 10.0, 10.0)],
                    &TextOptions::default()
                )
                .unwrap(),
                OcrOutcome::NoText,
                "expected rejection of {text:?}"
            );
        }
    }

    #[test]
    fn valid_dialogue_survives_the_lexical_check() {
        if !require_lexicon() {
            return;
        }
        for text in ["Take out the Sindacco saboteurs!", "Watchyourself!"] {
            let outcome = assemble(
                vec![TextLine::new(text, 0.9, 10.0, 10.0)],
                &TextOptions::default(),
            )
            .unwrap();
            assert_eq!(
                outcome.text(),
                Some(text),
                "expected preservation of {text:?}"
            );
        }
    }

    #[test]
    fn two_line_subtitle_with_single_uncommon_word_is_kept() {
        if !require_lexicon() {
            return;
        }
        let outcome = assemble(
            vec![
                TextLine::new("Grab the reinforcements", 0.9, 10.0, 10.0).with_box(240.0, 30.0),
                TextLine::new("saboteurs!", 0.9, 10.0, 50.0).with_box(120.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.text(), Some("Grab the reinforcements\nsaboteurs!"));
    }

    #[test]
    fn short_numbers_and_interjections_are_kept() {
        for text in ["42", "No!", "Hm... ok"] {
            assert_eq!(
                assemble(
                    vec![TextLine::new(text, 0.9, 10.0, 10.0)],
                    &TextOptions::default()
                )
                .unwrap()
                .text(),
                Some(text),
                "expected preservation of {text:?}"
            );
        }
    }

    #[test]
    fn japanese_blocks_bypass_the_lexical_check() {
        // Pure Japanese.
        let outcome = assemble(
            vec![TextLine::new("サボターたちを倒せ", 0.9, 10.0, 10.0)],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.language(), Some(Language::Ja));
        assert_eq!(outcome.text(), Some("サボターたちを倒せ"));
        // Mixed Japanese with a garbage-shaped Latin run still bypasses the
        // English verdict because the block infers as Japanese.
        let outcome = assemble(
            vec![TextLine::new("IFONFSFNTINFIって何", 0.9, 10.0, 10.0)],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.language(), Some(Language::Ja));
        assert!(outcome.text().is_some());
    }

    #[test]
    fn separate_labels_on_one_row_stay_separate_blocks() {
        let outcome = assemble(
            vec![
                TextLine::new("名前", 0.9, 10.0, 10.0).with_box(80.0, 30.0),
                TextLine::new("レベル", 0.9, 250.0, 10.0).with_box(80.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        let blocks = outcome.blocks().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text(), "名前");
        assert_eq!(blocks[1].text(), "レベル");
        assert_eq!(blocks[0].rect(), PixelRect::new(10, 10, 80, 30).unwrap());
        assert_eq!(blocks[1].rect(), PixelRect::new(250, 10, 80, 30).unwrap());
    }

    #[test]
    fn adjacent_fragments_merge_into_one_block() {
        let outcome = assemble(
            vec![
                TextLine::new("Hello", 0.9, 10.0, 10.0).with_box(80.0, 30.0),
                TextLine::new("world", 0.9, 95.0, 10.0).with_box(80.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        let blocks = outcome.blocks().unwrap();
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].text(), "Hello world");
        assert_eq!(blocks[0].rect(), PixelRect::new(10, 10, 165, 30).unwrap());
    }

    #[test]
    fn blocks_are_exposed_in_reading_order_with_frame_coordinates() {
        let outcome = assemble(
            vec![
                TextLine::new("下下", 0.9, 10.0, 60.0).with_box(80.0, 30.0),
                TextLine::new("上上", 0.9, 30.0, 10.0).with_box(80.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        let blocks = outcome.blocks().unwrap();
        assert_eq!(blocks.len(), 2);
        assert_eq!(blocks[0].text(), "上上");
        assert_eq!(blocks[0].rect(), PixelRect::new(30, 10, 80, 30).unwrap());
        assert_eq!(blocks[1].text(), "下下");
        assert_eq!(blocks[1].rect(), PixelRect::new(10, 60, 80, 30).unwrap());
    }

    #[test]
    fn rejected_detections_have_no_block() {
        let outcome = assemble(
            vec![
                TextLine::new("残すテキスト", 0.9, 10.0, 10.0).with_box(100.0, 30.0),
                TextLine::new("noise", 0.2, 200.0, 10.0).with_box(100.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.blocks().unwrap().len(), 1);
        assert_eq!(outcome.blocks().unwrap()[0].text(), "残すテキスト");
    }

    #[test]
    fn two_line_subtitle_exposes_two_blocks() {
        let outcome = assemble(
            vec![
                TextLine::new("Yongen-Jaya", 0.9, 10.0, 10.0).with_box(180.0, 30.0),
                TextLine::new("Backstreets", 0.9, 10.0, 50.0).with_box(180.0, 30.0),
            ],
            &TextOptions::default(),
        )
        .unwrap();
        assert_eq!(outcome.blocks().unwrap().len(), 2);
        assert_eq!(outcome.blocks().unwrap()[0].text(), "Yongen-Jaya");
        assert_eq!(outcome.blocks().unwrap()[1].text(), "Backstreets");
    }
}
