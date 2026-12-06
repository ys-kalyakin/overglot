use std::collections::{HashMap, VecDeque};

use overglot_core::{
    AdvanceMode, ContextLine, EngineKind, Frame, FrameError, HistoryEntry, InPlaceBlock,
    InPlaceContent, InPlaceGrouping, Language, OcrBlock, OcrError, OcrOutcome, OverlayMode,
    PanelContent, PanelEntry, PixelRect, PlaceholderMode, Region, Stage, StatusEvent,
    TranslationContext, TranslationError, TranslationRequest, TranslationStyle,
};
use overglot_ocr::engine::enhance_contrast;
use overglot_translation::cache::{CacheKey, TranslationCache, cache_key, plain_cache_key};
use overglot_translation::hygiene::{decode_html_entities, visible_partial_translation};
use overglot_translation::prompt::PromptBuilder;
use regex::Regex;

use crate::pipeline::gate::FrameGate;
use crate::pipeline::idle::{FrameDecision, IdleController, IdleParams};
use crate::translation_service::EngineFailure;

use super::heuristics::{
    FRAGMENT_MERGE_WINDOW_MS, FragmentMerge, ends_sentence, filter_rendered_lines, identity_key,
    is_growth, is_in_place_variant, is_jitter, is_truncation, line_visible_since,
    looks_like_dialogue, merge_fragment, phrase_identity, remove_custom_filter_matches,
    strip_leading_context_echo,
};

/// Identifies one translation request: the session epoch plus the line's
/// recognition sequence and revision.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TranslationTag {
    pub generation: u64,
    pub seq: u64,
    pub revision: u64,
}

/// OCR regularly drops a label for one or two frames while the game keeps
/// drawing it. Hiding immediately makes the in-place cards blink.
const IN_PLACE_HIDE_GRACE_MS: u64 = 500;
/// A translation that never reports back must not hold a slot forever.
const TRANSLATION_WATCHDOG_MS: u64 = 6_000;

/// Padding around changed rows in the adaptive OCR region.
const OCR_ROI_PADDING_PX: u32 = 24;
/// Short crops grow to this height so ascenders and descenders survive.
const OCR_ROI_MIN_HEIGHT_PX: u32 = 48;
/// Above this share of the frame height the full frame is scanned instead.
const OCR_ROI_MAX_FRACTION: f32 = 0.60;
/// A cropped pass repeats on the full frame when a block touches an edge.
const OCR_CROP_EDGE_MARGIN_PX: u32 = 2;
/// While dialogue is active, force a full-frame pass at this interval.
const OCR_FULL_SCAN_INTERVAL_MS: u64 = 1_000;

/// The previous phrase slides into its history slot over this fixed time.
const IN_PLACE_TRANSITION_MS: u64 = 240;

/// Request a frame while the previous phrase slides, so the move stays smooth.
const IN_PLACE_ANIMATION_MS: u64 = 20;

/// One entry of the fallback chain as the pipeline sees it: the engine kind
/// plus the cache-key components for that engine's settings identity.
#[derive(Clone, Debug, PartialEq)]
pub struct EngineSlot {
    pub kind: EngineKind,
    /// The engine identity string (D4). Empty for bergamot, whose identity is
    /// built per line from the installed package.
    pub identity: String,
    /// The model component of the cache key; empty for plain-text engines.
    pub model: String,
}

/// How the chain served one line: which engine answered, how many fallbacks
/// were attempted, and why the earlier engines failed.
#[derive(Clone, Debug, Default)]
pub struct EngineOutcome {
    pub engine: Option<EngineKind>,
    pub fallbacks: u32,
    pub failures: Vec<EngineFailure>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PipelineConfig {
    pub overlay_mode: OverlayMode,
    pub in_place_grouping: InPlaceGrouping,
    pub settle_ms: u64,
    pub growth_settle_ms: u64,
    pub similarity: f32,
    pub linger_ms: u64,
    pub previous_alpha: f32,
    pub min_text_chars: usize,
    /// Grayscale contrast normalization before OCR detection for this profile.
    pub ocr_enhance_contrast: bool,
    /// Regular expressions whose matching fragments are removed from
    /// recognized text before line creation and translation.
    pub filter_patterns: Vec<String>,
    pub context_lines: usize,
    pub min_context_chars: usize,
    pub target_language: String,
    pub game_notes: String,
    pub translation_style: TranslationStyle,
    /// The ordered fallback chain. The first slot is the primary engine.
    pub engines: Vec<EngineSlot>,
    /// The package ids the catalog requires per pair (`ja-ru`), in
    /// translation order, used to build the bergamot cache identity per line.
    pub bergamot_packages: Vec<(String, Vec<String>)>,
    pub advance_mode: AdvanceMode,
    pub min_visible_ms: u64,
    pub max_pending_lines: usize,
    pub history_slots: u32,
    pub slot_lines: u32,
    pub placeholder: PlaceholderMode,
    pub max_in_flight: usize,
    pub idle: IdleParams,
}

impl Default for PipelineConfig {
    fn default() -> Self {
        Self {
            overlay_mode: OverlayMode::Panel,
            in_place_grouping: InPlaceGrouping::Background,
            settle_ms: 500,
            growth_settle_ms: 1000,
            similarity: 0.85,
            linger_ms: 2500,
            previous_alpha: 0.5,
            min_text_chars: 15,
            ocr_enhance_contrast: false,
            filter_patterns: Vec::new(),
            context_lines: 3,
            min_context_chars: 20,
            target_language: "ru".to_owned(),
            game_notes: String::new(),
            translation_style: TranslationStyle::Neutral,
            engines: vec![EngineSlot {
                kind: EngineKind::OpenAi,
                identity: "deepseek".to_owned(),
                model: "deepseek-flash".to_owned(),
            }],
            bergamot_packages: Vec::new(),
            advance_mode: AdvanceMode::Auto,
            min_visible_ms: 1000,
            max_pending_lines: 12,
            history_slots: 2,
            slot_lines: 2,
            placeholder: PlaceholderMode::Source,
            max_in_flight: 3,
            idle: IdleParams::default(),
        }
    }
}

fn rects_overlap(a: PixelRect, b: PixelRect) -> bool {
    a.x() < b.right() && b.x() < a.right() && a.y() < b.bottom() && b.y() < a.bottom()
}

fn union_rect(a: PixelRect, b: PixelRect) -> PixelRect {
    let x = a.x().min(b.x());
    let y = a.y().min(b.y());
    PixelRect::new(
        x,
        y,
        a.right().max(b.right()) - x,
        a.bottom().max(b.bottom()) - y,
    )
    .expect("union of two valid rectangles is valid")
}

/// The horizontal band that holds the last recognized subtitle blocks, plus
/// one line height of margin. A short region or missing blocks compare the
/// whole region instead.
fn focus_band_from_blocks(blocks: &[OcrBlock], frame_height: u32) -> Option<(u32, u32)> {
    let mut top = u32::MAX;
    let mut bottom = 0;
    let mut line_height = 0;
    for block in blocks {
        let rect = block.rect();
        top = top.min(rect.y());
        bottom = bottom.max(rect.bottom());
        line_height = line_height.max(rect.height());
    }
    if top == u32::MAX || frame_height == 0 {
        return None;
    }
    let line_height = line_height.max(1);
    if frame_height <= line_height.saturating_mul(4) {
        return None;
    }
    let margin = line_height.max(24);
    let top = top.saturating_sub(margin);
    let bottom = bottom.saturating_add(margin).min(frame_height);
    (bottom > top).then_some((top, bottom))
}

/// Builds the vertical OCR region from the last recognized band and the rows
/// that changed, padded and expanded to a usable height. `None` means the
/// full frame is the safer input.
fn ocr_roi(
    frame: &Frame,
    focus_band: Option<(u32, u32)>,
    changed_rows: &[(u32, u32)],
) -> Option<PixelRect> {
    if focus_band.is_none() && changed_rows.is_empty() {
        return None;
    }
    let height = frame.height();
    let mut top = u32::MAX;
    let mut bottom = 0;
    let mut include = |start: u32, end: u32| {
        top = top.min(start.min(height));
        bottom = bottom.max(end.min(height));
    };
    if let Some((band_top, band_bottom)) = focus_band {
        include(band_top, band_bottom);
    }
    for &(start, end) in changed_rows {
        include(
            start.saturating_sub(OCR_ROI_PADDING_PX),
            end.saturating_add(OCR_ROI_PADDING_PX),
        );
    }
    if top == u32::MAX || bottom <= top {
        return None;
    }
    if bottom - top < OCR_ROI_MIN_HEIGHT_PX {
        let missing = OCR_ROI_MIN_HEIGHT_PX - (bottom - top);
        top = top.saturating_sub(missing / 2);
        bottom = bottom.saturating_add(missing - missing / 2).min(height);
        // A region clamped at one edge grows back through the other.
        let missing = OCR_ROI_MIN_HEIGHT_PX.saturating_sub(bottom - top);
        if top == 0 {
            bottom = bottom.saturating_add(missing).min(height);
        } else {
            top = top.saturating_sub(missing);
        }
    }
    if (bottom - top) as f32 > height as f32 * OCR_ROI_MAX_FRACTION {
        return None;
    }
    PixelRect::new(0, top, frame.width(), bottom - top).ok()
}

/// Copies the selected rows into a frame with the same identity. The OCR
/// region is always full width, so only vertical offsets are relevant.
fn crop_frame(frame: &Frame, roi: PixelRect) -> Result<Frame, FrameError> {
    let row_bytes = frame.width() as usize * 4;
    let start = (roi.y() as usize).saturating_mul(row_bytes);
    let end = start
        .saturating_add((roi.height() as usize).saturating_mul(row_bytes))
        .min(frame.rgba().len());
    let rgba = frame.rgba().get(start..end).unwrap_or_default();
    Frame::new(
        frame.generation(),
        frame.seq(),
        frame.width(),
        roi.height(),
        rgba.to_vec(),
    )
}

/// Translates crop-local block rectangles back to captured-frame coordinates.
fn offset_ocr_outcome(outcome: OcrOutcome, roi: PixelRect) -> OcrOutcome {
    match outcome {
        OcrOutcome::Text {
            text,
            confidence,
            language,
            blocks,
        } => OcrOutcome::Text {
            text,
            confidence,
            language,
            blocks: blocks
                .into_iter()
                .filter_map(|block| {
                    let rect = block.rect();
                    let rect = PixelRect::new(
                        rect.x().saturating_add(roi.x()),
                        rect.y().saturating_add(roi.y()),
                        rect.width(),
                        rect.height(),
                    )
                    .ok()?;
                    OcrBlock::new(block.text(), block.confidence(), rect).ok()
                })
                .collect(),
        },
        OcrOutcome::NoText => OcrOutcome::NoText,
    }
}

/// A block this close to the crop edge may have been clipped by the crop.
fn touches_crop_edge(rect: PixelRect, roi: PixelRect) -> bool {
    rect.y() <= OCR_CROP_EDGE_MARGIN_PX
        || rect.bottom().saturating_add(OCR_CROP_EDGE_MARGIN_PX) >= roi.height()
}

fn in_place_texts_match(a: &InPlaceContent, b: &InPlaceContent) -> bool {
    a.blocks().len() == b.blocks().len()
        && a.blocks()
            .iter()
            .zip(b.blocks())
            .all(|(a, b)| a.text() == b.text())
}

/// A menu is a grid of short labels, not a sentence split across two lines.
/// Requiring two rows, at least four short blocks, and two labels sharing a row
/// keeps ordinary dialogue and one-per-row choice lists on the in-place path.
fn is_menu_grid(blocks: &[OcrBlock]) -> bool {
    if blocks.len() < 4 {
        return false;
    }
    if !blocks.iter().all(|block| {
        let chars = identity_key(block.text()).chars().count();
        (1..=24).contains(&chars)
    }) {
        return false;
    }
    let mut sorted: Vec<&OcrBlock> = blocks.iter().collect();
    sorted.sort_by_key(|block| (block.rect().center_y(), block.rect().x()));
    let mut rows: Vec<(u32, u32, usize)> = Vec::new();
    for block in sorted {
        let center = block.rect().center_y();
        let height = block.rect().height().max(1);
        if let Some((row_center, row_height, count)) = rows.last_mut()
            && center.abs_diff(*row_center) <= (*row_height).max(height) / 2
        {
            *row_height = (*row_height).max(height);
            *count += 1;
            continue;
        }
        rows.push((center, height, 1));
    }
    rows.len() >= 2 && rows.iter().any(|(_, _, count)| *count >= 2)
}

fn menu_rows(items: &[InPlaceState]) -> Vec<Vec<&InPlaceState>> {
    let mut sorted: Vec<&InPlaceState> = items.iter().collect();
    sorted.sort_by_key(|item| (item.rect.center_y(), item.rect.x()));
    let mut rows: Vec<(u32, u32, Vec<&InPlaceState>)> = Vec::new();
    for item in sorted {
        let center = item.rect.center_y();
        let height = item.rect.height().max(1);
        if let Some((row_center, row_height, row)) = rows.last_mut()
            && center.abs_diff(*row_center) <= (*row_height).max(height) / 2
        {
            *row_height = (*row_height).max(height);
            row.push(item);
            continue;
        }
        rows.push((center, height, vec![item]));
    }
    rows.into_iter().map(|(_, _, row)| row).collect()
}

/// Two physically separate OCR lines of one subtitle are closer than menu
/// rows. Treat a small vertical gap with horizontal overlap as one block: it
/// must be translated once, otherwise the two passes produce near-duplicates
/// that cannot be matched reliably after translation. Background grouping
/// additionally requires the gap to look like the plate behind both lines.
/// Leading controller-button and menu glyphs that OCR often reads as text.
const UI_GLYPHS: &[char] = &[
    '×', '✕', '✖', '✗', '□', '☐', '☑', '△', '▲', '▽', '▼', '○', '●', '◯', '▪', '▫', '·', '•', '▶',
    '◀', '▸', '◂',
];

/// Removes a leading UI glyph from each line. A lone ASCII `X` is removed only
/// when the rest of the line starts with a capital letter, so dialogue like
/// "X marks the spot" survives.
fn clean_ocr_text(text: &str) -> String {
    text.lines()
        .map(|line| {
            let line = line.trim();
            let Some(first) = line.chars().next() else {
                return String::new();
            };
            if UI_GLYPHS.contains(&first) {
                return line[first.len_utf8()..].trim_start().to_owned();
            }
            if matches!(first, 'X' | 'x') {
                let rest = line[first.len_utf8()..].trim_start();
                if rest.chars().next().is_some_and(char::is_uppercase) {
                    return rest.to_owned();
                }
            }
            line.to_owned()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn clean_ocr_block(block: OcrBlock) -> OcrBlock {
    let text = clean_ocr_text(block.text());
    if text == block.text() {
        return block;
    }
    OcrBlock::new(text, block.confidence(), block.rect()).unwrap_or(block)
}

/// A line that starts with a capital after a finished sentence begins a new
/// speaker turn or sentence, not a wrapped continuation.
fn lines_belong_together(upper: &str, lower: &str) -> bool {
    if !ends_sentence(upper.trim_end()) {
        return true;
    }
    !lower
        .chars()
        .find(|character| character.is_alphabetic())
        .is_some_and(char::is_uppercase)
}

fn merge_stacked_ocr_blocks(
    blocks: Vec<OcrBlock>,
    grouping: InPlaceGrouping,
    frame: Option<&Frame>,
) -> (Vec<OcrBlock>, u64) {
    let mut merged: Vec<OcrBlock> = Vec::new();
    let mut splits = 0;
    for block in blocks {
        let block = clean_ocr_block(block);
        let stacked = merged
            .iter()
            .rposition(|previous| rects_stack(previous.rect(), block.rect()));
        let Some(index) = stacked else {
            merged.push(block);
            continue;
        };
        if grouping == InPlaceGrouping::Background
            && let Some(frame) = frame
        {
            if classify_plate(frame, merged[index].rect(), block.rect()) == PlateMatch::Different {
                splits += 1;
                merged.push(block);
                continue;
            }
            if !lines_belong_together(merged[index].text(), block.text()) {
                merged.push(block);
                continue;
            }
        }
        let previous = merged[index].rect();
        let text = format!("{}\n{}", merged[index].text(), block.text());
        let x = previous.x().min(block.rect().x());
        let y = previous.y().min(block.rect().y());
        let rect = PixelRect::new(
            x,
            y,
            previous.right().max(block.rect().right()) - x,
            previous.bottom().max(block.rect().bottom()) - y,
        );
        if let Ok(rect) = rect {
            merged[index] = OcrBlock::new(
                text,
                merged[index].confidence().min(block.confidence()),
                rect,
            )
            .expect("grouped text was already valid");
        }
    }
    (merged, splits)
}

fn rects_stack(a: PixelRect, b: PixelRect) -> bool {
    let (upper, lower) = if a.y() <= b.y() { (a, b) } else { (b, a) };
    let gap = lower.y().saturating_sub(upper.bottom());
    let height = upper.height().max(lower.height()).max(1);
    gap <= height / 2 && a.x() < b.right() && b.x() < a.right()
}

/// Per-channel color distance allowed between the gap and the two blocks.
const PLATE_COLOR_TOLERANCE: u8 = 24;
/// Share of gap pixels that must be close to the gap median.
const PLATE_UNIFORMITY_PERCENT: u32 = 80;
/// Upper bound on samples taken from one region.
const PLATE_MAX_SAMPLES: u32 = 4096;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlateMatch {
    Same,
    Different,
    /// The frame is missing or a sampling region is outside it.
    Unavailable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PlateColor {
    r: u8,
    g: u8,
    b: u8,
}

impl PlateColor {
    fn close_to(self, other: Self) -> bool {
        self.r.abs_diff(other.r) <= PLATE_COLOR_TOLERANCE
            && self.g.abs_diff(other.g) <= PLATE_COLOR_TOLERANCE
            && self.b.abs_diff(other.b) <= PLATE_COLOR_TOLERANCE
    }
}

struct PlateSample {
    median: PlateColor,
    uniform_percent: u32,
}

fn plate_sample(frame: &Frame, region: PixelRect) -> Option<PlateSample> {
    if region.width() == 0 || region.height() == 0 {
        return None;
    }
    if region.right() > frame.width() || region.bottom() > frame.height() {
        return None;
    }
    let step = region.width().max(region.height()).div_ceil(64).max(1) as usize;
    let stride = frame.width() as usize * 4;
    let rgba = frame.rgba();
    let mut samples: Vec<PlateColor> = Vec::new();
    for y in (region.y()..region.bottom()).step_by(step) {
        for x in (region.x()..region.right()).step_by(step) {
            let offset = y as usize * stride + x as usize * 4;
            samples.push(PlateColor {
                r: rgba[offset],
                g: rgba[offset + 1],
                b: rgba[offset + 2],
            });
        }
    }
    if samples.is_empty() || samples.len() > PLATE_MAX_SAMPLES as usize {
        return None;
    }
    let median = PlateColor {
        r: median_channel(&samples, |color| color.r),
        g: median_channel(&samples, |color| color.g),
        b: median_channel(&samples, |color| color.b),
    };
    let uniform = samples
        .iter()
        .filter(|color| color.close_to(median))
        .count();
    let uniform_percent = (uniform * 100 / samples.len()) as u32;
    Some(PlateSample {
        median,
        uniform_percent,
    })
}

fn median_channel(samples: &[PlateColor], channel: impl Fn(&PlateColor) -> u8) -> u8 {
    let mut values: Vec<u8> = samples.iter().map(channel).collect();
    values.sort_unstable();
    values[values.len() / 2]
}

/// A solid gap that matches both interiors is one plate. A textured gap or a
/// gap that differs from either interior is a boundary between plates.
fn classify_plate(frame: &Frame, a: PixelRect, b: PixelRect) -> PlateMatch {
    let (upper, lower) = if a.y() <= b.y() { (a, b) } else { (b, a) };
    let gap = lower.y().saturating_sub(upper.bottom());
    if gap == 0 {
        return PlateMatch::Same;
    }
    let left = upper.x().max(lower.x());
    let right = upper.right().min(lower.right());
    let Ok(band) = PixelRect::new(left, upper.bottom(), right.saturating_sub(left), gap) else {
        return PlateMatch::Unavailable;
    };
    let Some(band) = plate_sample(frame, band) else {
        return PlateMatch::Unavailable;
    };
    if band.uniform_percent < PLATE_UNIFORMITY_PERCENT {
        return PlateMatch::Different;
    }
    let (Some(upper), Some(lower)) = (plate_sample(frame, upper), plate_sample(frame, lower))
    else {
        return PlateMatch::Unavailable;
    };
    if band.median.close_to(upper.median) && band.median.close_to(lower.median) {
        PlateMatch::Same
    } else {
        PlateMatch::Different
    }
}

/// Same cards in the same places, within OCR jitter. A real merge or move
/// changes at least one dimension beyond this tolerance.
/// Source boxes from adjacent lines can overlap by a few pixels, and a split
/// at a sentence boundary can leave two translated cards on top of each other.
/// Merge cards whose vertical overlap is a meaningful share of the smaller
/// card, so the overlay never paints two regions over one another.
fn merge_overlapping_in_place_blocks(blocks: Vec<InPlaceBlock>) -> Vec<InPlaceBlock> {
    let mut merged: Vec<InPlaceBlock> = Vec::with_capacity(blocks.len());
    for block in blocks {
        let mut block = block;
        while let Some(index) = merged
            .iter()
            .position(|existing| in_place_blocks_overlap(existing.rect(), block.rect()))
        {
            let existing = merged.remove(index);
            let text = format!("{}\n{}", existing.text(), block.text());
            let rect = union_rect(existing.rect(), block.rect());
            block = InPlaceBlock::new(text, rect).expect("merged in-place text is non-empty");
        }
        merged.push(block);
    }
    merged.sort_by_key(|block| (block.rect().y(), block.rect().x()));
    merged
}

fn in_place_blocks_overlap(a: PixelRect, b: PixelRect) -> bool {
    rects_overlap(a, b)
}

fn in_place_content_settled(a: &InPlaceContent, b: &InPlaceContent) -> bool {
    a.blocks().len() == b.blocks().len()
        && a.blocks().iter().zip(b.blocks()).all(|(a, b)| {
            a.text() == b.text()
                && dimension_close(a.rect().x(), b.rect().x(), 12)
                && dimension_close(a.rect().y(), b.rect().y(), 12)
                && dimension_close(a.rect().width(), b.rect().width(), 0)
                && dimension_close(a.rect().height(), b.rect().height(), 0)
        })
}

fn dimension_close(a: u32, b: u32, minimum: u32) -> bool {
    a.abs_diff(b) <= minimum.max(a.max(b) / 5)
}

fn compile_custom_filters(patterns: &[String]) -> Vec<Regex> {
    patterns
        .iter()
        .filter_map(|pattern| {
            let pattern = pattern.trim();
            if pattern.is_empty() {
                return None;
            }
            match overglot_settings::filters::compile(pattern) {
                Ok(regex) => Some(regex),
                Err(error) => {
                    tracing::warn!(
                        pattern,
                        %error,
                        "skipping an invalid custom OCR filter expression"
                    );
                    None
                }
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PipelineState {
    Idle,
    Watching,
    Settling,
    Translating,
    Showing,
    Paused,
    Error { stage: Stage, message: String },
}

#[derive(Clone, Debug, PartialEq)]
pub enum PipelineAction {
    RunOcr {
        frame: Frame,
        generation: u64,
    },
    Translate {
        request: Box<TranslationRequest>,
        /// One cache key per engine, aligned with the configured chain.
        keys: Box<[CacheKey]>,
        tag: TranslationTag,
    },
    CancelTranslation {
        seq: u64,
        revision: u64,
    },
    CancelAllTranslations,
    ShowPanel(PanelContent),
    ShowInPlace(InPlaceContent),
    Hide,
    DestroyOverlay,
    /// A dialogue line entered the visible history or changed translation
    /// state; the runtime keeps it for the history reader.
    History(HistoryEvent),
    Status(StatusEvent),
}

/// One history mutation emitted by the pipeline.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HistoryEvent {
    /// The line moved into the visible overlay history.
    Displayed { seq: u64, entry: HistoryEntry },
    /// The line received a finished translation.
    Translated { seq: u64, translation: String },
    /// The line's translation failed.
    Failed { seq: u64 },
}

#[derive(Clone, Debug)]
pub enum PipelineEvent {
    Frame {
        now_ms: u64,
        frame: Frame,
    },
    Tick {
        now_ms: u64,
    },
    OcrResult {
        now_ms: u64,
        generation: u64,
        outcome: Result<OcrOutcome, OcrError>,
        duration_ms: u64,
    },
    TranslationDelta {
        now_ms: u64,
        tag: TranslationTag,
        text: String,
        elapsed_ms: u64,
    },
    TranslationResult {
        now_ms: u64,
        tag: TranslationTag,
        result: Result<String, TranslationError>,
        duration_ms: u64,
        /// The engine that served the line: `Some` on success, `None` when
        /// the whole chain failed.
        engine: Option<EngineKind>,
        /// How many fallback attempts the chain made after the primary.
        fallbacks: u32,
        /// The failure reason of each attempted engine, in chain order.
        failures: Vec<EngineFailure>,
    },
    Pause {
        now_ms: u64,
    },
    Resume {
        now_ms: u64,
    },
    SourceEnded {
        now_ms: u64,
    },
    RegionChanged {
        now_ms: u64,
        region: Region,
    },
    SettingsChanged {
        now_ms: u64,
        config: PipelineConfig,
    },
    OverlayStats {
        render_ms: Option<u64>,
        superseded: u64,
    },
    Shutdown {
        now_ms: u64,
    },
}

impl PipelineEvent {
    fn timestamp(&self) -> Option<u64> {
        match self {
            Self::Frame { now_ms, .. }
            | Self::Tick { now_ms }
            | Self::OcrResult { now_ms, .. }
            | Self::TranslationDelta { now_ms, .. }
            | Self::TranslationResult { now_ms, .. }
            | Self::Pause { now_ms }
            | Self::Resume { now_ms }
            | Self::SourceEnded { now_ms }
            | Self::RegionChanged { now_ms, .. }
            | Self::SettingsChanged { now_ms, .. }
            | Self::Shutdown { now_ms } => Some(*now_ms),
            Self::OverlayStats { .. } => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OcrSchedulingMode {
    #[default]
    Active,
    Settling,
    Locked,
    NoTextBackoff,
}

impl OcrSchedulingMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Settling => "settling",
            Self::Locked => "locked",
            Self::NoTextBackoff => "no-text-backoff",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diagnostics {
    pub frames_seen: u64,
    pub frames_skipped_unchanged: u64,
    pub frames_skipped_paused: u64,
    pub frames_skipped_ocr_busy: u64,
    pub ocr_runs: u64,
    pub ocr_dispatched: u64,
    pub ocr_skipped_stable: u64,
    pub ocr_skipped_no_text: u64,
    pub ocr_deferred_busy: u64,
    /// OCR passes that used a text-local crop.
    pub ocr_cropped_runs: u64,
    /// OCR passes that used the full captured frame.
    pub ocr_full_runs: u64,
    /// Cropped passes repeated on the full frame at a block/crop edge.
    pub ocr_crop_edge_retries: u64,
    /// Height of the region applied to the most recent OCR pass.
    pub ocr_last_roi_height: u32,
    pub ocr_mode: OcrSchedulingMode,
    /// The last 64 intervals between OCR dispatches, for the periodic log.
    pub ocr_intervals_ms: VecDeque<u64>,
    pub ocr_errors: u64,
    pub last_ocr_ms: Option<u64>,
    pub ocr_total_ms: u64,
    pub translation_requests: u64,
    pub translation_errors: u64,
    /// Translations abandoned by the in-place stall watchdog.
    pub translation_timeouts: u64,
    /// Lines dropped because the provider returned only previous-line context.
    pub context_echo_dropped: u64,
    /// How many lines each engine served, including cache hits.
    pub served_by: HashMap<EngineKind, u64>,
    /// Fallback attempts made after a primary failure.
    pub fallback_attempts: u64,
    /// Lines served by an engine that was not the primary.
    pub fallback_served: u64,
    /// Failed attempts counted per engine.
    pub engine_failures: HashMap<EngineKind, u64>,
    /// The most recent failure reason per engine.
    pub last_engine_failure: HashMap<EngineKind, String>,
    pub last_translation_ms: Option<u64>,
    pub translation_total_ms: u64,
    pub translation_ttft_ms: Option<u64>,
    pub translation_ttft_total_ms: u64,
    pub translation_ttft_samples: u64,
    pub translation_partial_updates: u64,
    pub translation_stream_failures: u64,
    pub cache_hits: u64,
    pub disk_cache_hits: u64,
    pub fuzzy_cache_hits: u64,
    pub fuzzy_cache_misses: u64,
    pub last_fuzzy_similarity: Option<f32>,
    pub late_results: u64,
    pub no_text: u64,
    pub last_skip_reason: Option<&'static str>,
    pub lines_recognized: u64,
    pub transient_lines_dropped: u64,
    pub duplicate_lines_suppressed: u64,
    /// Finished translations dropped because they repeat the newest visible
    /// translated row.
    pub short_text_ignored: u64,
    /// Fragments removed by custom filter patterns.
    pub filter_fragments_removed: u64,
    /// Recognitions emptied by custom filter patterns.
    pub filtered_text_ignored: u64,
    /// OCR text rejected as HUD, map labels or license plates rather than
    /// spoken dialogue.
    pub non_dialogue_ignored: u64,
    pub truncated_variants_suppressed: u64,
    /// Recognitions refreshed as the same phrase instead of starting a new
    /// translation.
    pub phrase_variants_suppressed: u64,
    /// In-place blocks matched to the previous frame after OCR re-read variation.
    pub in_place_variants_matched: u64,
    /// Recognitions whose normalized text contains more than one physical line.
    pub multiline_blocks: u64,
    /// Candidate stacked pairs kept apart by the background plate test.
    pub in_place_group_splits: u64,
    /// Cross-frame fragments merged into the current line.
    pub line_fragments_merged: u64,
    /// Continuation-looking fragments that did not fit the current line.
    pub line_fragments_unmatched: u64,
    pub lines_translated: u64,
    pub lines_displayed: u64,
    pub display_queue_depth: usize,
    pub display_wait_ms: u64,
    pub display_drops: u64,
    pub translation_in_flight: usize,
    pub translation_queued: usize,
    pub requests_cancelled: u64,
    pub overlay_renders: u64,
    pub overlay_last_render_ms: Option<u64>,
    pub overlay_total_ms: u64,
    pub overlay_superseded_updates: u64,
    pub frames_skipped_idle: u64,
    pub idle_lock_enters: u64,
    pub idle_lock_exits: u64,
    pub idle_time_ms: u64,
    pub idle_lock_active: bool,
    pub cadence_transitions: u64,
    pub fast_bursts: u64,
}

impl Diagnostics {
    pub fn average_ocr_ms(&self) -> Option<u64> {
        self.ocr_total_ms.checked_div(self.ocr_runs)
    }

    pub fn average_ocr_interval_ms(&self) -> Option<u64> {
        if self.ocr_intervals_ms.is_empty() {
            return None;
        }
        let total: u64 = self.ocr_intervals_ms.iter().sum();
        total.checked_div(self.ocr_intervals_ms.len() as u64)
    }

    pub fn ocr_interval_p95_ms(&self) -> Option<u64> {
        if self.ocr_intervals_ms.is_empty() {
            return None;
        }
        let mut values: Vec<u64> = self.ocr_intervals_ms.iter().copied().collect();
        values.sort_unstable();
        let index = ((values.len() - 1) as f64 * 0.95).ceil() as usize;
        values.get(index).copied()
    }

    pub fn average_translation_ms(&self) -> Option<u64> {
        self.translation_total_ms
            .checked_div(self.translation_requests)
    }

    pub fn average_translation_ttft_ms(&self) -> Option<u64> {
        self.translation_ttft_total_ms
            .checked_div(self.translation_ttft_samples)
    }

    pub fn average_overlay_ms(&self) -> Option<u64> {
        self.overlay_total_ms.checked_div(self.overlay_renders)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LineState {
    Pending,
    Ready,
    Failed,
}

#[derive(Clone, Debug)]
pub(super) struct Line {
    seq: u64,
    revision: u64,
    generation: u64,
    source: String,
    language: Language,
    confidence: f32,
    state: LineState,
    translation: Option<String>,
    partial: Option<String>,
    error: Option<String>,
    first_seen_ms: u64,
    last_changed_ms: u64,
    settle_deadline: Option<u64>,
    stable: bool,
    confirmed: bool,
    /// Set exactly when this line enters the visible history. A displayed line
    /// owns one slot until eviction and cannot be enqueued again.
    displayed: bool,
    growing: bool,
    sentence_end: bool,
    pub(super) ready_since_ms: Option<u64>,
    pub(super) visible_since_ms: Option<u64>,
}

fn history_entry_for(line: &Line) -> HistoryEntry {
    match line.state {
        LineState::Ready => match &line.translation {
            Some(translation) => HistoryEntry::ready(line.source.clone(), translation.clone()),
            None => HistoryEntry::pending(line.source.clone()),
        },
        LineState::Failed => HistoryEntry::failed(line.source.clone()),
        LineState::Pending => HistoryEntry::pending(line.source.clone()),
    }
}

/// The largest single card in a dialogue chain. A following line that appears
/// before the hold expires keeps that footprint instead of shrinking the card.
#[derive(Clone, Copy, Debug)]
struct InPlaceSizeHold {
    rect: PixelRect,
    until_ms: u64,
}

/// The last phrase slides from its on-screen rectangle into the history slot.
#[derive(Clone, Debug)]
struct InPlacePrevious {
    text: String,
    start: PixelRect,
    target: PixelRect,
    start_ms: u64,
    until_ms: u64,
}

impl InPlacePrevious {
    fn frame(&self, now_ms: u64, target_alpha: f32) -> Option<(InPlaceBlock, f32)> {
        self.frame_over(now_ms, target_alpha, IN_PLACE_TRANSITION_MS)
    }

    fn frame_over(
        &self,
        now_ms: u64,
        target_alpha: f32,
        duration_ms: u64,
    ) -> Option<(InPlaceBlock, f32)> {
        if now_ms >= self.until_ms {
            return None;
        }
        let progress = if duration_ms == 0 {
            1.0
        } else {
            now_ms.saturating_sub(self.start_ms).min(duration_ms) as f32 / duration_ms as f32
        };
        let eased = 1.0 - (1.0 - progress).powi(3);
        let lerp =
            |from: u32, to: u32| (from as f32 + (to as f32 - from as f32) * eased).round() as u32;
        let rect = PixelRect::new(
            lerp(self.start.x(), self.target.x()),
            lerp(self.start.y(), self.target.y()),
            lerp(self.start.width(), self.target.width()),
            lerp(self.start.height(), self.target.height()),
        )
        .ok()?;
        let target_alpha = if target_alpha.is_finite() {
            target_alpha.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let alpha = 1.0 + (target_alpha - 1.0) * eased;
        let block = InPlaceBlock::new(self.text.clone(), rect).ok()?;
        Some((block, alpha))
    }
}

#[derive(Clone, Debug)]
struct InPlaceState {
    id: u64,
    source: String,
    language: Language,
    rect: PixelRect,
    translation: Option<String>,
}

/// Matches an in-place card across frames, tolerating OCR re-read variants.
/// The bool is true when the match required more than an exact identity.
fn in_place_match<'a>(
    old: &'a [InPlaceState],
    source: &str,
    rect: PixelRect,
    similarity: f32,
) -> Option<(&'a InPlaceState, bool)> {
    let source_key = identity_key(source);
    old.iter()
        .find(|state| rects_overlap(state.rect, rect) && identity_key(&state.source) == source_key)
        .map(|state| (state, false))
        .or_else(|| {
            old.iter()
                .find(|state| {
                    rects_overlap(state.rect, rect)
                        && is_in_place_variant(&state.source, source, similarity)
                })
                .map(|state| (state, true))
        })
}

#[derive(Clone, Debug)]
struct PendingRequest {
    /// When the request was handed to the translation service.
    started_ms: u64,
    keys: Box<[CacheKey]>,
    /// The source line this request translates.
    source_text: String,
    /// Previous-line source/translation pairs included in this request. The
    /// provider may echo them; they must never be shown as the current line.
    context_pairs: Vec<(String, String)>,
    /// Raw streamed text used to sanitize partials while they arrive.
    raw_partial: String,
}

pub struct Pipeline {
    config: PipelineConfig,
    filters: Vec<Regex>,
    prompt: PromptBuilder,
    gate: FrameGate,
    cache: TranslationCache,
    state: PipelineState,
    started: bool,
    paused: bool,
    generation: u64,
    ocr_generation: u64,
    ocr_in_flight: bool,
    /// Set when a changed frame arrived while OCR was busy. The next captured
    /// frame supplies fresh pixels; the old frame is never queued.
    dispatch_due: bool,
    /// First changed frame after start/reset dispatches immediately.
    first_frame_after_reset: bool,
    /// Horizontal band compared by the change gate, derived from the last
    /// recognized blocks. `None` compares the whole region.
    focus_band: Option<(u32, u32)>,
    /// Merged changed rows from the most recent gate observation.
    changed_rows: Vec<(u32, u32)>,
    /// A NoText result keeps the last band for one immediate retry: a new line
    /// in the same place must not wait for the no-text backoff.
    no_text_retry: bool,
    /// No-text results suppress OCR dispatch until this deadline.
    no_text_backoff_until_ms: u64,
    last_ocr_dispatch_ms: Option<u64>,
    /// The full frame that produced the in-flight OCR result, kept for the
    /// background plate test and the boundary retry.
    ocr_frame: Option<(u64, Frame)>,
    /// The crop applied to the in-flight OCR pass; `None` for a full pass.
    ocr_roi: Option<PixelRect>,
    /// When the last full-frame OCR pass was dispatched.
    last_full_scan_ms: Option<u64>,
    next_seq: u64,
    lines: VecDeque<Line>,
    visible: VecDeque<u64>,
    display_queue: VecDeque<u64>,
    translation_queue: VecDeque<(u64, u64)>,
    pending_requests: HashMap<(u64, u64), PendingRequest>,
    context: Vec<(u64, ContextLine)>,
    in_place: Vec<InPlaceState>,
    in_place_queue: VecDeque<u64>,
    in_place_pending: HashMap<u64, PendingRequest>,
    last_in_place: Option<InPlaceContent>,
    in_place_next: Option<InPlaceContent>,
    in_place_hide_deadline: Option<u64>,
    in_place_show_deadline: Option<u64>,
    in_place_visible_since_ms: Option<u64>,
    in_place_size_hold: Option<InPlaceSizeHold>,
    in_place_previous: Option<InPlacePrevious>,
    /// A dense grid of short labels is a menu, not dialogue. Menu items are
    /// translated separately and shown in one panel above the capture region.
    in_place_menu: bool,
    last_menu: Option<PanelContent>,
    now_ms: u64,
    last_shown: Option<PanelContent>,
    last_partial_refresh_ms: u64,
    source_present: bool,
    linger_deadline: Option<u64>,
    linger_expired: bool,
    idle: IdleController,
    diagnostics: Diagnostics,
}

impl Pipeline {
    /// Memory-only pipeline used by tests and callers without persistence.
    pub fn new(config: PipelineConfig) -> Self {
        Self::with_cache(config, TranslationCache::new(256))
    }

    pub fn with_cache(config: PipelineConfig, cache: TranslationCache) -> Self {
        let prompt = PromptBuilder::new(
            config.context_lines,
            config.min_context_chars,
            config.translation_style,
        );
        let filters = compile_custom_filters(&config.filter_patterns);
        let idle = IdleController::new(config.idle.clone());
        Self {
            config,
            filters,
            prompt,
            gate: FrameGate::new(0.005),
            idle,
            cache,
            state: PipelineState::Idle,
            started: false,
            paused: false,
            generation: 0,
            ocr_generation: 0,
            ocr_in_flight: false,
            dispatch_due: false,
            first_frame_after_reset: true,
            focus_band: None,
            changed_rows: Vec::new(),
            no_text_retry: false,
            no_text_backoff_until_ms: 0,
            last_ocr_dispatch_ms: None,
            ocr_frame: None,
            ocr_roi: None,
            last_full_scan_ms: None,
            next_seq: 0,
            lines: VecDeque::new(),
            visible: VecDeque::new(),
            display_queue: VecDeque::new(),
            translation_queue: VecDeque::new(),
            pending_requests: HashMap::new(),
            context: Vec::new(),
            in_place: Vec::new(),
            in_place_queue: VecDeque::new(),
            in_place_pending: HashMap::new(),
            last_in_place: None,
            in_place_next: None,
            in_place_hide_deadline: None,
            in_place_show_deadline: None,
            in_place_visible_since_ms: None,
            in_place_size_hold: None,
            in_place_previous: None,
            in_place_menu: false,
            last_menu: None,
            now_ms: 0,
            last_shown: None,
            last_partial_refresh_ms: 0,
            source_present: false,
            linger_deadline: None,
            linger_expired: false,
            diagnostics: Diagnostics::default(),
        }
    }

    pub fn state(&self) -> PipelineState {
        self.state.clone()
    }

    /// Read-only inspection of the translation cache, for tests and status.
    pub fn cache(&self) -> &TranslationCache {
        &self.cache
    }

    /// Mutable access used by tests to seed entries.
    pub fn cache_mut(&mut self) -> &mut TranslationCache {
        &mut self.cache
    }

    pub fn diagnostics(&self) -> &Diagnostics {
        &self.diagnostics
    }

    pub fn config(&self) -> &PipelineConfig {
        &self.config
    }

    /// The interval between OCR probes. Capture forwarding keeps its own
    /// configured cadence and is not paced by this value.
    pub fn ocr_probe_interval_ms(&self) -> u64 {
        self.idle.ocr_probe_interval_ms()
    }

    /// True while the pipeline has work that can make progress on a short poll.
    /// Work the runtime can advance without waiting on a translation reply.
    pub fn needs_local_poll(&self) -> bool {
        if !self.started || self.paused || self.state == PipelineState::Idle {
            return false;
        }
        self.ocr_in_flight
            || self.dispatch_due
            || !self.display_queue.is_empty()
            || !self.in_place_queue.is_empty()
    }

    pub fn needs_active_poll(&self) -> bool {
        if !self.started || self.paused || self.state == PipelineState::Idle {
            return false;
        }
        self.needs_local_poll()
            || !self.translation_queue.is_empty()
            || !self.pending_requests.is_empty()
    }

    /// The nearest pipeline timer deadline in `PipelineEvent` milliseconds.
    pub fn next_deadline_ms(&self) -> Option<u64> {
        let display_hold = if !self.display_queue.is_empty()
            && self.config.advance_mode == AdvanceMode::Auto
            && self.config.min_visible_ms > 0
        {
            self.visible
                .iter()
                .filter_map(|seq| {
                    let line = self.line(*seq)?;
                    if line.state == LineState::Pending {
                        return None;
                    }
                    line_visible_since(line)
                        .map(|since| since.saturating_add(self.config.min_visible_ms))
                })
                .min()
        } else {
            None
        };
        let animation = self.in_place_previous.as_ref().and_then(|previous| {
            let end = previous.start_ms.saturating_add(IN_PLACE_TRANSITION_MS);
            (self.now_ms < end).then(|| self.now_ms.saturating_add(IN_PLACE_ANIMATION_MS).min(end))
        });
        let transition = self.in_place_next.as_ref().and_then(|_| {
            self.in_place_previous
                .as_ref()
                .map(|previous| previous.start_ms.saturating_add(IN_PLACE_TRANSITION_MS))
        });
        let previous_expiry = self
            .in_place_previous
            .as_ref()
            .map(|previous| previous.until_ms);
        [
            display_hold,
            animation,
            transition,
            previous_expiry,
            self.lines
                .iter()
                .filter_map(|line| line.settle_deadline)
                .min(),
            self.linger_deadline,
            self.in_place_hide_deadline,
            self.in_place_show_deadline,
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub fn start(&mut self) -> Vec<PipelineAction> {
        if self.started {
            return Vec::new();
        }
        self.started = true;
        self.state = PipelineState::Watching;
        self.gate.reset();
        self.reset_ocr_schedule();
        Vec::new()
    }

    fn reset_ocr_schedule(&mut self) {
        self.dispatch_due = false;
        self.first_frame_after_reset = true;
        self.focus_band = None;
        self.changed_rows.clear();
        self.no_text_retry = false;
        self.no_text_backoff_until_ms = 0;
        self.last_ocr_dispatch_ms = None;
        self.ocr_roi = None;
        self.last_full_scan_ms = None;
    }

    pub fn handle(&mut self, event: PipelineEvent) -> Vec<PipelineAction> {
        if let Some(now_ms) = event.timestamp() {
            self.now_ms = now_ms;
        }
        let mut actions = Vec::new();
        match event {
            PipelineEvent::Frame { now_ms, frame } => self.on_frame(now_ms, frame, &mut actions),
            PipelineEvent::Tick { now_ms } => self.on_tick(now_ms, &mut actions),
            PipelineEvent::OcrResult {
                now_ms,
                generation,
                outcome,
                duration_ms,
            } => self.on_ocr_result(now_ms, generation, outcome, duration_ms, &mut actions),
            PipelineEvent::TranslationDelta {
                now_ms,
                tag,
                text,
                elapsed_ms,
            } => self.on_translation_delta(now_ms, tag, text, elapsed_ms, &mut actions),
            PipelineEvent::TranslationResult {
                now_ms,
                tag,
                result,
                duration_ms,
                engine,
                fallbacks,
                failures,
            } => self.on_translation_result(
                now_ms,
                tag,
                result,
                duration_ms,
                EngineOutcome {
                    engine,
                    fallbacks,
                    failures,
                },
                &mut actions,
            ),
            PipelineEvent::Pause { now_ms } => self.pause(now_ms, &mut actions),
            PipelineEvent::Resume { now_ms: _ } => self.resume(&mut actions),
            PipelineEvent::SourceEnded { now_ms: _ } => self.source_ended(&mut actions),
            PipelineEvent::RegionChanged {
                now_ms: _,
                region: _,
            } => self.region_changed(&mut actions),
            PipelineEvent::SettingsChanged { now_ms: _, config } => {
                self.settings_changed(config, &mut actions)
            }
            PipelineEvent::OverlayStats {
                render_ms,
                superseded,
            } => {
                if let Some(render_ms) = render_ms {
                    self.diagnostics.overlay_renders += 1;
                    self.diagnostics.overlay_last_render_ms = Some(render_ms);
                    self.diagnostics.overlay_total_ms =
                        self.diagnostics.overlay_total_ms.saturating_add(render_ms);
                }
                self.diagnostics.overlay_superseded_updates = self
                    .diagnostics
                    .overlay_superseded_updates
                    .saturating_add(superseded);
            }
            PipelineEvent::Shutdown { now_ms: _ } => self.shutdown(&mut actions),
        }
        actions
    }

    fn on_frame(&mut self, now_ms: u64, frame: Frame, actions: &mut Vec<PipelineAction>) {
        self.diagnostics.frames_seen += 1;
        if !self.started || self.state == PipelineState::Idle {
            return;
        }
        if self.paused || self.state == PipelineState::Paused {
            self.diagnostics.frames_skipped_paused += 1;
            self.diagnostics.last_skip_reason = Some("paused");
            return;
        }
        if matches!(self.state, PipelineState::Error { .. }) {
            self.state = PipelineState::Watching;
        }
        let was_locked = self.idle.is_locked();
        let lock_age_before = self.idle.lock_age_ms(now_ms);
        let interval_before = self.idle.ocr_probe_interval_ms();
        let observation = self.gate.observe_in_band(&frame, self.focus_band);
        self.changed_rows = observation.changed_rows.clone();
        let decision = self.idle.observe_frame(now_ms, observation.score);
        let lock_released = was_locked && !self.idle.is_locked();
        if lock_released {
            self.record_idle_exit(lock_age_before);
            // Force the current frame through OCR so the changed content is
            // recognized without waiting for another capture sample.
            self.gate.reset();
        }
        self.diagnostics.fast_bursts = self.idle.bursts_started();
        if self.idle.ocr_probe_interval_ms() != interval_before {
            self.diagnostics.cadence_transitions += 1;
        }

        if decision == FrameDecision::SkipLocked {
            self.diagnostics.frames_skipped_idle += 1;
            // Background motion outside the focus band is the only signal that
            // a subtitle may have moved out of the last band. Probe it at the
            // idle/deep interval instead of OCRing every frame. A static scene
            // has no whole-region change and probes nothing.
            let probe_due = self.last_ocr_dispatch_ms.is_none_or(|last| {
                now_ms.saturating_sub(last) >= self.idle.ocr_probe_interval_ms()
            });
            if !self.ocr_in_flight
                && probe_due
                && observation.whole_score > self.config.idle.enter_threshold
            {
                self.dispatch_due = false;
                self.try_dispatch_ocr(now_ms, frame, actions);
                return;
            }
            self.diagnostics.ocr_skipped_stable += 1;
            self.diagnostics.last_skip_reason = Some("idle-lock");
            self.dispatch_due = false;
            self.update_ocr_mode(now_ms);
            return;
        }

        if now_ms < self.no_text_backoff_until_ms {
            // NoText normally waits for the backoff. A new line in the band
            // that just held text is the common case and must not wait a full
            // second; allow one immediate retry in that band.
            let retry_in_band = self.no_text_retry
                && self.focus_band.is_some()
                && observation.changed
                && !self.ocr_in_flight;
            if !retry_in_band {
                self.diagnostics.ocr_skipped_no_text += 1;
                self.diagnostics.last_skip_reason = Some("no-text-backoff");
                self.dispatch_due = false;
                self.update_ocr_mode(now_ms);
                return;
            }
            self.no_text_retry = false;
            self.no_text_backoff_until_ms = 0;
            // One shot: if this probe is also NoText, do not retry forever.
            self.focus_band = None;
        } else if self.no_text_retry {
            self.no_text_retry = false;
            self.focus_band = None;
        }

        // A frame changed while OCR was busy. The next captured frame is
        // dispatched as-is; the old frame is never queued.
        if self.dispatch_due && !self.ocr_in_flight {
            self.dispatch_due = false;
            self.try_dispatch_ocr(now_ms, frame, actions);
            return;
        }

        if self.ocr_in_flight {
            if observation.changed || lock_released {
                self.dispatch_due = true;
                self.diagnostics.frames_skipped_ocr_busy += 1;
                self.diagnostics.ocr_deferred_busy += 1;
                self.diagnostics.last_skip_reason = Some("ocr-busy");
            } else {
                self.diagnostics.frames_skipped_unchanged += 1;
                self.diagnostics.last_skip_reason = Some("unchanged");
            }
            self.update_ocr_mode(now_ms);
            return;
        }

        if !observation.changed && !lock_released {
            self.diagnostics.frames_skipped_unchanged += 1;
            self.diagnostics.last_skip_reason = Some("unchanged");
            self.update_ocr_mode(now_ms);
            return;
        }

        self.try_dispatch_ocr(now_ms, frame, actions);
    }

    fn try_dispatch_ocr(&mut self, now_ms: u64, frame: Frame, actions: &mut Vec<PipelineAction>) {
        if self.ocr_in_flight {
            self.dispatch_due = true;
            self.diagnostics.frames_skipped_ocr_busy += 1;
            self.diagnostics.ocr_deferred_busy += 1;
            self.diagnostics.last_skip_reason = Some("ocr-busy");
            self.update_ocr_mode(now_ms);
            return;
        }
        if now_ms < self.no_text_backoff_until_ms {
            self.diagnostics.ocr_skipped_no_text += 1;
            self.diagnostics.last_skip_reason = Some("no-text-backoff");
            self.update_ocr_mode(now_ms);
            return;
        }
        if let Some(previous) = self.last_ocr_dispatch_ms {
            let interval = now_ms.saturating_sub(previous);
            if interval > 0 {
                if self.diagnostics.ocr_intervals_ms.len() == 64 {
                    self.diagnostics.ocr_intervals_ms.pop_front();
                }
                self.diagnostics.ocr_intervals_ms.push_back(interval);
            }
        }
        self.last_ocr_dispatch_ms = Some(now_ms);
        self.dispatch_ocr(now_ms, frame, actions);
    }

    fn update_ocr_mode(&mut self, now_ms: u64) {
        self.diagnostics.ocr_mode = if self.idle.is_locked() {
            OcrSchedulingMode::Locked
        } else if now_ms < self.no_text_backoff_until_ms {
            OcrSchedulingMode::NoTextBackoff
        } else if self.dispatch_due {
            OcrSchedulingMode::Settling
        } else {
            OcrSchedulingMode::Active
        };
    }

    fn dispatch_ocr(&mut self, now_ms: u64, frame: Frame, actions: &mut Vec<PipelineAction>) {
        let full_scan_due = self
            .last_full_scan_ms
            .is_none_or(|last| now_ms.saturating_sub(last) >= OCR_FULL_SCAN_INTERVAL_MS);
        let force_full = self.first_frame_after_reset || self.focus_band.is_none() || full_scan_due;
        self.first_frame_after_reset = false;
        let roi = (!force_full)
            .then(|| ocr_roi(&frame, self.focus_band, &self.changed_rows))
            .flatten();
        match roi {
            Some(roi) => self.dispatch_cropped_ocr(now_ms, frame, roi, actions),
            None => self.dispatch_full_ocr(now_ms, frame, actions),
        }
    }

    fn dispatch_full_ocr(&mut self, now_ms: u64, frame: Frame, actions: &mut Vec<PipelineAction>) {
        self.ocr_generation += 1;
        self.ocr_in_flight = true;
        self.ocr_frame = Some((self.ocr_generation, frame.clone()));
        self.ocr_roi = None;
        self.last_full_scan_ms = Some(now_ms);
        self.diagnostics.ocr_runs += 1;
        self.diagnostics.ocr_dispatched += 1;
        self.diagnostics.ocr_full_runs += 1;
        self.diagnostics.ocr_last_roi_height = frame.height();
        self.diagnostics.ocr_mode = OcrSchedulingMode::Active;
        actions.push(PipelineAction::RunOcr {
            frame: self.ocr_input(frame),
            generation: self.ocr_generation,
        });
    }

    /// Applies the active profile's optional contrast normalization to the
    /// frame sent for recognition. The stored `ocr_frame` stays raw.
    fn ocr_input(&self, frame: Frame) -> Frame {
        if !self.config.ocr_enhance_contrast {
            return frame;
        }
        match enhance_contrast(&frame) {
            Ok(enhanced) => enhanced,
            Err(error) => {
                tracing::warn!(%error, "OCR contrast normalization failed; using the raw frame");
                frame
            }
        }
    }

    fn dispatch_cropped_ocr(
        &mut self,
        now_ms: u64,
        frame: Frame,
        roi: PixelRect,
        actions: &mut Vec<PipelineAction>,
    ) {
        let cropped = match crop_frame(&frame, roi) {
            Ok(cropped) => cropped,
            Err(_) => {
                self.dispatch_full_ocr(now_ms, frame, actions);
                return;
            }
        };
        self.ocr_generation += 1;
        self.ocr_in_flight = true;
        self.ocr_frame = Some((self.ocr_generation, frame));
        self.ocr_roi = Some(roi);
        self.diagnostics.ocr_runs += 1;
        self.diagnostics.ocr_dispatched += 1;
        self.diagnostics.ocr_cropped_runs += 1;
        self.diagnostics.ocr_last_roi_height = roi.height();
        self.diagnostics.ocr_mode = OcrSchedulingMode::Active;
        actions.push(PipelineAction::RunOcr {
            frame: self.ocr_input(cropped),
            generation: self.ocr_generation,
        });
    }

    fn record_idle_exit(&mut self, lock_age: Option<u64>) {
        self.diagnostics.idle_lock_exits += 1;
        self.diagnostics.idle_time_ms = self
            .diagnostics
            .idle_time_ms
            .saturating_add(lock_age.unwrap_or(0));
        self.diagnostics.idle_lock_active = false;
    }

    fn on_ocr_result(
        &mut self,
        now_ms: u64,
        generation: u64,
        outcome: Result<OcrOutcome, OcrError>,
        duration_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        if generation != self.ocr_generation {
            self.diagnostics.late_results += 1;
            return;
        }
        self.ocr_in_flight = false;
        let applied_roi = self.ocr_roi.take();
        let frame = self
            .ocr_frame
            .take()
            .filter(|(frame_generation, _)| *frame_generation == generation)
            .map(|(_, frame)| frame);
        self.diagnostics.last_ocr_ms = Some(duration_ms);
        self.diagnostics.ocr_total_ms = self.diagnostics.ocr_total_ms.saturating_add(duration_ms);
        let clipped = match (&outcome, applied_roi) {
            (Ok(OcrOutcome::Text { blocks, .. }), Some(roi)) => blocks
                .iter()
                .any(|block| touches_crop_edge(block.rect(), roi)),
            _ => false,
        };
        if clipped && let Some(full_frame) = frame.as_ref() {
            self.diagnostics.ocr_crop_edge_retries += 1;
            self.dispatch_full_ocr(now_ms, full_frame.clone(), actions);
            return;
        }
        let outcome = match applied_roi {
            Some(roi) => match outcome {
                Ok(outcome) => Ok(offset_ocr_outcome(outcome, roi)),
                Err(error) => Err(error),
            },
            None => outcome,
        };
        self.focus_band = match (&outcome, frame.as_ref()) {
            (Ok(OcrOutcome::Text { blocks, .. }), Some(frame)) if !blocks.is_empty() => {
                focus_band_from_blocks(blocks, frame.height())
            }
            // Keep the last band through NoText so a new line in the same
            // place can bypass the no-text backoff once.
            (Ok(OcrOutcome::NoText), _) => self.focus_band,
            _ => None,
        };

        match outcome {
            Err(error) => {
                self.diagnostics.ocr_errors += 1;
                self.no_text_retry = false;
                self.state = PipelineState::Error {
                    stage: Stage::Ocr,
                    message: error.to_string(),
                };
                actions.push(PipelineAction::Status(StatusEvent::Error {
                    stage: Stage::Ocr,
                    message: error.to_string(),
                }));
            }
            Ok(OcrOutcome::NoText) => {
                self.diagnostics.no_text += 1;
                self.no_text_retry = true;
                self.no_text_backoff_until_ms = now_ms.saturating_add(1_000);
                self.handle_no_text(now_ms, actions);
                actions.push(PipelineAction::Status(StatusEvent::NoText));
            }
            Ok(OcrOutcome::Text {
                text,
                confidence,
                language,
                blocks,
            }) => {
                self.no_text_retry = false;
                self.no_text_backoff_until_ms = 0;
                tracing::debug!(
                    chars = text.chars().count(),
                    confidence,
                    ?language,
                    text = %text,
                    "OCR text"
                );
                let chars = if self.config.overlay_mode == OverlayMode::InPlace {
                    self.idle.note_ocr_text(now_ms, Some(&text));
                    self.handle_in_place(now_ms, blocks, language, frame.as_ref(), actions);
                    self.in_place
                        .iter()
                        .map(|block| block.source.chars().count())
                        .sum()
                } else {
                    self.handle_text(now_ms, text, confidence, language, actions);
                    self.lines
                        .back()
                        .map_or(0, |line| line.source.chars().count())
                };
                actions.push(PipelineAction::Status(StatusEvent::Ocr {
                    language,
                    confidence,
                    chars,
                    duration_ms,
                }));
            }
        }

        self.update_ocr_mode(now_ms);
    }

    fn handle_text(
        &mut self,
        now_ms: u64,
        text: String,
        confidence: f32,
        language: Language,
        actions: &mut Vec<PipelineAction>,
    ) {
        let text = clean_ocr_text(&text);
        let text = text.trim().to_owned();
        if text.is_empty() {
            self.handle_no_text(now_ms, actions);
            return;
        }
        let (text, removed) = remove_custom_filter_matches(&text, &self.filters);
        if removed > 0 {
            self.diagnostics.filter_fragments_removed = self
                .diagnostics
                .filter_fragments_removed
                .saturating_add(removed as u64);
        }
        if text.is_empty() {
            self.diagnostics.filtered_text_ignored += 1;
            self.diagnostics.last_skip_reason = Some("filtered");
            self.handle_no_text(now_ms, actions);
            return;
        }
        if text.chars().count() < self.config.min_text_chars {
            self.diagnostics.short_text_ignored += 1;
            self.diagnostics.last_skip_reason = Some("short");
            self.handle_no_text(now_ms, actions);
            return;
        }
        if !looks_like_dialogue(&text) {
            self.diagnostics.non_dialogue_ignored += 1;
            self.diagnostics.last_skip_reason = Some("not-dialogue");
            self.handle_no_text(now_ms, actions);
            return;
        }
        if text.contains('\n') {
            self.diagnostics.multiline_blocks += 1;
        }
        let entered_idle = self.idle.note_ocr_text(now_ms, Some(&text));
        if entered_idle {
            self.diagnostics.idle_lock_enters += 1;
            self.diagnostics.idle_lock_active = true;
        }
        self.source_present = true;
        self.linger_deadline = None;
        self.linger_expired = false;

        if let Some(newest) = self.lines.back() {
            if newest.source == text {
                let seq = newest.seq;
                if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                }
                self.update_state();
                self.refresh_panel(actions);
                return;
            }

            if let Some(source) = phrase_identity(&newest.source, &text) {
                let seq = newest.seq;
                if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                    if line.source != source {
                        line.source = source;
                        line.sentence_end = ends_sentence(&line.source);
                    }
                }
                self.diagnostics.phrase_variants_suppressed += 1;
                self.diagnostics.last_skip_reason = Some("phrase");
                self.update_state();
                self.refresh_panel(actions);
                return;
            }

            let growth = is_growth(&newest.source, &text);
            if growth {
                self.apply_growth(now_ms, text, confidence, language, actions);
                return;
            }

            if is_jitter(&newest.source, &text, self.config.similarity) {
                let seq = newest.seq;
                let sentence_end = ends_sentence(&text);
                let was_sentence_end = newest.sentence_end;
                if sentence_end && !was_sentence_end {
                    // A completed line may contain OCR noise in its prefix.
                    // Keep the candidate text so the completed line is
                    // translated once instead of freezing the partial source.
                    self.apply_growth(now_ms, text, confidence, language, actions);
                } else if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                }
                return;
            }

            if is_truncation(&newest.source, &text) {
                let seq = newest.seq;
                self.diagnostics.truncated_variants_suppressed += 1;
                self.diagnostics.last_skip_reason = Some("truncated");
                if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                }
                self.update_state();
                return;
            }

            if now_ms.saturating_sub(newest.first_seen_ms) <= FRAGMENT_MERGE_WINDOW_MS {
                let merge = merge_fragment(&newest.source, &text);
                let seq = newest.seq;
                match merge {
                    FragmentMerge::Merged(merged) => {
                        self.diagnostics.line_fragments_merged += 1;
                        self.apply_growth(now_ms, merged, confidence, language, actions);
                        return;
                    }
                    FragmentMerge::Contained => {
                        if let Some(line) = self.line_mut(seq) {
                            line.last_changed_ms = now_ms;
                        }
                        self.update_state();
                        self.refresh_panel(actions);
                        return;
                    }
                    FragmentMerge::Unmatched => {
                        self.diagnostics.line_fragments_unmatched += 1;
                    }
                    FragmentMerge::None => {}
                }
            }
        }

        if let Some(seq) = self.recent_duplicate(&text) {
            let dropped = self.discard_provisional_after(seq);
            if dropped > 0 {
                self.diagnostics.transient_lines_dropped += dropped as u64;
                self.diagnostics.duplicate_lines_suppressed += 1;
                self.diagnostics.last_skip_reason = Some("duplicate");
                if let Some(line) = self.line_mut(seq) {
                    line.last_changed_ms = now_ms;
                }
                self.update_state();
                self.refresh_panel(actions);
                return;
            }
        }

        self.start_new_line(now_ms, text, confidence, language);
        self.update_state();
        self.refresh_panel(actions);
    }

    fn apply_growth(
        &mut self,
        now_ms: u64,
        text: String,
        confidence: f32,
        language: Language,
        actions: &mut Vec<PipelineAction>,
    ) {
        let Some(seq) = self.lines.back().map(|line| line.seq) else {
            return;
        };
        let generation = self.generation;
        let settle_ms = self.config.settle_ms;
        let growth_settle_ms = self.config.growth_settle_ms;
        let old_revision = {
            let Some(line) = self.line_mut(seq) else {
                return;
            };
            let old_revision = line.revision;
            line.revision = line.revision.saturating_add(1);
            line.generation = generation;
            line.source = text;
            line.confidence = confidence;
            line.language = language;
            line.last_changed_ms = now_ms;
            line.growing = true;
            line.sentence_end = ends_sentence(&line.source);
            line.state = LineState::Pending;
            line.translation = None;
            line.partial = None;
            line.error = None;
            line.ready_since_ms = None;
            line.stable = false;
            let delay = if line.growing && !line.sentence_end {
                growth_settle_ms
            } else {
                settle_ms
            };
            line.settle_deadline = Some(now_ms.saturating_add(delay));
            old_revision
        };
        self.cancel_request(seq, old_revision, now_ms, actions);
        self.translation_queue
            .retain(|&(queued_seq, revision)| !(queued_seq == seq && revision == old_revision));
        self.display_queue.retain(|queued| *queued != seq);
        self.context.retain(|(line_seq, _)| *line_seq != seq);
        self.update_state();
        self.refresh_panel(actions);
    }

    fn start_new_line(&mut self, now_ms: u64, text: String, confidence: f32, language: Language) {
        let dropped = self.discard_provisional_tail();
        if dropped > 0 {
            self.diagnostics.transient_lines_dropped += dropped as u64;
            self.diagnostics.last_skip_reason = Some("provisional");
        }
        self.next_seq += 1;
        let seq = self.next_seq;
        let sentence_end = ends_sentence(&text);
        let delay = self.config.settle_ms;
        self.lines.push_back(Line {
            seq,
            revision: 1,
            generation: self.generation,
            source: text,
            language,
            confidence,
            state: LineState::Pending,
            translation: None,
            partial: None,
            error: None,
            first_seen_ms: now_ms,
            last_changed_ms: now_ms,
            settle_deadline: Some(now_ms.saturating_add(delay)),
            stable: false,
            confirmed: false,
            displayed: false,
            growing: false,
            sentence_end,
            ready_since_ms: None,
            visible_since_ms: None,
        });
        self.state = PipelineState::Settling;
        self.linger_deadline = None;
        self.linger_expired = false;
    }

    fn handle_in_place(
        &mut self,
        now_ms: u64,
        blocks: Vec<OcrBlock>,
        language: Language,
        frame: Option<&Frame>,
        actions: &mut Vec<PipelineAction>,
    ) {
        if is_menu_grid(&blocks) {
            self.clear_in_place(actions);
            return;
        }
        if self.in_place_menu {
            self.in_place_menu = false;
            self.last_menu = None;
        }
        let (blocks, splits) =
            merge_stacked_ocr_blocks(blocks, self.config.in_place_grouping, frame);
        self.diagnostics.in_place_group_splits = self
            .diagnostics
            .in_place_group_splits
            .saturating_add(splits);
        if blocks.is_empty() {
            self.defer_in_place_hide(now_ms, actions);
            return;
        }
        let old = std::mem::take(&mut self.in_place);
        let mut next = Vec::with_capacity(blocks.len());
        for block in blocks {
            let source = block.text().trim().to_owned();
            if source.is_empty() {
                continue;
            }
            let (source, removed) = remove_custom_filter_matches(&source, &self.filters);
            if removed > 0 {
                self.diagnostics.filter_fragments_removed = self
                    .diagnostics
                    .filter_fragments_removed
                    .saturating_add(removed as u64);
            }
            let source = source.trim().to_owned();
            if source.is_empty() {
                self.diagnostics.filtered_text_ignored += 1;
                self.diagnostics.last_skip_reason = Some("filtered");
                continue;
            }
            if !looks_like_dialogue(&source) {
                self.diagnostics.non_dialogue_ignored += 1;
                self.diagnostics.last_skip_reason = Some("not-dialogue");
                continue;
            }
            let rect = block.rect();
            let matched = in_place_match(&old, &source, rect, self.config.similarity)
                .map(|(state, variant)| (state.clone(), variant));
            if let Some((mut existing, variant)) = matched {
                if variant {
                    self.diagnostics.in_place_variants_matched += 1;
                }
                existing.rect = rect;
                existing.language = language;
                next.push(existing);
            } else {
                let id = self.next_seq;
                self.next_seq += 1;
                self.in_place_queue.push_back(id);
                next.push(InPlaceState {
                    id,
                    source,
                    language,
                    rect,
                    translation: None,
                });
            }
        }

        for stale in &old {
            if !next.iter().any(|state| state.id == stale.id) {
                self.in_place_pending.remove(&stale.id);
                self.in_place_queue.retain(|id| *id != stale.id);
                actions.push(PipelineAction::CancelTranslation {
                    seq: stale.id,
                    revision: 0,
                });
            }
        }
        if !next.is_empty() {
            self.in_place_hide_deadline = None;
        }
        self.in_place = next;
        self.source_present = true;
        self.linger_deadline = None;
        self.linger_expired = false;
        self.pump_in_place(now_ms, actions);
        if self.in_place_menu {
            self.refresh_menu_panel(actions);
        } else {
            self.refresh_in_place(actions);
        }
    }

    fn refresh_menu_panel(&mut self, actions: &mut Vec<PipelineAction>) {
        if self.in_place.is_empty() {
            self.defer_in_place_hide(self.now_ms, actions);
            return;
        }
        let rows = menu_rows(&self.in_place);
        let text = rows
            .iter()
            .map(|row| {
                row.iter()
                    .map(|item| item.translation.as_deref().unwrap_or(&item.source))
                    .collect::<Vec<_>>()
                    .join(" · ")
            })
            .collect::<Vec<_>>()
            .join("\n");
        if text.is_empty() {
            return;
        }
        let panel = PanelContent::new(vec![PanelEntry::current(text)]);
        if self.last_menu.as_ref() == Some(&panel) {
            return;
        }
        self.last_menu = Some(panel.clone());
        actions.push(PipelineAction::ShowPanel(panel));
    }

    fn pump_in_place(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        while self.in_place_pending.len() < self.config.max_in_flight.max(1) {
            let Some(id) = self.in_place_queue.pop_front() else {
                break;
            };
            let Some(block) = self
                .in_place
                .iter()
                .find(|block| block.id == id && block.translation.is_none())
            else {
                continue;
            };
            let source_text = block.source.clone();
            let language = block.language;
            let context = match TranslationContext::new(
                Vec::new(),
                self.config.game_notes.clone(),
                self.config.target_language.clone(),
            ) {
                Ok(context) => context,
                Err(_) => continue,
            };
            let request =
                match TranslationRequest::new(source_text.clone(), context, self.generation) {
                    Ok(request) => request,
                    Err(_) => continue,
                };
            let keys = self.build_keys(&request, language);
            if let Some(cached) = self
                .cache
                .lookup_chain(&keys)
                .map(|(_, text)| decode_html_entities(&text))
            {
                self.diagnostics.cache_hits += 1;
                if let Some(block) = self.in_place.iter_mut().find(|block| block.id == id) {
                    block.translation = Some(cached);
                }
                continue;
            }
            self.diagnostics.translation_requests += 1;
            self.in_place_pending.insert(
                id,
                PendingRequest {
                    started_ms: now_ms,
                    keys,
                    source_text: source_text.clone(),
                    context_pairs: Vec::new(),
                    raw_partial: String::new(),
                },
            );
            self.state = PipelineState::Translating;
            actions.push(PipelineAction::Status(StatusEvent::Translating {
                chars: source_text.chars().count(),
                generation: self.generation,
            }));
            actions.push(PipelineAction::Translate {
                request: Box::new(request),
                keys: self
                    .in_place_pending
                    .get(&id)
                    .expect("pending in-place request")
                    .keys
                    .clone(),
                tag: TranslationTag {
                    generation: self.generation,
                    seq: id,
                    revision: 0,
                },
            });
            let _ = now_ms;
        }
    }

    fn on_in_place_result(
        &mut self,
        tag: TranslationTag,
        result: Result<String, TranslationError>,
        duration_ms: u64,
        engine: Option<EngineKind>,
        actions: &mut Vec<PipelineAction>,
    ) {
        let Some(pending) = self.in_place_pending.remove(&tag.seq) else {
            self.diagnostics.late_results += 1;
            return;
        };
        self.diagnostics.last_translation_ms = Some(duration_ms);
        self.diagnostics.translation_total_ms = self
            .diagnostics
            .translation_total_ms
            .saturating_add(duration_ms);
        match result {
            Ok(text) => {
                let text = decode_html_entities(&text);
                if let Some(key) = self.serving_key(&pending.keys, engine) {
                    self.cache.store(key, text.clone());
                }
                if let Some(block) = self.in_place.iter_mut().find(|block| block.id == tag.seq) {
                    block.translation = Some(text);
                } else {
                    self.diagnostics.late_results += 1;
                }
            }
            Err(_) => {
                self.diagnostics.translation_errors += 1;
                self.in_place.retain(|block| block.id != tag.seq);
            }
        }
        self.refresh_in_place(actions);
    }

    /// Keeps the visible cards through a short OCR miss, but still hides them
    /// once the text is really gone and the visible minimum has elapsed.
    fn defer_in_place_hide(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        self.in_place_next = None;
        self.in_place_show_deadline = None;
        if self.last_in_place.is_none() && self.last_menu.is_none() {
            self.clear_in_place(actions);
            return;
        }
        let hide_after = now_ms.saturating_add(IN_PLACE_HIDE_GRACE_MS);
        let visible_until = if self.in_place_menu {
            now_ms
        } else {
            self.in_place_visible_since_ms
                .map(|shown| shown.saturating_add(self.config.min_visible_ms))
                .unwrap_or(now_ms)
        };
        self.in_place_hide_deadline = Some(match self.in_place_hide_deadline {
            None => hide_after.max(visible_until),
            // Repeated misses keep the original grace deadline; otherwise a
            // game that keeps animating without subtitles would never hide.
            Some(current) => current.max(visible_until),
        });
    }

    fn emit_in_place(&mut self, content: InPlaceContent, actions: &mut Vec<PipelineAction>) {
        let content = self.attach_in_place_previous(content);
        self.in_place_menu = false;
        self.last_menu = None;
        self.last_in_place = Some(content.clone());
        self.in_place_visible_since_ms = Some(self.now_ms);
        self.in_place_next = None;
        self.in_place_show_deadline = None;
        self.in_place_hide_deadline = None;
        actions.push(PipelineAction::ShowInPlace(content));
    }

    /// Starts the previous single-card phrase from its last on-screen rectangle
    /// and returns the first animation frame. It expires after the configured
    /// linger, independent of the current card's minimum visible time.
    fn attach_in_place_previous(&mut self, content: InPlaceContent) -> InPlaceContent {
        if content.len() != 1 || self.config.linger_ms == 0 {
            self.in_place_previous = None;
            return content;
        }
        let current = content.blocks()[0].clone();
        let predecessor = self
            .last_in_place
            .as_ref()
            .filter(|last| last.len() == 1)
            .map(|last| last.blocks()[0].clone())
            .filter(|last| identity_key(last.text()) != identity_key(current.text()));
        let Some(predecessor) = predecessor else {
            self.in_place_previous = None;
            return content;
        };
        let gap = 8;
        let Some(y) = current
            .rect()
            .y()
            .checked_sub(predecessor.rect().height().saturating_add(gap))
        else {
            self.in_place_previous = None;
            return content;
        };
        let Ok(target) = PixelRect::new(
            current.rect().x(),
            y,
            current.rect().width(),
            predecessor.rect().height(),
        ) else {
            self.in_place_previous = None;
            return content;
        };
        let previous = InPlacePrevious {
            text: predecessor.text().to_owned(),
            start: predecessor.rect(),
            target,
            start_ms: self.now_ms,
            until_ms: self.now_ms.saturating_add(self.config.linger_ms),
        };
        let frame = previous.frame(self.now_ms, self.config.previous_alpha);
        self.in_place_previous = Some(previous);
        match frame {
            Some((block, alpha)) => content.with_previous(block).with_previous_alpha(alpha),
            None => content,
        }
    }

    fn refresh_in_place(&mut self, actions: &mut Vec<PipelineAction>) {
        if self.in_place_menu {
            self.refresh_menu_panel(actions);
            return;
        }
        let previous_expired = self
            .in_place_previous
            .as_ref()
            .is_some_and(|previous| self.now_ms >= previous.until_ms);
        if previous_expired {
            self.in_place_previous = None;
        }
        let blocks: Vec<InPlaceBlock> = self
            .in_place
            .iter()
            .filter_map(|state| {
                let text = state.translation.as_ref()?;
                InPlaceBlock::new(text.clone(), state.rect).ok()
            })
            .collect::<Vec<_>>();
        let blocks = merge_overlapping_in_place_blocks(blocks);
        let content = if blocks.is_empty() {
            None
        } else {
            Some(InPlaceContent::new(blocks))
        };
        let Some(content) = content else {
            if self.last_in_place.is_some()
                && self.in_place_pending.is_empty()
                && self.in_place_queue.is_empty()
            {
                self.defer_in_place_hide(self.now_ms, actions);
            }
            return;
        };
        let active_previous = self.in_place_previous.clone();
        if let Some(previous) = active_previous {
            if let Some((block, alpha)) = previous.frame(self.now_ms, self.config.previous_alpha) {
                let current_matches = self.last_in_place.as_ref().is_some_and(|last| {
                    in_place_texts_match(&content, last) && in_place_content_settled(&content, last)
                });
                // Keep the card that was shown when the transition began; a
                // jittering OCR box must not resize the current card mid-slide.
                let base = self
                    .last_in_place
                    .as_ref()
                    .map(|last| last.blocks().to_vec())
                    .unwrap_or_else(|| content.blocks().to_vec());
                let frame = InPlaceContent::new(base)
                    .with_previous(block)
                    .with_previous_alpha(alpha);
                let frame_changed = self.last_in_place.as_ref().is_none_or(|last| {
                    last.blocks() != frame.blocks()
                        || last.previous() != frame.previous()
                        || last.previous_alpha() != frame.previous_alpha()
                });
                if frame_changed {
                    self.last_in_place = Some(frame.clone());
                    actions.push(PipelineAction::ShowInPlace(frame));
                }
                if current_matches {
                    self.in_place_next = None;
                    self.in_place_show_deadline = None;
                    return;
                }
                self.in_place_next = Some(content.clone());
                self.in_place_show_deadline = None;
                if self.now_ms < previous.start_ms.saturating_add(IN_PLACE_TRANSITION_MS) {
                    return;
                }
            } else {
                self.in_place_previous = None;
            }
        }
        if let Some(previous) = &self.last_in_place {
            // Detection boxes jitter by a few pixels every frame. Redrawing
            // for that alone makes the cards visibly crawl and resize.
            if in_place_texts_match(&content, previous)
                && in_place_content_settled(&content, previous)
                && !previous_expired
            {
                self.last_in_place = Some(content);
                self.in_place_next = None;
                self.in_place_show_deadline = None;
                return;
            }
        }
        let content = self.hold_in_place_size(content);
        if let Some(previous) = &self.last_in_place {
            if in_place_content_settled(&content, previous) && !previous_expired {
                self.last_in_place = Some(content);
                self.in_place_next = None;
                self.in_place_show_deadline = None;
                return;
            }
            if let Some(shown) = self.in_place_visible_since_ms {
                let ready_at = shown.saturating_add(self.config.min_visible_ms);
                if self.now_ms < ready_at {
                    self.in_place_next = Some(content);
                    self.in_place_show_deadline = Some(ready_at);
                    return;
                }
            }
        }
        self.emit_in_place(content, actions);
    }

    /// A one-card dialogue keeps the largest footprint for one visible period.
    /// If the next line arrives sooner, it inherits that footprint; after a
    /// pause the next line starts from its own box again.
    fn hold_in_place_size(&mut self, content: InPlaceContent) -> InPlaceContent {
        if content.len() != 1 {
            self.in_place_size_hold = None;
            self.in_place_previous = None;
            return content;
        }
        let block = &content.blocks()[0];
        let rect = block.rect();
        let held = match self.in_place_size_hold {
            Some(hold) if self.now_ms <= hold.until_ms && rects_overlap(hold.rect, rect) => {
                union_rect(hold.rect, rect)
            }
            _ => rect,
        };
        let until_ms = self.now_ms.saturating_add(self.config.min_visible_ms);
        self.in_place_size_hold = Some(InPlaceSizeHold {
            rect: held,
            until_ms,
        });
        if held == rect {
            return content;
        }
        let text = block.text().to_owned();
        InPlaceContent::new(vec![
            InPlaceBlock::new(text, held).expect("an existing card text remains valid"),
        ])
    }

    fn clear_in_place(&mut self, actions: &mut Vec<PipelineAction>) {
        for id in self.in_place_pending.keys() {
            actions.push(PipelineAction::CancelTranslation {
                seq: *id,
                revision: 0,
            });
        }
        self.in_place.clear();
        self.in_place_queue.clear();
        self.in_place_pending.clear();
        self.in_place_next = None;
        self.in_place_hide_deadline = None;
        self.in_place_show_deadline = None;
        self.in_place_visible_since_ms = None;
        self.in_place_size_hold = None;
        self.in_place_previous = None;
        self.in_place_menu = false;
        let had_card = self.last_in_place.take().is_some();
        let had_menu = self.last_menu.take().is_some();
        if had_card || had_menu {
            actions.push(PipelineAction::Hide);
        }
    }

    fn handle_no_text(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        self.idle.note_ocr_text(now_ms, None);
        if self.config.overlay_mode == OverlayMode::InPlace {
            self.defer_in_place_hide(now_ms, actions);
            self.update_state();
            return;
        }
        self.clear_in_place(actions);
        // A line that never survived its settle window is an OCR false
        // positive, not part of the dialogue history.
        let dropped = self.discard_provisional_tail();
        if dropped > 0 {
            self.diagnostics.transient_lines_dropped += dropped as u64;
            self.diagnostics.last_skip_reason = Some("provisional");
        }
        // Repeated NoText results (the game keeps animating behind an empty
        // subtitle area) must not restart the linger timer forever. Arm it
        // once per absence, then let the tick hide the panel.
        let first_absence = self.linger_deadline.is_none() && !self.linger_expired;
        self.source_present = false;
        self.update_state();
        if self.lines.is_empty() {
            self.linger_deadline = None;
            self.refresh_panel(actions);
            return;
        }
        if self.config.linger_ms == 0 {
            if self.has_pending_lines() {
                self.linger_expired = true;
            } else {
                self.clear_dialogue(actions);
                self.update_state();
            }
            return;
        }
        if first_absence {
            self.linger_deadline = Some(now_ms.saturating_add(self.config.linger_ms));
        }
        self.refresh_panel(actions);
    }

    fn on_tick(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        self.now_ms = now_ms;
        if !self.started || self.paused || self.state == PipelineState::Idle {
            return;
        }
        if matches!(self.state, PipelineState::Error { .. }) {
            self.update_state();
        }

        let was_locked = self.idle.is_locked();
        let lock_age_before = self.idle.lock_age_ms(now_ms);
        let interval_before = self.idle.ocr_probe_interval_ms();
        self.idle.tick(now_ms);
        if was_locked && !self.idle.is_locked() {
            self.record_idle_exit(lock_age_before);
            self.gate.reset();
            self.first_frame_after_reset = true;
        }
        if self.idle.ocr_probe_interval_ms() != interval_before {
            self.diagnostics.cadence_transitions += 1;
        }

        let due: Vec<u64> = self
            .lines
            .iter()
            .filter(|line| {
                line.settle_deadline
                    .is_some_and(|deadline| now_ms >= deadline)
            })
            .map(|line| line.seq)
            .collect();
        for seq in due {
            let mut confirmed_now = false;
            if let Some(line) = self.line_mut(seq) {
                line.settle_deadline = None;
                line.stable = true;
                if !line.confirmed {
                    line.confirmed = true;
                    confirmed_now = true;
                }
            }
            if confirmed_now {
                self.diagnostics.lines_recognized += 1;
            }
            self.enqueue_display(seq, now_ms, actions);
            self.request_translation(seq, now_ms, actions);
        }

        self.pump_display(now_ms, actions);
        self.pump_translations(now_ms, actions);
        self.expire_stalled_translations(now_ms, actions);

        if let Some(deadline) = self.linger_deadline
            && now_ms >= deadline
        {
            self.linger_deadline = None;
            if self.has_pending_lines() {
                self.linger_expired = true;
            } else {
                self.clear_dialogue(actions);
            }
        }

        let in_place_due = self
            .in_place_show_deadline
            .is_some_and(|deadline| now_ms >= deadline)
            || (self.in_place_next.is_some()
                && self.in_place_previous.as_ref().is_some_and(|previous| {
                    now_ms >= previous.start_ms.saturating_add(IN_PLACE_TRANSITION_MS)
                }))
            || self
                .in_place_previous
                .as_ref()
                .is_some_and(|previous| now_ms >= previous.until_ms);
        if in_place_due {
            self.in_place_show_deadline = None;
            self.refresh_in_place(actions);
        }

        if let Some(deadline) = self.in_place_hide_deadline
            && now_ms >= deadline
        {
            self.clear_in_place(actions);
        }

        self.update_state();
        self.refresh_panel(actions);
    }

    /// Abandons requests that outlived the watchdog, freeing their slots and
    /// letting the queued lines translate. Late results become late_results.
    fn expire_stalled_translations(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        let mut timed_out = false;
        let stalled_in_place: Vec<u64> = self
            .in_place_pending
            .iter()
            .filter(|(_, pending)| {
                now_ms.saturating_sub(pending.started_ms) >= TRANSLATION_WATCHDOG_MS
            })
            .map(|(id, _)| *id)
            .collect();
        for id in stalled_in_place {
            if self.in_place_pending.remove(&id).is_none() {
                continue;
            }
            self.diagnostics.translation_errors += 1;
            self.diagnostics.translation_timeouts += 1;
            self.in_place.retain(|block| block.id != id);
            actions.push(PipelineAction::CancelTranslation {
                seq: id,
                revision: 0,
            });
            timed_out = true;
        }

        let stalled_panel: Vec<(u64, u64)> = self
            .pending_requests
            .iter()
            .filter(|(_, pending)| {
                now_ms.saturating_sub(pending.started_ms) >= TRANSLATION_WATCHDOG_MS
            })
            .map(|(&(seq, revision), _)| (seq, revision))
            .collect();
        for (seq, revision) in stalled_panel {
            if self.pending_requests.remove(&(seq, revision)).is_none() {
                continue;
            }
            self.diagnostics.translation_errors += 1;
            self.diagnostics.translation_timeouts += 1;
            actions.push(PipelineAction::CancelTranslation { seq, revision });
            self.mark_line_failed(seq, revision, &TranslationError::Timeout, now_ms, actions);
            timed_out = true;
        }

        if timed_out {
            self.pump_in_place(now_ms, actions);
            self.pump_translations(now_ms, actions);
            self.refresh_in_place(actions);
        }
    }

    fn enqueue_display(&mut self, seq: u64, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        self.pump_display(now_ms, actions);
        if self.visible.contains(&seq) || self.display_queue.contains(&seq) {
            return;
        }
        if !self
            .line(seq)
            .is_some_and(|line| !line.displayed && line.stable && line.state == LineState::Pending)
        {
            return;
        }
        if self.display_queue.len() >= self.config.max_pending_lines
            && let Some(dropped) = self.display_queue.pop_front()
        {
            let revision = self.line(dropped).map(|line| line.revision).unwrap_or(0);
            self.cancel_request(dropped, revision, 0, actions);
            self.remove_line(dropped);
            self.diagnostics.display_drops += 1;
            actions.push(PipelineAction::Status(StatusEvent::Error {
                stage: Stage::Pipeline,
                message: format!(
                    "display queue overflow: dropped the oldest unseen line ({dropped})"
                ),
            }));
        }
        self.display_queue.push_back(seq);
        self.diagnostics.display_queue_depth = self.display_queue.len();
    }

    fn pump_display(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        let capacity = self.config.history_slots as usize + 1;
        let mut changed = false;
        loop {
            if self.display_queue.is_empty() {
                break;
            }
            if self.visible.len() < capacity {
                if self.current_holds_display(now_ms) {
                    break;
                }
                let Some(seq) = self.display_queue.pop_front() else {
                    break;
                };
                let Some(line) = self.line(seq) else {
                    continue;
                };
                if line.displayed {
                    continue;
                }
                let wait = now_ms.saturating_sub(line.first_seen_ms);
                if let Some(line) = self.line_mut(seq) {
                    line.visible_since_ms = Some(now_ms);
                    line.displayed = true;
                }
                self.visible.push_back(seq);
                self.diagnostics.display_wait_ms = wait;
                self.diagnostics.lines_displayed += 1;
                if let Some(entry) = self.line(seq).map(history_entry_for) {
                    actions.push(PipelineAction::History(HistoryEvent::Displayed {
                        seq,
                        entry,
                    }));
                }
                changed = true;
                continue;
            }
            let Some(&oldest) = self.visible.front() else {
                break;
            };
            let can_evict = self.line(oldest).is_some_and(|line| {
                let ready = line.state != LineState::Pending;
                let timed = self.config.advance_mode == AdvanceMode::Manual
                    || line_visible_since(line).is_some_and(|since| {
                        now_ms.saturating_sub(since) >= self.config.min_visible_ms
                    });
                ready && timed
            });
            if !can_evict {
                break;
            }
            self.visible.pop_front();
            self.remove_line(oldest);
            changed = true;
        }
        self.diagnostics.display_queue_depth = self.display_queue.len();
        if changed {
            self.refresh_panel(actions);
        }
    }

    /// In auto mode the current slot is held until its line has a translation
    /// (or has failed) and the translation has been visible for the configured
    /// minimum. Queued lines wait instead of demoting it while it is still
    /// pending or too fresh.
    fn current_holds_display(&self, now_ms: u64) -> bool {
        if self.config.advance_mode == AdvanceMode::Manual || self.config.min_visible_ms == 0 {
            return false;
        }
        let Some(&current) = self.visible.back() else {
            return false;
        };
        self.line(current).is_some_and(|line| {
            if line.state == LineState::Pending {
                return true;
            }
            line_visible_since(line)
                .is_some_and(|since| now_ms.saturating_sub(since) < self.config.min_visible_ms)
        })
    }

    fn request_translation(&mut self, seq: u64, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        let Some((revision, language)) = self
            .line(seq)
            .filter(|line| line.stable && line.state == LineState::Pending)
            .map(|line| (line.revision, line.language))
        else {
            return;
        };
        if self.translation_queue.contains(&(seq, revision)) {
            return;
        }
        let Some(source_text) = self.line(seq).map(|line| line.source.clone()) else {
            return;
        };
        let context = match self.context_for(seq) {
            Ok(context) => context,
            Err(error) => {
                self.mark_line_failed(seq, revision, &error, now_ms, actions);
                return;
            }
        };
        let request = match TranslationRequest::new(source_text.clone(), context, self.generation) {
            Ok(request) => request,
            Err(error) => {
                self.mark_line_failed(seq, revision, &error, now_ms, actions);
                return;
            }
        };
        let keys = self.build_keys(&request, language);
        let disk_hits_before = self.cache.disk_hits();
        let fuzzy_hits_before = self.cache.fuzzy_hits();
        if let Some(cached) = self
            .cache
            .lookup_chain(&keys)
            .map(|(_, text)| text.to_owned())
        {
            if self.cache.disk_hits() > disk_hits_before {
                self.diagnostics.disk_cache_hits += 1;
            }
            self.diagnostics.cache_hits += 1;
            self.record_fuzzy_hit(fuzzy_hits_before);
            self.fill_line(
                seq,
                revision,
                decode_html_entities(&cached),
                now_ms,
                actions,
            );
            return;
        }
        self.translation_queue.push_back((seq, revision));
        self.pump_translations(now_ms, actions);
    }

    /// Builds one cache key per engine of the chain, aligned with the
    /// configured order: instruction-capable engines hash the prompt, plain
    /// text engines key on the text and pair only.
    fn build_keys(&self, request: &TranslationRequest, language: Language) -> Box<[CacheKey]> {
        self.config
            .engines
            .iter()
            .map(|slot| self.engine_key(slot, request, language))
            .collect()
    }

    fn engine_key(
        &self,
        slot: &EngineSlot,
        request: &TranslationRequest,
        language: Language,
    ) -> CacheKey {
        match slot.kind {
            EngineKind::OpenAi | EngineKind::Ollama | EngineKind::GigaChat => cache_key(
                request,
                language,
                slot.kind,
                &slot.identity,
                &slot.model,
                &self.prompt,
            ),
            EngineKind::Bergamot => {
                let target = request.context().target_language();
                let pair = format!("{}-{}", language.as_str(), target);
                let packages = self
                    .config
                    .bergamot_packages
                    .iter()
                    .find(|(key, _)| *key == pair)
                    .map(|(_, ids)| ids.as_slice());
                let identity = match packages {
                    Some(ids) if !ids.is_empty() => format!(
                        "bergamot:{}-{}:{}",
                        language.as_str(),
                        target,
                        ids.join("+")
                    ),
                    _ => format!("bergamot:{}-{}:missing", language.as_str(), target),
                };
                plain_cache_key(request, language, slot.kind, &identity)
            }
            EngineKind::Deepl | EngineKind::Google => {
                plain_cache_key(request, language, slot.kind, &slot.identity)
            }
        }
    }

    /// Copies the fuzzy-hit delta into the diagnostics after a served lookup.
    /// Misses are counted only where a miss dispatches to the provider
    /// (`pump_translations`): a miss here is immediately retried there, so
    /// counting both would double the counter.
    fn record_fuzzy_hit(&mut self, fuzzy_hits_before: u64) {
        if self.cache.fuzzy_hits() > fuzzy_hits_before {
            self.diagnostics.fuzzy_cache_hits += 1;
            self.diagnostics.last_fuzzy_similarity = self.cache.last_fuzzy_similarity();
        }
    }

    fn pump_translations(&mut self, now_ms: u64, actions: &mut Vec<PipelineAction>) {
        while self.pending_requests.len() < self.config.max_in_flight.max(1) {
            let Some((seq, revision)) = self.translation_queue.pop_front() else {
                break;
            };
            let Some((source_text, language)) = self
                .line(seq)
                .filter(|line| {
                    line.revision == revision && line.stable && line.state == LineState::Pending
                })
                .map(|line| (line.source.clone(), line.language))
            else {
                continue;
            };
            let context = match self.context_for(seq) {
                Ok(context) => context,
                Err(error) => {
                    self.mark_line_failed(seq, revision, &error, now_ms, actions);
                    continue;
                }
            };
            let context_pairs = context
                .previous_lines()
                .iter()
                .map(|line| (line.source().to_owned(), line.translation().to_owned()))
                .collect();
            let request =
                match TranslationRequest::new(source_text.clone(), context, self.generation) {
                    Ok(request) => request,
                    Err(error) => {
                        self.mark_line_failed(seq, revision, &error, now_ms, actions);
                        continue;
                    }
                };
            let keys = self.build_keys(&request, language);
            let disk_hits_before = self.cache.disk_hits();
            let fuzzy_hits_before = self.cache.fuzzy_hits();
            let fuzzy_misses_before = self.cache.fuzzy_misses();
            if let Some(cached) = self
                .cache
                .lookup_chain(&keys)
                .map(|(_, text)| text.to_owned())
            {
                if self.cache.disk_hits() > disk_hits_before {
                    self.diagnostics.disk_cache_hits += 1;
                }
                self.diagnostics.cache_hits += 1;
                self.record_fuzzy_hit(fuzzy_hits_before);
                self.fill_line(
                    seq,
                    revision,
                    decode_html_entities(&cached),
                    now_ms,
                    actions,
                );
                continue;
            }
            if self.cache.fuzzy_misses() > fuzzy_misses_before {
                self.diagnostics.fuzzy_cache_misses += 1;
            }
            self.diagnostics.translation_requests += 1;
            self.pending_requests.insert(
                (seq, revision),
                PendingRequest {
                    started_ms: now_ms,
                    keys,
                    source_text: source_text.clone(),
                    context_pairs,
                    raw_partial: String::new(),
                },
            );
            let tag = TranslationTag {
                generation: self.generation,
                seq,
                revision,
            };
            self.state = PipelineState::Translating;
            actions.push(PipelineAction::Status(StatusEvent::Translating {
                chars: source_text.chars().count(),
                generation: self.generation,
            }));
            actions.push(PipelineAction::Translate {
                request: Box::new(request),
                keys: self
                    .pending_requests
                    .get(&(seq, revision))
                    .map(|pending| pending.keys.clone())
                    .unwrap_or_default(),
                tag,
            });
        }
        self.diagnostics.translation_in_flight = self.pending_requests.len();
        self.diagnostics.translation_queued = self.translation_queue.len();
    }

    /// The cache key of the serving engine, looked up by kind in the chain.
    /// A kind outside the chain (or a failed chain) leaves nothing to store.
    fn serving_key(&self, keys: &[CacheKey], engine: Option<EngineKind>) -> Option<CacheKey> {
        let engine = engine?;
        self.config
            .engines
            .iter()
            .position(|slot| slot.kind == engine)
            .and_then(|index| keys.get(index))
            .cloned()
    }

    /// Records served-engine and fallback counters for one finished slot.
    fn record_engine_diagnostics(&mut self, outcome: &EngineOutcome) {
        if let Some(engine) = outcome.engine {
            *self.diagnostics.served_by.entry(engine).or_insert(0) += 1;
            if self
                .config
                .engines
                .first()
                .is_some_and(|primary| primary.kind != engine)
            {
                self.diagnostics.fallback_served += 1;
            }
        }
        self.diagnostics.fallback_attempts += u64::from(outcome.fallbacks);
        for failure in &outcome.failures {
            *self
                .diagnostics
                .engine_failures
                .entry(failure.engine)
                .or_insert(0) += 1;
            self.diagnostics
                .last_engine_failure
                .insert(failure.engine, failure.reason.clone());
        }
    }

    fn context_for(&self, seq: u64) -> Result<TranslationContext, TranslationError> {
        let mut previous: Vec<ContextLine> = self
            .context
            .iter()
            .filter(|(line_seq, _)| *line_seq < seq)
            .map(|(_, line)| line.clone())
            .collect();
        if previous.len() > self.config.context_lines {
            let excess = previous.len() - self.config.context_lines;
            previous.drain(..excess);
        }
        TranslationContext::new(
            previous,
            self.config.game_notes.clone(),
            self.config.target_language.clone(),
        )
    }

    fn on_translation_delta(
        &mut self,
        now_ms: u64,
        tag: TranslationTag,
        text: String,
        elapsed_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        if tag.generation != self.generation || self.config.overlay_mode == OverlayMode::InPlace {
            return;
        }
        let Some((revision, state)) = self.line(tag.seq).map(|line| (line.revision, line.state))
        else {
            return;
        };
        if revision != tag.revision || state != LineState::Pending {
            return;
        }
        let (first_delta, visible) = {
            let Some(pending) = self.pending_requests.get_mut(&(tag.seq, tag.revision)) else {
                return;
            };
            let first_delta = pending.raw_partial.is_empty();
            pending.raw_partial.push_str(&text);
            let visible = strip_leading_context_echo(
                &pending.raw_partial,
                &pending.source_text,
                &pending.context_pairs,
                true,
            );
            (first_delta, visible)
        };
        let filtered = if visible.is_empty() {
            None
        } else {
            filter_rendered_lines(&visible)
        };
        if let Some(line) = self.line_mut(tag.seq) {
            line.partial = filtered;
        }
        self.diagnostics.translation_partial_updates += 1;
        if self.diagnostics.translation_ttft_ms.is_none() {
            self.diagnostics.translation_ttft_ms = Some(elapsed_ms);
        }
        if first_delta {
            self.diagnostics.translation_ttft_samples += 1;
            self.diagnostics.translation_ttft_total_ms = self
                .diagnostics
                .translation_ttft_total_ms
                .saturating_add(elapsed_ms);
        }
        if self.diagnostics.translation_partial_updates == 1
            || now_ms.saturating_sub(self.last_partial_refresh_ms) >= 50
        {
            self.last_partial_refresh_ms = now_ms;
            self.refresh_panel(actions);
        }
    }

    fn on_translation_result(
        &mut self,
        now_ms: u64,
        tag: TranslationTag,
        result: Result<String, TranslationError>,
        duration_ms: u64,
        outcome: EngineOutcome,
        actions: &mut Vec<PipelineAction>,
    ) {
        self.record_engine_diagnostics(&outcome);
        let engine = outcome.engine;
        if self.config.overlay_mode == OverlayMode::InPlace
            && self.in_place_pending.contains_key(&tag.seq)
        {
            if tag.generation == self.generation {
                self.on_in_place_result(tag, result, duration_ms, engine, actions);
            } else {
                self.diagnostics.late_results += 1;
            }
            return;
        }
        let pending = self.pending_requests.remove(&(tag.seq, tag.revision));
        if pending.is_none() || tag.generation != self.generation {
            self.diagnostics.late_results += 1;
            self.pump_translations(now_ms, actions);
            self.update_state();
            return;
        }
        self.diagnostics.last_translation_ms = Some(duration_ms);
        self.diagnostics.translation_total_ms = self
            .diagnostics
            .translation_total_ms
            .saturating_add(duration_ms);

        match result {
            Ok(text) => {
                let text = match pending.as_ref() {
                    Some(pending) => strip_leading_context_echo(
                        &text,
                        &pending.source_text,
                        &pending.context_pairs,
                        false,
                    ),
                    None => text,
                };
                if text.is_empty() {
                    self.diagnostics.context_echo_dropped += 1;
                    let matches = self
                        .line(tag.seq)
                        .is_some_and(|line| line.revision == tag.revision);
                    if matches {
                        self.remove_line(tag.seq);
                        self.update_state();
                        self.refresh_panel(actions);
                    } else {
                        self.diagnostics.late_results += 1;
                    }
                } else {
                    if let Some(pending) = pending
                        && let Some(key) = self.serving_key(&pending.keys, engine)
                    {
                        self.cache.store(key, text.clone());
                    }
                    let matches = self
                        .line(tag.seq)
                        .is_some_and(|line| line.revision == tag.revision);
                    if matches {
                        self.fill_line(tag.seq, tag.revision, text, now_ms, actions);
                    } else {
                        self.diagnostics.late_results += 1;
                        if self.line(tag.seq).is_none() {
                            actions.push(PipelineAction::History(HistoryEvent::Translated {
                                seq: tag.seq,
                                translation: text,
                            }));
                        }
                    }
                }
            }
            Err(error) => {
                self.diagnostics.translation_errors += 1;
                let matches = self
                    .line(tag.seq)
                    .is_some_and(|line| line.revision == tag.revision);
                if matches {
                    if self
                        .line(tag.seq)
                        .is_some_and(|line| line.partial.is_some())
                    {
                        self.diagnostics.translation_stream_failures += 1;
                    }
                    self.mark_line_failed(tag.seq, tag.revision, &error, now_ms, actions);
                } else {
                    self.diagnostics.late_results += 1;
                    if self.line(tag.seq).is_none() {
                        actions.push(PipelineAction::History(HistoryEvent::Failed {
                            seq: tag.seq,
                        }));
                    }
                }
                actions.push(PipelineAction::Status(StatusEvent::Error {
                    stage: Stage::Translation,
                    message: error.to_string(),
                }));
            }
        }

        self.pump_translations(now_ms, actions);
        self.pump_display(now_ms, actions);
        if !self.source_present && self.linger_expired && !self.has_pending_lines() {
            if self.config.linger_ms == 0 {
                self.clear_dialogue(actions);
            } else {
                self.linger_deadline = Some(now_ms.saturating_add(self.config.linger_ms));
                self.linger_expired = false;
            }
        }
        self.update_state();
        self.refresh_panel(actions);
    }

    fn fill_line(
        &mut self,
        seq: u64,
        revision: u64,
        text: String,
        now_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        let filtered = {
            let Some(line) = self.line(seq) else {
                return;
            };
            if line.revision != revision || line.state == LineState::Ready {
                return;
            }
            filter_rendered_lines(&text)
        };
        let Some(text) = filtered else {
            self.remove_line(seq);
            self.update_state();
            self.refresh_panel(actions);
            return;
        };
        let Some(line) = self.line_mut(seq) else {
            return;
        };
        let source = line.source.clone();
        line.state = LineState::Ready;
        line.translation = Some(text.clone());
        line.partial = None;
        line.error = None;
        line.ready_since_ms = Some(now_ms);
        self.diagnostics.lines_translated += 1;
        actions.push(PipelineAction::History(HistoryEvent::Translated {
            seq,
            translation: text.clone(),
        }));
        if let Ok(context_line) = ContextLine::new(source, text) {
            self.context.retain(|(line_seq, _)| *line_seq != seq);
            let position = self
                .context
                .partition_point(|(line_seq, _)| *line_seq < seq);
            self.context.insert(position, (seq, context_line));
            while self.context.len() > self.config.context_lines {
                self.context.remove(0);
            }
        }
        self.refresh_panel(actions);
    }

    fn mark_line_failed(
        &mut self,
        seq: u64,
        revision: u64,
        error: &TranslationError,
        now_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        let Some(line) = self.line_mut(seq) else {
            return;
        };
        if line.revision != revision {
            return;
        }
        line.state = LineState::Failed;
        line.error = Some(error.to_string());
        line.translation = None;
        line.ready_since_ms = Some(now_ms);
        actions.push(PipelineAction::History(HistoryEvent::Failed { seq }));
        self.refresh_panel(actions);
    }

    fn cancel_request(
        &mut self,
        seq: u64,
        revision: u64,
        now_ms: u64,
        actions: &mut Vec<PipelineAction>,
    ) {
        self.translation_queue
            .retain(|&(queued_seq, queued_revision)| {
                !(queued_seq == seq && queued_revision == revision)
            });
        if self.pending_requests.remove(&(seq, revision)).is_some() {
            self.diagnostics.requests_cancelled += 1;
            actions.push(PipelineAction::CancelTranslation { seq, revision });
            self.pump_translations(now_ms, actions);
        }
    }

    fn cancel_all(&mut self, actions: &mut Vec<PipelineAction>) {
        let outstanding = self.pending_requests.len() + self.translation_queue.len();
        if outstanding > 0 {
            self.diagnostics.requests_cancelled += outstanding as u64;
            actions.push(PipelineAction::CancelAllTranslations);
        }
        self.pending_requests.clear();
        self.translation_queue.clear();
        self.diagnostics.translation_in_flight = 0;
        self.diagnostics.translation_queued = 0;
    }

    fn clear_dialogue(&mut self, actions: &mut Vec<PipelineAction>) {
        tracing::debug!(
            lines = self.lines.len(),
            visible = self.visible.len(),
            "clearing dialogue"
        );
        self.lines.clear();
        self.visible.clear();
        self.display_queue.clear();
        self.translation_queue.clear();
        self.pending_requests.clear();
        self.diagnostics.translation_in_flight = 0;
        self.diagnostics.translation_queued = 0;
        self.diagnostics.display_queue_depth = 0;
        self.source_present = false;
        self.linger_deadline = None;
        self.linger_expired = false;
        self.clear_in_place(actions);
        if self.last_shown.take().is_some() {
            actions.push(PipelineAction::Hide);
        }
    }

    fn pause(&mut self, _now_ms: u64, actions: &mut Vec<PipelineAction>) {
        if !self.started || self.paused {
            return;
        }
        self.paused = true;
        self.generation += 1;
        self.ocr_generation += 1;
        self.ocr_in_flight = false;
        self.ocr_frame = None;
        self.reset_ocr_schedule();
        self.cancel_all(actions);
        self.clear_dialogue(actions);
        self.idle.reset();
        self.diagnostics.idle_lock_active = false;
        self.state = PipelineState::Paused;
        actions.push(PipelineAction::Hide);
        actions.push(PipelineAction::Status(StatusEvent::Paused));
    }

    fn resume(&mut self, _actions: &mut Vec<PipelineAction>) {
        if !self.paused {
            return;
        }
        self.paused = false;
        self.state = PipelineState::Watching;
        self.gate.reset();
        self.ocr_in_flight = false;
        self.ocr_frame = None;
        self.reset_ocr_schedule();
        self.ocr_generation += 1;
        self.generation += 1;
        self.idle.reset();
    }

    fn source_ended(&mut self, actions: &mut Vec<PipelineAction>) {
        self.generation += 1;
        self.ocr_generation += 1;
        self.ocr_in_flight = false;
        self.ocr_frame = None;
        self.reset_ocr_schedule();
        self.cancel_all(actions);
        self.clear_dialogue(actions);
        self.context.clear();
        self.idle.reset();
        self.diagnostics.idle_lock_active = false;
        self.state = PipelineState::Error {
            stage: Stage::Capture,
            message: "capture stream ended".into(),
        };
        actions.push(PipelineAction::Hide);
        actions.push(PipelineAction::Status(StatusEvent::Error {
            stage: Stage::Capture,
            message: "capture stream ended".into(),
        }));
    }

    fn region_changed(&mut self, actions: &mut Vec<PipelineAction>) {
        self.generation += 1;
        self.ocr_generation += 1;
        self.ocr_in_flight = false;
        self.ocr_frame = None;
        self.reset_ocr_schedule();
        self.cancel_all(actions);
        self.clear_dialogue(actions);
        self.context.clear();
        self.gate.reset();
        self.idle.reset();
        self.diagnostics.idle_lock_active = false;
        self.state = PipelineState::Watching;
        actions.push(PipelineAction::Hide);
    }

    fn settings_changed(&mut self, config: PipelineConfig, actions: &mut Vec<PipelineAction>) {
        // Context changes are separated by the cache key. The entries are kept
        // so switching back to a previous profile can reuse them; the journal
        // has its own LRU bounds. The dialogue session itself still resets.
        self.config = config;
        self.filters = compile_custom_filters(&self.config.filter_patterns);
        self.prompt = PromptBuilder::new(
            self.config.context_lines,
            self.config.min_context_chars,
            self.config.translation_style,
        );
        self.idle = IdleController::new(self.config.idle.clone());
        self.diagnostics.idle_lock_active = false;
        self.region_changed(actions);
    }

    fn shutdown(&mut self, actions: &mut Vec<PipelineAction>) {
        self.cache.flush();
        self.generation += 1;
        self.ocr_generation += 1;
        self.ocr_in_flight = false;
        self.ocr_frame = None;
        self.reset_ocr_schedule();
        self.cancel_all(actions);
        self.clear_dialogue(actions);
        self.context.clear();
        self.in_place.clear();
        self.in_place_queue.clear();
        self.in_place_pending.clear();
        self.last_in_place = None;
        self.in_place_next = None;
        self.in_place_hide_deadline = None;
        self.in_place_show_deadline = None;
        self.in_place_visible_since_ms = None;
        self.in_place_size_hold = None;
        self.in_place_previous = None;
        self.in_place_menu = false;
        self.last_menu = None;
        self.idle.reset();
        self.diagnostics.idle_lock_active = false;
        self.state = PipelineState::Idle;
        self.started = false;
        self.paused = false;
        actions.push(PipelineAction::Hide);
        actions.push(PipelineAction::DestroyOverlay);
        actions.push(PipelineAction::Status(StatusEvent::Idle));
    }

    fn update_state(&mut self) {
        if !self.started {
            self.state = PipelineState::Idle;
            return;
        }
        if self.paused {
            self.state = PipelineState::Paused;
            return;
        }
        if matches!(self.state, PipelineState::Error { .. }) {
            return;
        }
        if self.config.overlay_mode == OverlayMode::InPlace {
            self.state = if !self.in_place_pending.is_empty() || !self.in_place_queue.is_empty() {
                PipelineState::Translating
            } else if !self.in_place.is_empty() {
                PipelineState::Showing
            } else {
                PipelineState::Watching
            };
            return;
        }
        if self.lines.iter().any(|line| line.settle_deadline.is_some()) {
            self.state = PipelineState::Settling;
        } else if !self.pending_requests.is_empty() || !self.translation_queue.is_empty() {
            self.state = PipelineState::Translating;
        } else if !self.visible.is_empty() {
            self.state = PipelineState::Showing;
        } else {
            self.state = PipelineState::Watching;
        }
    }

    fn refresh_panel(&mut self, actions: &mut Vec<PipelineAction>) {
        if self.config.overlay_mode == OverlayMode::InPlace {
            self.refresh_in_place(actions);
            return;
        }
        let panel = self.panel_content();
        match (&panel, &self.last_shown) {
            (None, None) => {}
            (None, Some(_)) => {
                self.last_shown = None;
                actions.push(PipelineAction::Hide);
            }
            (Some(panel), Some(previous)) if panel == previous => {}
            (Some(panel), _) => {
                self.last_shown = Some(panel.clone());
                actions.push(PipelineAction::ShowPanel(panel.clone()));
            }
        }
    }

    fn panel_content(&self) -> Option<PanelContent> {
        let mut entries = Vec::with_capacity(self.visible.len());
        let mut renderable = false;
        let newest = self
            .visible
            .iter()
            .rev()
            .copied()
            .find(|seq| self.line(*seq).is_some_and(|line| line.displayed));
        for &seq in &self.visible {
            let Some(line) = self.line(seq) else {
                continue;
            };
            if !line.displayed {
                continue;
            }
            let is_current = newest == Some(seq);
            let entry = match line.state {
                LineState::Ready => {
                    renderable = true;
                    let text = line.translation.clone().unwrap_or_default();
                    if is_current {
                        PanelEntry::current(text)
                    } else {
                        PanelEntry::previous(text)
                    }
                }
                LineState::Failed => {
                    renderable = true;
                    if let Some(partial) = line
                        .partial
                        .as_deref()
                        .map(visible_partial_translation)
                        .filter(|text| !text.is_empty())
                    {
                        PanelEntry::provisional(partial)
                    } else {
                        let text = "⚠".to_owned();
                        if is_current {
                            PanelEntry::current(text)
                        } else {
                            PanelEntry::previous(text)
                        }
                    }
                }
                LineState::Pending => {
                    if let Some(partial) = line
                        .partial
                        .as_deref()
                        .map(visible_partial_translation)
                        .filter(|text| !text.is_empty())
                    {
                        renderable = true;
                        PanelEntry::provisional(partial)
                    } else {
                        if self.config.placeholder != PlaceholderMode::None {
                            renderable = true;
                        }
                        PanelEntry::pending(line.source.clone())
                    }
                }
            };
            entries.push(entry);
        }
        if entries.is_empty() || !renderable {
            return None;
        }
        let entries = entries
            .into_iter()
            .map(|entry| {
                let text = filter_rendered_lines(entry.text()).unwrap_or_default();
                PanelEntry::new(text, entry.kind(), entry.is_placeholder())
            })
            .collect();
        Some(PanelContent::new(entries))
    }

    fn recent_duplicate(&self, text: &str) -> Option<u64> {
        let incoming = identity_key(text);
        let mut saw_newer = false;
        let mut newer_all_provisional = true;
        for line in self.lines.iter().rev() {
            if identity_key(&line.source) == incoming {
                return (saw_newer && newer_all_provisional).then_some(line.seq);
            }
            saw_newer = true;
            if line.confirmed {
                newer_all_provisional = false;
            }
        }
        None
    }

    fn discard_provisional_tail(&mut self) -> usize {
        let mut dropped = 0;
        loop {
            let seq = match self.lines.back() {
                Some(line) if !line.confirmed => line.seq,
                _ => break,
            };
            self.remove_line(seq);
            dropped += 1;
        }
        dropped
    }

    fn discard_provisional_after(&mut self, seq: u64) -> usize {
        let mut dropped = 0;
        loop {
            let last_seq = match self.lines.back() {
                Some(line) if line.seq != seq && !line.confirmed => line.seq,
                _ => break,
            };
            self.remove_line(last_seq);
            dropped += 1;
        }
        dropped
    }

    fn line(&self, seq: u64) -> Option<&Line> {
        self.lines.iter().find(|line| line.seq == seq)
    }

    fn line_mut(&mut self, seq: u64) -> Option<&mut Line> {
        self.lines.iter_mut().find(|line| line.seq == seq)
    }

    fn has_pending_lines(&self) -> bool {
        self.lines
            .iter()
            .any(|line| line.state == LineState::Pending)
    }

    fn remove_line(&mut self, seq: u64) {
        self.lines.retain(|line| line.seq != seq);
        self.visible.retain(|queued| *queued != seq);
        self.display_queue.retain(|queued| *queued != seq);
    }
}

impl Drop for Pipeline {
    fn drop(&mut self) {
        self.cache.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> PipelineConfig {
        PipelineConfig {
            settle_ms: 0,
            min_text_chars: 0,
            history_slots: 2,
            min_visible_ms: 0,
            linger_ms: 0,
            ..PipelineConfig::default()
        }
    }

    #[test]
    fn ocr_input_contrast_is_opt_in() {
        let mut pipeline = Pipeline::new(config());
        let frame = Frame::new(1, 1, 2, 1, vec![100, 100, 100, 255, 150, 150, 150, 255]).unwrap();

        let raw = pipeline.ocr_input(frame.clone());
        assert_eq!(raw.rgba(), frame.rgba());

        pipeline.config.ocr_enhance_contrast = true;
        let enhanced = pipeline.ocr_input(frame);
        assert_eq!(&enhanced.rgba()[..4], &[0, 0, 0, 255]);
        assert_eq!(&enhanced.rgba()[4..], &[255, 255, 255, 255]);
    }

    #[test]
    fn in_place_previous_frame_interpolates_with_ease_out() {
        let previous = InPlacePrevious {
            text: "Старая".to_owned(),
            start: PixelRect::new(10, 100, 180, 40).unwrap(),
            target: PixelRect::new(10, 52, 180, 40).unwrap(),
            start_ms: 1000,
            until_ms: 5000,
        };

        let (block, alpha) = previous.frame_over(1000, 0.5, 240).unwrap();
        assert_eq!(block.rect(), PixelRect::new(10, 100, 180, 40).unwrap());
        assert_eq!(alpha, 1.0);

        let (block, alpha) = previous.frame_over(1120, 0.5, 240).unwrap();
        assert_eq!(block.rect(), PixelRect::new(10, 58, 180, 40).unwrap());
        assert_eq!(alpha, 0.5625);

        let (block, alpha) = previous.frame_over(1240, 0.5, 240).unwrap();
        assert_eq!(block.rect(), PixelRect::new(10, 52, 180, 40).unwrap());
        assert_eq!(alpha, 0.5);

        let (block, alpha) = previous.frame_over(1300, 0.5, 240).unwrap();
        assert_eq!(block.rect(), PixelRect::new(10, 52, 180, 40).unwrap());
        assert_eq!(alpha, 0.5);

        let (block, alpha) = previous.frame_over(1000, 0.5, 0).unwrap();
        assert_eq!(block.rect(), PixelRect::new(10, 52, 180, 40).unwrap());
        assert_eq!(alpha, 0.5);

        assert!(previous.frame_over(5000, 0.5, 240).is_none());
    }

    fn started() -> Pipeline {
        let mut pipeline = Pipeline::new(config());
        let _ = pipeline.start();
        pipeline
    }

    #[test]
    fn focus_band_covers_one_line_with_margin() {
        let block = OcrBlock::new("line", 0.9, PixelRect::new(10, 100, 180, 20).unwrap()).unwrap();
        assert_eq!(focus_band_from_blocks(&[block], 200), Some((76, 144)));
    }

    #[test]
    fn focus_band_covers_two_lines() {
        let first = OcrBlock::new("one", 0.9, PixelRect::new(10, 100, 180, 20).unwrap()).unwrap();
        let second = OcrBlock::new("two", 0.9, PixelRect::new(10, 130, 180, 20).unwrap()).unwrap();
        assert_eq!(
            focus_band_from_blocks(&[first, second], 200),
            Some((76, 174))
        );
    }

    #[test]
    fn focus_band_is_none_without_blocks_or_in_a_short_region() {
        assert_eq!(focus_band_from_blocks(&[], 200), None);
        let block = OcrBlock::new("line", 0.9, PixelRect::new(10, 20, 180, 20).unwrap()).unwrap();
        assert_eq!(focus_band_from_blocks(&[block], 60), None);
    }

    #[test]
    fn focus_band_clamps_at_the_frame_edge() {
        let block = OcrBlock::new("edge", 0.9, PixelRect::new(10, 180, 180, 20).unwrap()).unwrap();
        assert_eq!(focus_band_from_blocks(&[block], 200), Some((156, 200)));
    }

    fn roi_frame(width: u32, height: u32) -> Frame {
        Frame::new(1, 1, width, height, vec![0; (width * height * 4) as usize]).unwrap()
    }

    #[test]
    fn ocr_roi_grows_upward_from_changed_rows() {
        let frame = roi_frame(100, 300);
        let roi = ocr_roi(&frame, Some((100, 140)), &[(60, 80)]).unwrap();
        assert_eq!(roi, PixelRect::new(0, 36, 100, 104).unwrap());
    }

    #[test]
    fn ocr_roi_grows_downward_from_changed_rows() {
        let frame = roi_frame(100, 300);
        let roi = ocr_roi(&frame, Some((100, 140)), &[(160, 180)]).unwrap();
        assert_eq!(roi, PixelRect::new(0, 100, 100, 104).unwrap());
    }

    #[test]
    fn ocr_roi_covers_both_bands_when_text_moves() {
        let frame = roi_frame(100, 300);
        let roi = ocr_roi(&frame, Some((100, 140)), &[(200, 220)]).unwrap();
        assert_eq!(roi, PixelRect::new(0, 100, 100, 144).unwrap());
    }

    #[test]
    fn ocr_roi_expands_short_regions_to_the_minimum_height() {
        let frame = roi_frame(100, 300);
        let roi = ocr_roi(&frame, Some((100, 110)), &[]).unwrap();
        assert_eq!(roi, PixelRect::new(0, 81, 100, 48).unwrap());
    }

    #[test]
    fn ocr_roi_clamps_to_the_frame_edge() {
        let frame = roi_frame(100, 300);
        let top = ocr_roi(&frame, None, &[(10, 20)]).unwrap();
        assert_eq!(top, PixelRect::new(0, 0, 100, 48).unwrap());
        let bottom = ocr_roi(&frame, None, &[(290, 300)]).unwrap();
        assert_eq!(bottom, PixelRect::new(0, 252, 100, 48).unwrap());
    }

    #[test]
    fn ocr_roi_rejects_regions_over_the_height_cap() {
        let frame = roi_frame(100, 100);
        assert_eq!(ocr_roi(&frame, None, &[(0, 40)]), None);
        assert_eq!(ocr_roi(&frame, Some((10, 30)), &[(60, 80)]), None);
    }

    #[test]
    fn ocr_roi_requires_evidence() {
        let frame = roi_frame(100, 300);
        assert_eq!(ocr_roi(&frame, None, &[]), None);
    }

    fn pipeline_with_band() -> Pipeline {
        let mut pipeline = started();
        pipeline.first_frame_after_reset = false;
        pipeline.last_full_scan_ms = Some(0);
        pipeline.focus_band = Some((100, 140));
        pipeline.changed_rows.clear();
        pipeline
    }

    fn run_ocr_frame(actions: &[PipelineAction]) -> &Frame {
        actions
            .iter()
            .rev()
            .find_map(|action| match action {
                PipelineAction::RunOcr { frame, .. } => Some(frame),
                _ => None,
            })
            .expect("an OCR dispatch")
    }

    fn text_outcome(blocks: Vec<OcrBlock>) -> OcrOutcome {
        OcrOutcome::Text {
            text: "Hello there".to_owned(),
            confidence: 0.9,
            language: Language::En,
            blocks,
        }
    }

    #[test]
    fn first_ocr_pass_uses_the_full_frame() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.dispatch_ocr(0, roi_frame(100, 300), &mut actions);

        assert_eq!(run_ocr_frame(&actions).height(), 300);
        assert_eq!(pipeline.diagnostics.ocr_full_runs, 1);
        assert_eq!(pipeline.diagnostics.ocr_cropped_runs, 0);
        assert_eq!(pipeline.diagnostics.ocr_last_roi_height, 300);
    }

    #[test]
    fn no_band_forces_a_full_frame_pass() {
        let mut pipeline = started();
        pipeline.first_frame_after_reset = false;
        pipeline.last_full_scan_ms = Some(0);
        pipeline.changed_rows = vec![(100, 140)];
        let mut actions = Vec::new();
        pipeline.dispatch_ocr(500, roi_frame(100, 300), &mut actions);

        assert_eq!(run_ocr_frame(&actions).height(), 300);
        assert_eq!(pipeline.diagnostics.ocr_full_runs, 1);
    }

    #[test]
    fn a_full_frame_pass_is_forced_every_second() {
        let mut pipeline = pipeline_with_band();
        let mut actions = Vec::new();
        pipeline.dispatch_ocr(999, roi_frame(100, 300), &mut actions);
        assert_eq!(run_ocr_frame(&actions).height(), 48);
        assert_eq!(pipeline.diagnostics.ocr_cropped_runs, 1);
        assert_eq!(pipeline.diagnostics.ocr_last_roi_height, 48);

        pipeline.ocr_in_flight = false;
        actions.clear();
        pipeline.dispatch_ocr(1_000, roi_frame(100, 300), &mut actions);
        assert_eq!(run_ocr_frame(&actions).height(), 300);
        assert_eq!(pipeline.diagnostics.ocr_full_runs, 1);
        assert_eq!(pipeline.diagnostics.ocr_last_roi_height, 300);
    }

    #[test]
    fn a_block_at_the_crop_edge_retries_once_on_the_full_frame() {
        let mut pipeline = pipeline_with_band();
        pipeline.last_full_scan_ms = Some(500);
        let mut actions = Vec::new();
        pipeline.dispatch_ocr(600, roi_frame(100, 300), &mut actions);
        assert_eq!(pipeline.diagnostics.ocr_cropped_runs, 1);
        let generation = pipeline.ocr_generation;
        let clipped =
            OcrBlock::new("Hello there", 0.9, PixelRect::new(0, 46, 80, 2).unwrap()).unwrap();
        pipeline.on_ocr_result(
            600,
            generation,
            Ok(text_outcome(vec![clipped])),
            10,
            &mut actions,
        );

        assert_eq!(pipeline.diagnostics.ocr_crop_edge_retries, 1);
        assert_eq!(pipeline.diagnostics.ocr_full_runs, 1);
        assert_eq!(run_ocr_frame(&actions).height(), 300);

        // The repeated full pass accepts a block touching the frame edge.
        let generation = pipeline.ocr_generation;
        let edge =
            OcrBlock::new("Hello there", 0.9, PixelRect::new(0, 290, 80, 10).unwrap()).unwrap();
        pipeline.on_ocr_result(
            600,
            generation,
            Ok(text_outcome(vec![edge])),
            10,
            &mut actions,
        );
        assert_eq!(pipeline.diagnostics.ocr_crop_edge_retries, 1);
        assert_eq!(pipeline.focus_band, Some((266, 300)));
    }

    #[test]
    fn a_cropped_pass_keeps_blocks_in_full_frame_coordinates() {
        let mut config = config();
        config.overlay_mode = OverlayMode::InPlace;
        let mut pipeline = Pipeline::new(config);
        let _ = pipeline.start();
        pipeline.first_frame_after_reset = false;
        pipeline.last_full_scan_ms = Some(500);
        pipeline.focus_band = Some((100, 140));
        pipeline.changed_rows.clear();
        let mut actions = Vec::new();
        pipeline.dispatch_ocr(600, roi_frame(100, 300), &mut actions);
        let generation = pipeline.ocr_generation;
        let local =
            OcrBlock::new("Hello there", 0.9, PixelRect::new(0, 20, 80, 20).unwrap()).unwrap();
        pipeline.on_ocr_result(
            600,
            generation,
            Ok(text_outcome(vec![local])),
            10,
            &mut actions,
        );

        let full = PixelRect::new(0, 116, 80, 20).unwrap();
        assert_eq!(pipeline.in_place[0].rect, full);
        let full_block = OcrBlock::new("Hello there", 0.9, full).unwrap();
        assert_eq!(
            pipeline.focus_band,
            focus_band_from_blocks(&[full_block], 300)
        );
    }

    #[test]
    fn crop_frame_copies_only_the_selected_rows() {
        let mut bytes = vec![0; 4 * 4 * 4];
        for y in 0..4 {
            for x in 0..4 {
                let index = ((y * 4 + x) * 4) as usize;
                bytes[index..index + 4].copy_from_slice(&[y as u8, x as u8, 9, 255]);
            }
        }
        let frame = Frame::new(7, 9, 4, 4, bytes).unwrap();
        let cropped = crop_frame(&frame, PixelRect::new(0, 1, 4, 2).unwrap()).unwrap();

        assert_eq!(cropped.generation(), 7);
        assert_eq!(cropped.seq(), 9);
        assert_eq!((cropped.width(), cropped.height()), (4, 2));
        assert_eq!(&cropped.rgba()[..16], &frame.rgba()[16..32]);
        assert_eq!(&cropped.rgba()[16..], &frame.rgba()[32..48]);
        assert_eq!(frame.height(), 4);
    }

    fn display_one(pipeline: &mut Pipeline, text: &str, now_ms: u64) -> u64 {
        let mut actions = Vec::new();
        pipeline.handle_text(now_ms, text.to_owned(), 0.9, Language::Ja, &mut actions);
        let seq = pipeline.lines.back().expect("the new line").seq;
        pipeline.on_tick(now_ms, &mut actions);
        seq
    }

    fn started_with_filters(patterns: &[&str]) -> Pipeline {
        let mut config = config();
        config.filter_patterns = patterns
            .iter()
            .map(|pattern| (*pattern).to_owned())
            .collect();
        let mut pipeline = Pipeline::new(config);
        let _ = pipeline.start();
        pipeline
    }

    fn handle_english(pipeline: &mut Pipeline, text: &str, now_ms: u64) -> Vec<PipelineAction> {
        let mut actions = Vec::new();
        pipeline.handle_text(now_ms, text.to_owned(), 0.9, Language::En, &mut actions);
        pipeline.on_tick(now_ms, &mut actions);
        actions
    }

    fn translated_source(actions: &[PipelineAction]) -> Option<&str> {
        actions.iter().find_map(|action| match action {
            PipelineAction::Translate { request, .. } => Some(request.source_text()),
            _ => None,
        })
    }

    #[test]
    fn stage_totals_accumulate_and_average() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        for (seed, duration_ms) in [(1, 30), (2, 40)] {
            let frame = Frame::new(1, 1, 2, 2, vec![seed; 16]).expect("frame");
            pipeline.dispatch_ocr(0, frame, &mut actions);
            let generation = pipeline.ocr_generation;
            pipeline.on_ocr_result(
                0,
                generation,
                Ok(OcrOutcome::NoText),
                duration_ms,
                &mut actions,
            );
        }

        assert_eq!(pipeline.diagnostics.ocr_runs, 2);
        assert_eq!(pipeline.diagnostics.ocr_total_ms, 70);
        assert_eq!(pipeline.diagnostics.average_ocr_ms(), Some(35));

        let _ = pipeline.handle(PipelineEvent::OverlayStats {
            render_ms: Some(4),
            superseded: 0,
        });
        let _ = pipeline.handle(PipelineEvent::OverlayStats {
            render_ms: Some(6),
            superseded: 0,
        });
        assert_eq!(pipeline.diagnostics.overlay_renders, 2);
        assert_eq!(pipeline.diagnostics.overlay_total_ms, 10);
        assert_eq!(pipeline.diagnostics.average_overlay_ms(), Some(5));

        pipeline.diagnostics.overlay_total_ms = u64::MAX - 5;
        let _ = pipeline.handle(PipelineEvent::OverlayStats {
            render_ms: Some(10),
            superseded: 0,
        });
        assert_eq!(pipeline.diagnostics.overlay_total_ms, u64::MAX);
    }

    #[test]
    fn translation_totals_count_ttft_once_per_request() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        let _ = handle_english(&mut pipeline, "Hello there", 0);
        let (seq, revision) = pipeline
            .pending_requests
            .keys()
            .next()
            .copied()
            .expect("a pending translation");
        let tag = TranslationTag {
            generation: pipeline.generation,
            seq,
            revision,
        };

        pipeline.on_translation_delta(0, tag, "Пр".to_owned(), 55, &mut actions);
        pipeline.on_translation_delta(0, tag, "ивет".to_owned(), 70, &mut actions);
        assert_eq!(pipeline.diagnostics.translation_ttft_total_ms, 55);
        assert_eq!(pipeline.diagnostics.translation_ttft_samples, 1);
        assert_eq!(pipeline.diagnostics.average_translation_ttft_ms(), Some(55));

        pipeline.on_translation_result(
            0,
            tag,
            Ok("Привет".to_owned()),
            120,
            EngineOutcome::default(),
            &mut actions,
        );
        assert_eq!(pipeline.diagnostics.translation_total_ms, 120);
        assert_eq!(pipeline.diagnostics.average_translation_ms(), Some(120));
    }

    #[test]
    fn empty_diagnostics_have_no_stage_averages() {
        let diagnostics = Diagnostics::default();
        assert_eq!(diagnostics.average_ocr_ms(), None);
        assert_eq!(diagnostics.average_translation_ms(), None);
        assert_eq!(diagnostics.average_translation_ttft_ms(), None);
        assert_eq!(diagnostics.average_overlay_ms(), None);
    }

    #[test]
    fn active_poll_follows_pending_work() {
        let mut pipeline = started();
        assert!(!pipeline.needs_active_poll());

        pipeline.ocr_in_flight = true;
        assert!(pipeline.needs_active_poll());
        pipeline.ocr_in_flight = false;

        pipeline.display_queue.push_back(1);
        assert!(pipeline.needs_active_poll());
        pipeline.display_queue.clear();

        pipeline.paused = true;
        pipeline.ocr_in_flight = true;
        assert!(!pipeline.needs_active_poll());
    }

    #[test]
    fn network_wait_is_not_local_work() {
        let mut pipeline = started();
        handle_english(&mut pipeline, "Hello there friend", 0);
        assert!(pipeline.needs_active_poll());
        assert!(!pipeline.needs_local_poll());
    }

    #[test]
    fn next_deadline_is_the_earliest_settle_time() {
        let mut pipeline = Pipeline::new(PipelineConfig {
            settle_ms: 100,
            ..config()
        });
        pipeline.start();
        let mut actions = Vec::new();
        pipeline.handle_text(
            1000,
            "Hello there".to_owned(),
            0.9,
            Language::En,
            &mut actions,
        );
        assert_eq!(pipeline.next_deadline_ms(), Some(1100));

        pipeline.on_tick(1100, &mut actions);
        assert_eq!(pipeline.next_deadline_ms(), None);
    }

    #[test]
    fn display_advances_at_the_visible_hold_deadline() {
        let mut config = config();
        config.history_slots = 0;
        config.min_visible_ms = 500;
        let mut pipeline = Pipeline::new(config);
        pipeline.start();
        let first = display_one(&mut pipeline, "First line", 1000);
        pipeline.line_mut(first).expect("visible line").state = LineState::Ready;
        let mut actions = Vec::new();
        pipeline.handle_text(
            1000,
            "Second line".to_owned(),
            0.9,
            Language::En,
            &mut actions,
        );
        let second = pipeline.lines.back().expect("second line").seq;
        pipeline.on_tick(1000, &mut actions);

        assert_eq!(pipeline.visible.back(), Some(&first));
        assert!(pipeline.display_queue.contains(&second));
        assert_eq!(pipeline.next_deadline_ms(), Some(1500));

        pipeline.on_tick(1500, &mut actions);

        assert_eq!(pipeline.visible.back(), Some(&second));
        assert!(pipeline.display_queue.is_empty());
    }

    #[test]
    fn in_place_transition_advances_at_the_deadline() {
        let mut pipeline = started();
        pipeline.config.overlay_mode = OverlayMode::InPlace;
        let rect = PixelRect::new(0, 0, 20, 20).expect("rect");
        pipeline.in_place.push(InPlaceState {
            id: 1,
            source: "New".to_owned(),
            language: Language::En,
            rect,
            translation: Some("Нов".to_owned()),
        });
        let start_rect = PixelRect::new(0, 40, 20, 20).expect("start rect");
        pipeline.in_place_previous = Some(InPlacePrevious {
            text: "Previous".to_owned(),
            start: start_rect,
            target: rect,
            start_ms: 1000,
            until_ms: 5000,
        });

        pipeline.now_ms = 1000;
        let mut actions = Vec::new();
        pipeline.refresh_in_place(&mut actions);
        assert_eq!(pipeline.next_deadline_ms(), Some(1020));
        let start_y = pipeline
            .last_in_place
            .as_ref()
            .and_then(InPlaceContent::previous)
            .map(|previous| previous.rect().y())
            .expect("the previous card is visible at the start");

        pipeline.on_tick(1020, &mut actions);
        let moved_y = pipeline
            .last_in_place
            .as_ref()
            .and_then(InPlaceContent::previous)
            .map(|previous| previous.rect().y())
            .expect("the previous card is still visible");
        assert!(
            moved_y < start_y,
            "the previous card must move between frames"
        );
        assert_eq!(pipeline.next_deadline_ms(), Some(1040));

        pipeline.on_tick(1240, &mut actions);
        assert_eq!(pipeline.next_deadline_ms(), Some(5000));

        pipeline.on_tick(5000, &mut actions);
        assert!(pipeline.in_place_previous.is_none());
    }

    #[test]
    fn in_place_content_emits_at_the_visible_deadline() {
        let mut config = config();
        config.overlay_mode = OverlayMode::InPlace;
        config.min_visible_ms = 500;
        let mut pipeline = Pipeline::new(config);
        pipeline.start();
        let rect = PixelRect::new(0, 0, 20, 20).expect("rect");
        let old = InPlaceContent::new(vec![
            InPlaceBlock::new("Old".to_owned(), rect).expect("block"),
        ]);
        let new = InPlaceContent::new(vec![
            InPlaceBlock::new("New".to_owned(), rect).expect("block"),
        ]);
        pipeline.last_in_place = Some(old);
        pipeline.in_place_visible_since_ms = Some(1000);
        pipeline.in_place_next = Some(new.clone());
        pipeline.in_place_show_deadline = Some(1500);
        pipeline.in_place.push(InPlaceState {
            id: 1,
            source: "New".to_owned(),
            language: Language::En,
            rect,
            translation: Some("New".to_owned()),
        });

        let mut actions = Vec::new();
        pipeline.on_tick(1500, &mut actions);

        assert_eq!(
            pipeline
                .last_in_place
                .as_ref()
                .map(|c| c.blocks()[0].text()),
            Some("New")
        );
        assert!(pipeline.in_place_next.is_none());
        assert!(pipeline.in_place_show_deadline.is_none());
    }

    #[test]
    fn linger_and_missing_text_hide_at_their_deadlines() {
        let mut panel_config = config();
        panel_config.linger_ms = 100;
        let mut pipeline = Pipeline::new(panel_config);
        pipeline.start();
        let seq = display_one(&mut pipeline, "Hello there", 0);
        pipeline.line_mut(seq).expect("line").state = LineState::Ready;
        let mut actions = Vec::new();
        pipeline.handle_no_text(0, &mut actions);
        assert_eq!(pipeline.linger_deadline, Some(100));
        pipeline.on_tick(100, &mut actions);
        assert!(pipeline.lines.is_empty());

        let mut in_place_config = config();
        in_place_config.overlay_mode = OverlayMode::InPlace;
        let mut pipeline = Pipeline::new(in_place_config);
        pipeline.start();
        let rect = PixelRect::new(0, 0, 20, 20).expect("rect");
        pipeline.last_in_place = Some(InPlaceContent::new(vec![
            InPlaceBlock::new("Still here".to_owned(), rect).expect("block"),
        ]));
        pipeline.in_place_visible_since_ms = Some(0);
        pipeline.handle_no_text(0, &mut actions);
        assert_eq!(pipeline.in_place_hide_deadline, Some(500));
        pipeline.on_tick(500, &mut actions);
        assert!(pipeline.last_in_place.is_none());
    }

    #[test]
    fn idle_pipeline_has_no_active_poll_or_deadline() {
        let mut pipeline = Pipeline::new(config());
        assert!(!pipeline.needs_active_poll());
        assert_eq!(pipeline.next_deadline_ms(), None);
        pipeline.start();
        assert!(!pipeline.needs_active_poll());
        assert_eq!(pipeline.next_deadline_ms(), None);
    }

    fn frame_with_patch(left: usize, top: usize) -> Frame {
        let mut bytes = vec![0; 20 * 20 * 4];
        for index in (3..bytes.len()).step_by(4) {
            bytes[index] = 255;
        }
        for y in top..top + 2 {
            for x in left..left + 2 {
                let index = (y * 20 + x) * 4;
                bytes[index..index + 3].fill(255);
            }
        }
        Frame::new(1, 1, 20, 20, bytes).expect("frame")
    }

    #[test]
    fn frame_diagnostics_attribute_each_skip_reason() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        let black = Frame::new(1, 1, 20, 20, {
            let mut bytes = vec![0; 20 * 20 * 4];
            for index in (3..bytes.len()).step_by(4) {
                bytes[index] = 255;
            }
            bytes
        })
        .expect("frame");
        let changed = frame_with_patch(0, 0);

        pipeline.on_frame(0, black, &mut actions);
        pipeline.on_frame(1, changed.clone(), &mut actions);
        pipeline.on_frame(2, changed.clone(), &mut actions);

        pipeline.paused = true;
        pipeline.on_frame(3, frame_with_patch(4, 0), &mut actions);
        pipeline.paused = false;

        pipeline.config.idle = IdleParams {
            enabled: true,
            ..IdleParams::default()
        };
        pipeline.idle = IdleController::new(pipeline.config.idle.clone());
        for _ in 0..pipeline.config.idle.passes {
            pipeline.idle.note_ocr_text(4, Some("same text"));
        }
        assert!(pipeline.idle.is_locked());
        pipeline.on_frame(4, frame_with_patch(2, 0), &mut actions);

        assert_eq!(pipeline.diagnostics.frames_seen, 5);
        assert_eq!(pipeline.diagnostics.ocr_runs, 1);
        assert_eq!(pipeline.diagnostics.frames_skipped_unchanged, 1);
        assert_eq!(pipeline.diagnostics.frames_skipped_ocr_busy, 1);
        assert_eq!(pipeline.diagnostics.frames_skipped_paused, 1);
        assert_eq!(pipeline.diagnostics.frames_skipped_idle, 1);
    }

    #[test]
    fn a_custom_filter_removes_a_plate_before_translation() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let actions = handle_english(&mut pipeline, "GET IN THE CAR LC 5241", 0);

        assert_eq!(
            pipeline.lines.back().map(|line| line.source.as_str()),
            Some("GET IN THE CAR")
        );
        assert_eq!(translated_source(&actions), Some("GET IN THE CAR"));
        assert_eq!(pipeline.diagnostics.filter_fragments_removed, 1);
        assert_eq!(pipeline.diagnostics.filtered_text_ignored, 0);
    }

    #[test]
    fn a_custom_filter_emptied_recognition_creates_no_line_or_request() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let actions = handle_english(&mut pipeline, "LC 5241", 0);

        assert!(pipeline.lines.is_empty());
        assert!(pipeline.visible.is_empty());
        assert!(pipeline.display_queue.is_empty());
        assert_eq!(translated_source(&actions), None);
        assert_eq!(pipeline.diagnostics.filter_fragments_removed, 1);
        assert_eq!(pipeline.diagnostics.filtered_text_ignored, 1);
        assert_eq!(pipeline.diagnostics.last_skip_reason, Some("filtered"));
    }

    #[test]
    fn a_custom_filter_emptied_recognition_discards_a_provisional_line() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Hello there, friend".to_owned(),
            0.9,
            Language::En,
            &mut actions,
        );
        assert_eq!(pipeline.lines.len(), 1);

        pipeline.handle_text(1, "LC 5241".to_owned(), 0.9, Language::En, &mut actions);

        assert!(pipeline.lines.is_empty());
        assert_eq!(pipeline.diagnostics.transient_lines_dropped, 1);
        assert_eq!(pipeline.diagnostics.filtered_text_ignored, 1);
    }

    #[test]
    fn a_custom_filter_emptied_recognition_starts_history_linger() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        pipeline.config.linger_ms = 100;
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Hello there, friend".to_owned(),
            0.9,
            Language::En,
            &mut actions,
        );
        pipeline.on_tick(0, &mut actions);
        assert!(pipeline.source_present);

        pipeline.handle_text(1, "LC 5241".to_owned(), 0.9, Language::En, &mut actions);

        assert!(!pipeline.source_present);
        assert!(pipeline.linger_deadline.is_some());
    }

    #[test]
    fn a_custom_filter_change_applies_to_later_recognitions() {
        let mut pipeline = started();
        assert!(pipeline.filters.is_empty());

        let mut config = config();
        config.filter_patterns = vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b".into()];
        let _ = pipeline.handle(PipelineEvent::SettingsChanged { now_ms: 0, config });
        let actions = handle_english(&mut pipeline, "GET IN THE CAR LC 5241", 0);
        assert_eq!(
            pipeline.lines.back().map(|line| line.source.as_str()),
            Some("GET IN THE CAR")
        );
        assert_eq!(translated_source(&actions), Some("GET IN THE CAR"));
    }

    #[test]
    fn an_invalid_custom_filter_does_not_disable_valid_patterns() {
        let mut pipeline = started_with_filters(&["(unclosed", r"\bHUD\b"]);
        let actions = handle_english(&mut pipeline, "HUD Ready?", 0);

        assert_eq!(
            pipeline.lines.back().map(|line| line.source.as_str()),
            Some("Ready?")
        );
        assert_eq!(translated_source(&actions), Some("Ready?"));
        assert_eq!(pipeline.filters.len(), 1);
    }

    #[test]
    fn custom_filters_run_before_the_minimum_length_check() {
        let mut config = config();
        config.min_text_chars = 10;
        config.filter_patterns = vec![r"(?i)\b[A-Z]{2}\s?\d{4}\b".into()];
        let mut pipeline = Pipeline::new(config);
        let _ = pipeline.start();

        let actions = handle_english(&mut pipeline, "LC 5241 Hi", 0);

        assert!(pipeline.lines.is_empty());
        assert_eq!(translated_source(&actions), None);
        assert_eq!(pipeline.diagnostics.filter_fragments_removed, 1);
        assert_eq!(pipeline.diagnostics.short_text_ignored, 1);
        assert_eq!(pipeline.diagnostics.last_skip_reason, Some("short"));
    }

    #[test]
    fn a_visible_line_is_marked_displayed_and_cannot_be_reenqueued() {
        let mut pipeline = started();
        let seq = display_one(&mut pipeline, "Первая длинная строка", 0);
        assert!(pipeline.visible.contains(&seq));
        assert!(pipeline.line(seq).is_some_and(|line| line.displayed));

        pipeline.visible.clear();
        let mut actions = Vec::new();
        pipeline.enqueue_display(seq, 1, &mut actions);

        assert!(!pipeline.visible.contains(&seq));
        assert!(!pipeline.display_queue.contains(&seq));
    }

    #[test]
    fn draining_skips_an_already_displayed_sequence() {
        let mut pipeline = started();
        let seq = display_one(&mut pipeline, "Первая длинная строка", 0);
        pipeline.visible.clear();
        pipeline.display_queue.push_back(seq);

        let mut actions = Vec::new();
        pipeline.pump_display(0, &mut actions);

        assert!(!pipeline.visible.contains(&seq));
    }

    #[test]
    fn removing_a_line_purges_its_visible_slot() {
        let mut pipeline = started();
        let seq = display_one(&mut pipeline, "Первая длинная строка", 0);
        assert!(pipeline.visible.contains(&seq));

        pipeline.remove_line(seq);

        assert!(!pipeline.visible.contains(&seq));
        assert!(pipeline.line(seq).is_none());
    }

    #[test]
    fn a_visible_entry_without_the_displayed_marker_is_not_rendered() {
        let mut pipeline = started();
        let seq = display_one(&mut pipeline, "Первая длинная строка", 0);
        if let Some(line) = pipeline.line_mut(seq) {
            line.displayed = false;
        }

        assert!(pipeline.panel_content().is_none());
    }

    #[test]
    fn a_displayed_line_emits_a_history_record() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        let seq = pipeline.lines.back().expect("line").seq;
        pipeline.on_tick(0, &mut actions);

        let entry = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::History(HistoryEvent::Displayed { seq: s, entry }) if *s == seq => {
                    Some(entry)
                }
                _ => None,
            })
            .expect("displayed history record");
        assert_eq!(entry.source(), "Первая длинная строка");
        assert_eq!(entry.translation(), None);
        assert!(!entry.is_failed());
    }

    #[test]
    fn a_finished_translation_emits_a_history_update() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        pipeline.on_tick(0, &mut actions);
        let tag = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("translation tag");

        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 1,
            tag,
            result: Ok("Первый перевод".into()),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });

        assert!(actions.iter().any(|action| matches!(
            action,
            PipelineAction::History(HistoryEvent::Translated { seq, translation })
                if *seq == tag.seq && translation == "Первый перевод"
        )));
    }

    #[test]
    fn a_failed_translation_emits_a_history_failure() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        pipeline.on_tick(0, &mut actions);
        let tag = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("translation tag");

        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 1,
            tag,
            result: Err(TranslationError::Timeout),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });

        assert!(actions.iter().any(|action| matches!(
            action,
            PipelineAction::History(HistoryEvent::Failed { seq }) if *seq == tag.seq
        )));
    }

    #[test]
    fn a_truncated_stream_is_not_ready_or_cached() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        pipeline.on_tick(0, &mut actions);
        let tag = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("translation tag");

        pipeline.handle(PipelineEvent::TranslationDelta {
            now_ms: 1,
            tag,
            text: "Перв".into(),
            elapsed_ms: 1,
        });
        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 2,
            tag,
            result: Err(TranslationError::Provider(
                "the stream ended before its completion signal".into(),
            )),
            duration_ms: 2,
            engine: None,
            fallbacks: 0,
            failures: Vec::new(),
        });

        let line = pipeline.line(tag.seq).expect("line");
        assert_eq!(line.state, LineState::Failed);
        assert!(line.translation.is_none());
        assert!(pipeline.cache().is_empty());
        assert!(actions.iter().any(|action| matches!(
            action,
            PipelineAction::Status(StatusEvent::Error {
                stage: Stage::Translation,
                ..
            })
        )));
    }

    #[test]
    fn a_result_for_a_removed_but_displayed_line_emits_a_history_update() {
        let mut pipeline = started();
        let mut actions = Vec::new();
        pipeline.handle_text(
            0,
            "Первая длинная строка".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        let seq = pipeline.lines.back().expect("line").seq;
        pipeline.on_tick(0, &mut actions);
        let tag = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("translation tag");
        assert!(pipeline.visible.contains(&seq));

        pipeline.remove_line(seq);
        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 1,
            tag,
            result: Ok("Поздний перевод".into()),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });

        assert!(actions.iter().any(|action| matches!(
            action,
            PipelineAction::History(HistoryEvent::Translated { seq: updated, translation })
                if *updated == seq && translation == "Поздний перевод"
        )));
    }

    #[test]
    fn a_queued_translation_is_carried_into_the_display_event() {
        let mut config = config();
        config.max_in_flight = 5;
        let mut pipeline = Pipeline::new(config);
        let _ = pipeline.start();
        let mut actions = Vec::new();
        let mut tags = Vec::new();
        for (index, text) in [
            "こんにちは、旅人よ。",
            "この先は危険な森だ。",
            "準備はできているか？",
        ]
        .iter()
        .enumerate()
        {
            pipeline.handle_text(
                index as u64,
                (*text).to_owned(),
                0.9,
                Language::Ja,
                &mut actions,
            );
            pipeline.on_tick(index as u64, &mut actions);
            tags.push(
                actions
                    .iter()
                    .rev()
                    .find_map(|action| match action {
                        PipelineAction::Translate { tag, .. } => Some(*tag),
                        _ => None,
                    })
                    .expect("translation tag"),
            );
        }

        pipeline.handle_text(
            3,
            "私はまだ迷っている。".to_owned(),
            0.9,
            Language::Ja,
            &mut actions,
        );
        pipeline.on_tick(3, &mut actions);
        assert_eq!(pipeline.display_queue.len(), 1);
        let queued = tags.last().copied().expect("third tag");
        let fourth_tag = actions
            .iter()
            .rev()
            .find_map(|action| match action {
                PipelineAction::Translate { tag, .. } => Some(*tag),
                _ => None,
            })
            .expect("fourth translation tag");
        assert_ne!(queued.seq, fourth_tag.seq);

        pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 4,
            tag: fourth_tag,
            result: Ok("Четвёртый перевод".into()),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });

        let actions = pipeline.handle(PipelineEvent::TranslationResult {
            now_ms: 5,
            tag: tags[0],
            result: Ok("Первый перевод".into()),
            duration_ms: 5,
            engine: Some(EngineKind::OpenAi),
            fallbacks: 0,
            failures: Vec::new(),
        });
        let displayed = actions
            .iter()
            .find_map(|action| match action {
                PipelineAction::History(HistoryEvent::Displayed { seq, entry })
                    if *seq == fourth_tag.seq =>
                {
                    Some(entry)
                }
                _ => None,
            })
            .expect("fourth line displayed");
        assert_eq!(displayed.translation(), Some("Четвёртый перевод"));
    }

    #[test]
    fn filtered_text_emits_no_history_record() {
        let mut pipeline = started_with_filters(&[r"(?i)\b[A-Z]{2}\s?\d{4}\b"]);
        let actions = handle_english(&mut pipeline, "LC 5241", 0);

        assert!(
            !actions
                .iter()
                .any(|action| matches!(action, PipelineAction::History(_)))
        );
    }

    #[test]
    fn hud_text_never_starts_a_dialogue_line() {
        let mut pipeline = started();
        let mut actions = Vec::new();

        pipeline.handle_text(0, "LC5241".to_owned(), 0.99, Language::En, &mut actions);

        assert!(pipeline.lines.is_empty());
        assert_eq!(pipeline.diagnostics.non_dialogue_ignored, 1);
        assert_eq!(pipeline.diagnostics.last_skip_reason, Some("not-dialogue"));
    }

    fn plate_block(text: &str, x: u32, y: u32, width: u32, height: u32) -> OcrBlock {
        OcrBlock::new(text, 0.9, PixelRect::new(x, y, width, height).unwrap()).unwrap()
    }

    fn plate_frame(
        width: u32,
        height: u32,
        base: [u8; 3],
        plates: &[(PixelRect, [u8; 3])],
    ) -> Frame {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let color = plates
                    .iter()
                    .rev()
                    .find(|(rect, _)| {
                        x >= rect.x() && x < rect.right() && y >= rect.y() && y < rect.bottom()
                    })
                    .map(|(_, color)| *color)
                    .unwrap_or(base);
                rgba.extend_from_slice(&[color[0], color[1], color[2], 255]);
            }
        }
        Frame::new(1, 1, width, height, rgba).unwrap()
    }

    #[test]
    fn one_block_per_row_is_dialogue_not_a_menu_grid() {
        let blocks = vec![
            plate_block("Did your father go to work?", 10, 20, 380, 30),
            plate_block("Do you do the cooking?", 10, 60, 360, 30),
            plate_block("Nanako", 20, 150, 120, 20),
            plate_block("Let's eat.", 20, 180, 360, 25),
        ];

        assert!(!is_menu_grid(&blocks));
    }

    #[test]
    fn two_short_labels_per_row_are_a_menu_grid() {
        let blocks = vec![
            plate_block("Yes", 10, 10, 80, 20),
            plate_block("No", 110, 10, 80, 20),
            plate_block("Back", 10, 40, 80, 20),
            plate_block("Next", 110, 40, 80, 20),
        ];

        assert!(is_menu_grid(&blocks));
    }

    #[test]
    fn background_grouping_merges_lines_on_one_plate() {
        let frame = plate_frame(200, 140, [60, 45, 35], &[]);
        let blocks = vec![
            plate_block("上", 10, 20, 180, 30),
            plate_block("下", 20, 60, 160, 30),
        ];

        let (merged, splits) =
            merge_stacked_ocr_blocks(blocks, InPlaceGrouping::Background, Some(&frame));

        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text(), "上\n下");
        assert_eq!(splits, 0);
    }

    #[test]
    fn sentence_boundaries_split_stacked_dialogue_lines() {
        let blocks = vec![
            plate_block("Take care of those rats yet?", 135, 0, 1026, 60),
            plate_block(
                "× Not yet. Can you tell me anything about this new thieves",
                75,
                222,
                2241,
                75,
            ),
            plate_block("guild?", 217, 289, 269, 58),
            plate_block("I'm still workina on lit.", 217, 340, 809, 54),
        ];

        let frame = plate_frame(2600, 400, [60, 45, 35], &[]);
        let (merged, splits) =
            merge_stacked_ocr_blocks(blocks, InPlaceGrouping::Background, Some(&frame));

        assert_eq!(splits, 0);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].text(), "Take care of those rats yet?");
        assert_eq!(
            merged[1].text(),
            "Not yet. Can you tell me anything about this new thieves\nguild?"
        );
        assert_eq!(merged[2].text(), "I'm still workina on lit.");
    }

    #[test]
    fn ocr_text_cleanup_strips_leading_button_glyphs() {
        assert_eq!(clean_ocr_text("× Not yet."), "Not yet.");
        assert_eq!(clean_ocr_text("X Not yet."), "Not yet.");
        assert_eq!(clean_ocr_text("x Not yet."), "Not yet.");
        assert_eq!(clean_ocr_text("X marks the spot"), "X marks the spot");
        assert_eq!(clean_ocr_text("line\n□ Open chest"), "line\nOpen chest");
    }

    #[test]
    fn overlapping_in_place_cards_merge_into_one() {
        let first =
            InPlaceBlock::new("Первый", PixelRect::new(0, 151, 2538, 130).unwrap()).unwrap();
        let second =
            InPlaceBlock::new("Второй", PixelRect::new(70, 210, 2364, 179).unwrap()).unwrap();

        let merged = merge_overlapping_in_place_blocks(vec![first, second]);

        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text(), "Первый\nВторой");
        assert_eq!(merged[0].rect(), PixelRect::new(0, 151, 2538, 238).unwrap());
    }

    #[test]
    fn a_tiny_box_overlap_still_merges_to_avoid_paint_overlap() {
        let first = InPlaceBlock::new("Первый", PixelRect::new(0, 100, 500, 60).unwrap()).unwrap();
        let second = InPlaceBlock::new("Второй", PixelRect::new(0, 154, 500, 60).unwrap()).unwrap();

        let merged = merge_overlapping_in_place_blocks(vec![first, second]);

        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].text(), "Первый\nВторой");
    }

    #[test]
    fn background_grouping_keeps_two_light_bubbles_apart() {
        let frame = plate_frame(
            200,
            140,
            [20, 20, 20],
            &[
                (PixelRect::new(10, 20, 180, 30).unwrap(), [245, 245, 245]),
                (PixelRect::new(20, 60, 160, 30).unwrap(), [245, 245, 245]),
            ],
        );
        let blocks = vec![
            plate_block("Did your father go to work?", 10, 20, 180, 30),
            plate_block("Do you do the cooking?", 20, 60, 160, 30),
        ];

        let (merged, splits) =
            merge_stacked_ocr_blocks(blocks, InPlaceGrouping::Background, Some(&frame));

        assert_eq!(merged.len(), 2, "separate bubbles stay separate cards");
        assert_eq!(splits, 1);
    }

    #[test]
    fn background_grouping_keeps_an_orange_name_tab_apart() {
        let frame = plate_frame(
            200,
            140,
            [60, 45, 35],
            &[(PixelRect::new(5, 15, 120, 35).unwrap(), [230, 150, 20])],
        );
        let blocks = vec![
            plate_block("Nanako", 10, 20, 100, 20),
            plate_block("Let's eat.", 10, 50, 180, 30),
        ];

        let (merged, splits) =
            merge_stacked_ocr_blocks(blocks, InPlaceGrouping::Background, Some(&frame));

        assert_eq!(merged.len(), 2, "the name keeps its own card");
        assert_eq!(splits, 1);
    }

    #[test]
    fn background_grouping_keeps_a_textured_gap_apart() {
        let frame = plate_frame(
            200,
            140,
            [60, 45, 35],
            &[
                (PixelRect::new(10, 50, 180, 2).unwrap(), [0, 0, 0]),
                (PixelRect::new(10, 52, 180, 2).unwrap(), [255, 255, 255]),
                (PixelRect::new(10, 54, 180, 2).unwrap(), [0, 0, 0]),
                (PixelRect::new(10, 56, 180, 2).unwrap(), [255, 255, 255]),
                (PixelRect::new(10, 58, 180, 2).unwrap(), [0, 0, 0]),
            ],
        );
        let blocks = vec![
            plate_block("一行目", 10, 20, 180, 30),
            plate_block("二行目", 10, 60, 180, 30),
        ];

        let (merged, splits) =
            merge_stacked_ocr_blocks(blocks, InPlaceGrouping::Background, Some(&frame));

        assert_eq!(merged.len(), 2, "a textured gap is a plate boundary");
        assert_eq!(splits, 1);
    }

    #[test]
    fn background_grouping_falls_back_to_nearby_outside_the_frame() {
        let frame = plate_frame(20, 20, [0, 0, 0], &[]);
        let blocks = vec![
            plate_block("一行目", 10, 10, 180, 30),
            plate_block("二行目", 20, 50, 160, 30),
        ];

        let (merged, splits) =
            merge_stacked_ocr_blocks(blocks, InPlaceGrouping::Background, Some(&frame));

        assert_eq!(merged.len(), 1);
        assert_eq!(splits, 0);
    }

    #[test]
    fn background_grouping_without_a_frame_falls_back_to_nearby() {
        let blocks = vec![
            plate_block("Did your father go to work?", 10, 20, 180, 30),
            plate_block("Do you do the cooking?", 20, 60, 160, 30),
        ];

        let (merged, splits) = merge_stacked_ocr_blocks(blocks, InPlaceGrouping::Background, None);

        assert_eq!(merged.len(), 1);
        assert_eq!(splits, 0);
    }

    #[test]
    fn nearby_grouping_ignores_the_frame() {
        let frame = plate_frame(
            200,
            140,
            [20, 20, 20],
            &[
                (PixelRect::new(10, 20, 180, 30).unwrap(), [245, 245, 245]),
                (PixelRect::new(20, 60, 160, 30).unwrap(), [245, 245, 245]),
            ],
        );
        let blocks = vec![
            plate_block("Did your father go to work?", 10, 20, 180, 30),
            plate_block("Do you do the cooking?", 20, 60, 160, 30),
        ];

        let (merged, splits) =
            merge_stacked_ocr_blocks(blocks, InPlaceGrouping::Nearby, Some(&frame));

        assert_eq!(merged.len(), 1);
        assert_eq!(splits, 0);
    }
}
