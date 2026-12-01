use std::{
    collections::{HashMap, HashSet, VecDeque},
    sync::OnceLock,
};

use cosmic_text::{
    Align, Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, fontdb,
};
use overglot_core::{
    HistoryEntry, HistoryState, InPlaceContent, OverlayError, OverlayStyle, PanelContent,
    PanelEntry, PanelEntryKind, PixelRect, PlaceholderMode, Rgba, TextAlign,
};
use overglot_i18n::{Key, Language};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

/// Extra space between slots, relative to the font size.
pub const SLOT_GAP_RATIO: f32 = 0.3;

/// Maximum number of shaped entries kept by one renderer.
const SHAPE_CACHE_CAPACITY: usize = 32;

/// Current-entry line allowance used by convenience renders that have no
/// output-space budget. It is a safety bound, not a layout limit.
const DEFAULT_CURRENT_SLOT_LINES: usize = 64;

/// Translation lines allowed for one history row.
const HISTORY_TRANSLATION_LINES: usize = 4;
/// Source lines allowed below a history translation.
const HISTORY_SOURCE_LINES: usize = 2;

/// Layout inputs that make a shaped entry reusable. A change to any of them
/// invalidates the whole cache because the shaped buffers are no longer valid.
#[derive(Clone, PartialEq, Eq)]
struct ShapeSignature {
    font_size_bits: u32,
    font_family: Option<String>,
    available_width_bits: u32,
}

#[derive(Clone)]
struct CachedShape {
    buffer: Buffer,
    lines: usize,
    width: f32,
}

#[derive(Default)]
struct ShapedCache {
    entries: HashMap<(String, usize), CachedShape>,
    order: VecDeque<(String, usize)>,
    hits: u64,
    misses: u64,
}

impl ShapedCache {
    #[cfg(test)]
    fn len(&self) -> usize {
        self.entries.len()
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }

    fn get(&mut self, text: &str, max_lines: usize) -> Option<CachedShape> {
        let key = (text.to_owned(), max_lines);
        let shape = self.entries.get(&key)?.clone();
        self.hits += 1;
        self.touch(&key);
        Some(shape)
    }

    fn insert(&mut self, text: String, max_lines: usize, shape: CachedShape) {
        self.misses += 1;
        let key = (text, max_lines);
        if !self.entries.contains_key(&key)
            && self.entries.len() >= SHAPE_CACHE_CAPACITY
            && let Some(oldest) = self.order.pop_front()
        {
            self.entries.remove(&oldest);
        }
        self.entries.insert(key.clone(), shape);
        self.touch(&key);
    }

    fn touch(&mut self, key: &(String, usize)) {
        if let Some(position) = self.order.iter().position(|entry| entry == key) {
            self.order.remove(position);
        }
        self.order.push_back(key.clone());
    }
}

/// Installed font families available to the overlay, sorted case-insensitively
/// and deduplicated. The list is cached because installing fonts during a
/// session is rare and building a font database is expensive.
pub fn font_families() -> &'static [String] {
    static FAMILIES: OnceLock<Vec<String>> = OnceLock::new();
    FAMILIES.get_or_init(|| {
        let font_system = FontSystem::new();
        normalize_families(
            font_system
                .db()
                .faces()
                .flat_map(|face| face.families.iter().map(|(name, _)| name.as_str())),
        )
    })
}

fn normalize_families<'a>(names: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut seen = HashSet::new();
    let mut families: Vec<String> = names
        .into_iter()
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .filter(|name| seen.insert(name.to_lowercase()))
        .map(str::to_owned)
        .collect();
    families.sort_by_key(|name| name.to_lowercase());
    families
}

/// A rendered premultiplied RGBA panel ready for a Wayland shared-memory
/// buffer. The width is fixed by the panel style; the height follows the
/// number of populated dialogue slots.
pub struct RenderedOverlay {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// Largest number of text lines rendered in any one slot.
    pub lines: u32,
    /// Widest rendered entry, before padding.
    pub text_width: f32,
}

impl std::fmt::Debug for RenderedOverlay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RenderedOverlay")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("lines", &self.lines)
            .field("text_width", &self.text_width)
            .finish_non_exhaustive()
    }
}

/// A rendered page of the in-game history reader.
pub struct RenderedHistory {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    /// First entry shown on the page after clamping.
    pub first: usize,
    /// Number of entries shown on the page.
    pub visible: usize,
    /// Largest first index that still shows the newest entry.
    pub max_first: usize,
    /// Total retained entries.
    pub total: usize,
    /// Measured height of every entry row, including its trailing gap.
    pub row_heights: Vec<u32>,
}

/// Which part of the panel changed compared with the previous render.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RenderDamage {
    /// The whole surface must be copied and damaged.
    Full,
    /// Only these slots changed; an empty list means nothing changed.
    Slots(Vec<u32>),
}

/// Result of rendering a panel into a reusable [`PanelScratch`].
#[derive(Clone, Debug, PartialEq)]
pub struct PanelRender {
    pub width: u32,
    pub height: u32,
    pub lines: u32,
    pub text_width: f32,
    pub damage: RenderDamage,
    /// Identifies the content written into the scratch by this render. The
    /// value changes only when the rendered panel changes.
    pub content_version: u64,
    /// The content version of the panel this render was compared against.
    pub previous_content_version: u64,
}

/// A pixel rectangle that must be copied and damaged after an incremental
/// render.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamageRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct SlotFingerprint {
    text: Option<String>,
    alpha: u8,
}

/// Reusable render state for the overlay backend. Keeping the background and
/// the last panel avoids re-rasterizing unchanged slots on every streamed
/// translation update.
#[derive(Default)]
pub struct PanelScratch {
    background: Option<Pixmap>,
    panel: Option<Pixmap>,
    signature: Option<(OverlayStyle, u32)>,
    layout: Option<PanelLayout>,
    fingerprints: Vec<SlotFingerprint>,
    background_renders: u64,
    content_version: u64,
}

impl PanelScratch {
    /// Premultiplied RGBA pixels of the last rendered panel.
    pub fn pixels(&self) -> Option<&[u8]> {
        self.panel.as_ref().map(Pixmap::data)
    }

    /// Full-width pixel rectangles for the requested slot indices. Unknown
    /// slots are ignored. Using the full width keeps rounded panel edges
    /// inside the damaged area.
    pub fn damage_rects(&self, slots: &[u32]) -> Vec<DamageRect> {
        let Some(layout) = &self.layout else {
            return Vec::new();
        };
        slots
            .iter()
            .filter_map(|&slot| {
                if slot >= layout.slots {
                    return None;
                }
                let top = layout
                    .slot_top(slot)
                    .floor()
                    .clamp(0.0, layout.height as f32) as u32;
                let bottom = (layout.slot_top(slot) + layout.slot_height(slot))
                    .ceil()
                    .clamp(0.0, layout.height as f32) as u32;
                (bottom > top).then_some(DamageRect {
                    x: 0,
                    y: top,
                    width: layout.width,
                    height: bottom - top,
                })
            })
            .collect()
    }
}

/// Reusable render state for the region-sized in-place surface. Every update
/// repaints the whole transparent surface because cards move with their source
/// blocks and cannot be addressed as panel slots.
#[derive(Default)]
pub struct InPlaceScratch {
    surface: Option<Pixmap>,
    content_version: u64,
}

impl InPlaceScratch {
    /// Premultiplied RGBA pixels of the last in-place surface.
    pub fn pixels(&self) -> Option<&[u8]> {
        self.surface.as_ref().map(Pixmap::data)
    }
}

/// Geometry of the dialogue panel for a concrete set of rendered slots.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelLayout {
    pub width: u32,
    pub height: u32,
    pub padding: f32,
    pub line_height: f32,
    /// Total slots, including the current one.
    pub slots: u32,
    pub available_width: f32,
    slot_tops: Vec<f32>,
    slot_heights: Vec<f32>,
}

impl PanelLayout {
    /// Maximum panel layout used for placement.
    pub fn new(style: &OverlayStyle, output_width: u32) -> Result<Self, OverlayError> {
        Self::with_slots(style, output_width, style.history_slots.saturating_add(1))
    }

    /// Layout that reserves the configured per-slot line capacity.
    pub fn with_slots(
        style: &OverlayStyle,
        output_width: u32,
        slots: u32,
    ) -> Result<Self, OverlayError> {
        style.validate()?;
        let max_slots = style.history_slots.saturating_add(1);
        if slots == 0 || slots > max_slots {
            return Err(OverlayError::Render(format!(
                "slot count {slots} is outside 1..={max_slots}"
            )));
        }
        let lines = vec![style.slot_lines.max(1) as usize; slots as usize];
        Self::with_slot_lines(style, output_width, &lines)
    }

    /// Layout for the actual rendered line count of each populated slot.
    ///
    /// Previous slots are limited to `style.slot_lines`; the last (newest)
    /// slot may exceed that limit because the current entry grows the panel.
    /// A slot with no text still reserves one line. The panel has no trailing
    /// slot gap and no unused line capacity below the last text line.
    pub fn with_slot_lines(
        style: &OverlayStyle,
        output_width: u32,
        lines_per_slot: &[usize],
    ) -> Result<Self, OverlayError> {
        style.validate()?;
        let max_slots = style.history_slots.saturating_add(1);
        if lines_per_slot.is_empty() || lines_per_slot.len() as u32 > max_slots {
            return Err(OverlayError::Render(format!(
                "slot count {} is outside 1..={max_slots}",
                lines_per_slot.len()
            )));
        }
        let previous_slots = lines_per_slot.len().saturating_sub(1);
        if lines_per_slot
            .iter()
            .take(previous_slots)
            .any(|&lines| lines > style.slot_lines as usize)
        {
            return Err(OverlayError::Render(format!(
                "a previous slot needs more than {} lines",
                style.slot_lines
            )));
        }
        if output_width == 0 {
            return Err(OverlayError::Render("output width is zero".into()));
        }
        let width = style.max_width_px.min(output_width).max(1);
        let padding = style.padding.max(0.0);
        let available_width = width as f32 - 2.0 * padding;
        if available_width <= 1.0 {
            return Err(OverlayError::Render("padding leaves no text width".into()));
        }
        let line_height = style.font_size * 1.25;
        let slot_gap = style.font_size * SLOT_GAP_RATIO;
        let mut slot_tops = Vec::with_capacity(lines_per_slot.len());
        let mut slot_heights = Vec::with_capacity(lines_per_slot.len());
        let mut top = padding;
        for (index, lines) in lines_per_slot.iter().enumerate() {
            let lines = (*lines).max(1);
            let height = lines as f32 * line_height;
            slot_tops.push(top);
            slot_heights.push(height);
            top += height;
            if index + 1 < lines_per_slot.len() {
                top += slot_gap;
            }
        }
        let height = (top + padding).ceil() as u32;
        Ok(Self {
            width,
            height: height.max(1),
            padding,
            line_height,
            slots: lines_per_slot.len() as u32,
            available_width,
            slot_tops,
            slot_heights,
        })
    }

    /// Top edge of a slot counted from the top of the panel.
    pub fn slot_top(&self, slot: u32) -> f32 {
        self.slot_tops[slot as usize]
    }

    /// Height of a slot, excluding the gap to the next slot.
    pub fn slot_height(&self, slot: u32) -> f32 {
        self.slot_heights[slot as usize]
    }
}

/// Reusable text renderer. FontSystem and SwashCache are expensive to build,
/// so the overlay backend keeps one instance for the life of the surface.
pub struct TextRenderer {
    font_system: FontSystem,
    swash: SwashCache,
    shape_signature: Option<ShapeSignature>,
    shapes: ShapedCache,
}

impl Default for TextRenderer {
    fn default() -> Self {
        Self::new()
    }
}

struct ShapedText {
    buffer: Buffer,
    alpha: u8,
}

struct CardTextFit {
    buffer: Buffer,
    lines: usize,
    width: f32,
    size: f32,
    complete: bool,
}

struct CardLayout {
    rect: PixelRect,
    padding: f32,
    fit: CardTextFit,
}

impl TextRenderer {
    pub fn new() -> Self {
        Self {
            font_system: FontSystem::new(),
            swash: SwashCache::new(),
            shape_signature: None,
            shapes: ShapedCache::default(),
        }
    }

    /// Renders a single current line as a one-entry panel bounded by
    /// `slot_lines`.
    pub fn render(
        &mut self,
        text: &str,
        style: &OverlayStyle,
        output_width: u32,
    ) -> Result<RenderedOverlay, OverlayError> {
        if text.trim().is_empty() {
            return Err(OverlayError::Render("empty translation".into()));
        }
        let panel = PanelContent::new(vec![PanelEntry::current(text)]);
        let max_height =
            PanelLayout::with_slot_lines(style, output_width, &[style.slot_lines.max(1) as usize])?
                .height;
        self.render_panel_bounded(&panel, style, output_width, max_height)
    }

    /// Lays out every entry in its fixed slot and rasterizes the panel.
    ///
    /// Entries run from oldest to newest; the newest is drawn in the bottom
    /// slot and older entries fill upward. Previous entries that exceed
    /// `slot_lines` are truncated with an ellipsis; the newest entry grows
    /// within the default safety allowance.
    pub fn render_panel(
        &mut self,
        panel: &PanelContent,
        style: &OverlayStyle,
        output_width: u32,
    ) -> Result<RenderedOverlay, OverlayError> {
        let max_height = default_render_height(style, output_width)?;
        self.render_panel_bounded(panel, style, output_width, max_height)
    }

    /// Renders a panel bounded to `max_height` physical pixels.
    pub fn render_panel_bounded(
        &mut self,
        panel: &PanelContent,
        style: &OverlayStyle,
        output_width: u32,
        max_height: u32,
    ) -> Result<RenderedOverlay, OverlayError> {
        let mut scratch = PanelScratch::default();
        let rendered =
            self.render_panel_into_bounded(panel, style, output_width, max_height, &mut scratch)?;
        let pixmap = scratch
            .panel
            .as_ref()
            .ok_or_else(|| OverlayError::Render("panel was not rendered".into()))?;
        Ok(RenderedOverlay {
            width: rendered.width,
            height: rendered.height,
            pixels: pixmap.data().to_vec(),
            lines: rendered.lines,
            text_width: rendered.text_width,
        })
    }

    /// Rasterizes a panel with the default current-entry safety allowance.
    pub fn render_panel_into(
        &mut self,
        panel: &PanelContent,
        style: &OverlayStyle,
        output_width: u32,
        scratch: &mut PanelScratch,
    ) -> Result<PanelRender, OverlayError> {
        let max_height = default_render_height(style, output_width)?;
        self.render_panel_into_bounded(panel, style, output_width, max_height, scratch)
    }

    /// Rasterizes a panel into reusable scratch state and reports which slots
    /// changed since the previous render.
    ///
    /// The newest entry grows within `max_height`; previous entries are
    /// limited to `slot_lines`.
    pub fn render_panel_into_bounded(
        &mut self,
        panel: &PanelContent,
        style: &OverlayStyle,
        output_width: u32,
        max_height: u32,
        scratch: &mut PanelScratch,
    ) -> Result<PanelRender, OverlayError> {
        let maximum = PanelLayout::new(style, output_width)?;
        if panel.is_empty() {
            return Err(OverlayError::Render("empty panel".into()));
        }
        if max_height == 0 {
            return Err(OverlayError::Render("panel height is zero".into()));
        }
        let previous_content_version = scratch.content_version;
        let entries = panel.entries();
        let visible = entries.len().min(maximum.slots as usize);
        let first_entry = entries.len() - visible;
        let text_color = style.text_color.0;

        let mut shaped_slots = Vec::with_capacity(visible);
        let mut fingerprints = Vec::with_capacity(visible);
        let mut lines_per_slot = Vec::with_capacity(visible);
        let mut max_width = 0.0f32;
        let mut current = None;
        for (slot, entry) in entries.iter().skip(first_entry).enumerate() {
            let factor = match entry.kind() {
                PanelEntryKind::Current => 1.0,
                PanelEntryKind::Previous => style.previous_alpha,
                PanelEntryKind::Pending => (style.previous_alpha * 0.8).max(0.35),
            };
            let Some((text, alpha)) = entry_text(entry, style) else {
                shaped_slots.push(None);
                fingerprints.push(SlotFingerprint::default());
                lines_per_slot.push(0);
                continue;
            };
            let alpha = (f32::from(text_color[3]) * factor * f32::from(alpha) / 255.0).round();
            let alpha = alpha.clamp(0.0, 255.0) as u8;
            if alpha == 0 {
                shaped_slots.push(None);
                fingerprints.push(SlotFingerprint::default());
                lines_per_slot.push(0);
                continue;
            }
            if slot + 1 == visible {
                current = Some((text, alpha));
                shaped_slots.push(None);
                fingerprints.push(SlotFingerprint::default());
                lines_per_slot.push(0);
                continue;
            }
            let (buffer, lines, width) = self.shape_fitted(
                text,
                style,
                maximum.available_width,
                style.slot_lines.max(1) as usize,
            )?;
            max_width = max_width.max(width);
            lines_per_slot.push(lines);
            fingerprints.push(SlotFingerprint {
                text: Some(text.to_owned()),
                alpha,
            });
            shaped_slots.push(Some(ShapedText { buffer, alpha }));
        }

        let previous_slots = visible.saturating_sub(1);
        let previous_max_width = max_width;
        if let Some((text, alpha)) = current {
            let padding = style.padding.max(0.0);
            let line_height = style.font_size * 1.25;
            let slot_gap = style.font_size * SLOT_GAP_RATIO;
            let fixed = 2.0 * padding
                + lines_per_slot[..previous_slots]
                    .iter()
                    .map(|&lines| lines.max(1) as f32 * line_height)
                    .sum::<f32>()
                + slot_gap * previous_slots as f32;
            let cap = ((max_height as f32 - fixed) / line_height).floor().max(1.0) as usize;
            let (buffer, lines, width) =
                self.shape_fitted(text, style, maximum.available_width, cap)?;
            let slot = visible - 1;
            lines_per_slot[slot] = lines;
            fingerprints[slot] = SlotFingerprint {
                text: Some(text.to_owned()),
                alpha,
            };
            shaped_slots[slot] = Some(ShapedText { buffer, alpha });
            max_width = previous_max_width.max(width);
        }

        let mut layout = PanelLayout::with_slot_lines(style, output_width, &lines_per_slot)?;
        if layout.height > max_height
            && let Some((text, alpha)) = current
            && lines_per_slot[visible - 1] > 1
        {
            let cap = lines_per_slot[visible - 1] - 1;
            let (buffer, lines, width) =
                self.shape_fitted(text, style, maximum.available_width, cap)?;
            let slot = visible - 1;
            lines_per_slot[slot] = lines;
            shaped_slots[slot] = Some(ShapedText { buffer, alpha });
            max_width = previous_max_width.max(width);
            layout = PanelLayout::with_slot_lines(style, output_width, &lines_per_slot)?;
        }
        let max_lines = lines_per_slot.iter().copied().max().unwrap_or(0) as u32;
        let signature = (style.clone(), output_width);
        let style_changed = scratch.signature.as_ref() != Some(&signature);
        let geometry_changed = scratch.layout.as_ref() != Some(&layout);
        let panel_missing = scratch.panel.as_ref().is_none_or(|pixmap| {
            pixmap.width() != layout.width || pixmap.height() != layout.height
        });
        let full = style_changed || geometry_changed || panel_missing;
        let dirty_slots: Vec<u32> = if full {
            (0..visible as u32).collect()
        } else {
            fingerprints
                .iter()
                .enumerate()
                .filter(|(index, fingerprint)| {
                    scratch.fingerprints.get(*index) != Some(*fingerprint)
                })
                .map(|(index, _)| index as u32)
                .collect()
        };

        if full {
            let background_missing = style_changed
                || scratch.background.as_ref().is_none_or(|pixmap| {
                    pixmap.width() != layout.width || pixmap.height() != layout.height
                });
            if background_missing {
                scratch.background = Some(render_background(style, layout.width, layout.height)?);
                scratch.background_renders += 1;
            }
            if panel_missing {
                scratch.panel =
                    Some(Pixmap::new(layout.width, layout.height).ok_or_else(|| {
                        OverlayError::Render("could not allocate panel pixmap".into())
                    })?);
            }
            let background = scratch
                .background
                .as_ref()
                .ok_or_else(|| OverlayError::Render("panel background is missing".into()))?;
            let pixmap = scratch
                .panel
                .as_mut()
                .ok_or_else(|| OverlayError::Render("panel pixmap is missing".into()))?;
            pixmap.data_mut().copy_from_slice(background.data());
            for (slot, shaped) in shaped_slots.iter_mut().enumerate() {
                if let Some(shaped) = shaped.take() {
                    draw_slot(
                        &mut self.font_system,
                        &mut self.swash,
                        pixmap,
                        &layout,
                        slot,
                        shaped,
                        text_color,
                    );
                }
            }
        } else if !dirty_slots.is_empty() {
            let background = scratch
                .background
                .as_ref()
                .ok_or_else(|| OverlayError::Render("panel background is missing".into()))?;
            let pixmap = scratch
                .panel
                .as_mut()
                .ok_or_else(|| OverlayError::Render("panel pixmap is missing".into()))?;
            for &slot in &dirty_slots {
                copy_slot_from_background(pixmap, background, &layout, slot);
                if let Some(shaped) = shaped_slots[slot as usize].take() {
                    draw_slot(
                        &mut self.font_system,
                        &mut self.swash,
                        pixmap,
                        &layout,
                        slot as usize,
                        shaped,
                        text_color,
                    );
                }
            }
        }

        scratch.signature = Some(signature);
        scratch.layout = Some(layout.clone());
        scratch.fingerprints = fingerprints;
        if full || !dirty_slots.is_empty() {
            scratch.content_version = scratch.content_version.saturating_add(1);
        }

        Ok(PanelRender {
            width: layout.width,
            height: layout.height,
            lines: max_lines,
            text_width: max_width,
            damage: if full {
                RenderDamage::Full
            } else {
                RenderDamage::Slots(dirty_slots)
            },
            content_version: scratch.content_version,
            previous_content_version,
        })
    }

    /// Rasterizes translated blocks over a transparent region-sized surface.
    /// Each block gets an opaque square patch on the configured background;
    /// text wraps, shrinks to a legibility floor, and a current card grows
    /// within the surface before any text is ellipsized.
    pub fn render_in_place_into(
        &mut self,
        content: &InPlaceContent,
        style: &OverlayStyle,
        width: u32,
        height: u32,
        scratch: &mut InPlaceScratch,
    ) -> Result<PanelRender, OverlayError> {
        style.validate()?;
        if content.is_empty() {
            return Err(OverlayError::Render("empty in-place content".into()));
        }
        if width == 0 || height == 0 {
            return Err(OverlayError::Render("in-place surface is empty".into()));
        }
        let previous_content_version = scratch.content_version;
        if scratch
            .surface
            .as_ref()
            .is_none_or(|pixmap| pixmap.width() != width || pixmap.height() != height)
        {
            scratch.surface =
                Some(Pixmap::new(width, height).ok_or_else(|| {
                    OverlayError::Render("could not allocate card surface".into())
                })?);
        }
        let pixmap = scratch
            .surface
            .as_mut()
            .ok_or_else(|| OverlayError::Render("card surface is missing".into()))?;
        pixmap.data_mut().fill(0);

        for block in content.blocks() {
            self.draw_in_place_block(pixmap, block, style, 255, width, height, true)?;
        }
        let previous_alpha = content.previous_alpha().unwrap_or(style.previous_alpha);
        let faint = (previous_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        if let Some(previous) = content.previous() {
            self.draw_in_place_block(pixmap, previous, style, faint, width, height, false)?;
        }
        scratch.content_version = scratch.content_version.saturating_add(1);
        Ok(PanelRender {
            width,
            height,
            lines: 0,
            text_width: 0.0,
            damage: RenderDamage::Full,
            content_version: scratch.content_version,
            previous_content_version,
        })
    }

    fn draw_in_place_block(
        &mut self,
        pixmap: &mut Pixmap,
        block: &overglot_core::InPlaceBlock,
        style: &OverlayStyle,
        alpha: u8,
        width: u32,
        height: u32,
        grow: bool,
    ) -> Result<(), OverlayError> {
        let Some(mut layout) =
            self.layout_in_place_block(block.text(), style, block.rect(), width, height, grow)?
        else {
            return Ok(());
        };
        let rect = layout.rect;
        let [red, green, blue, _] = style.background.0;
        let mut paint = Paint::default();
        paint.set_color_rgba8(red, green, blue, alpha);
        paint.anti_alias = false;
        let card = Rect::from_xywh(
            rect.x() as f32,
            rect.y() as f32,
            rect.width() as f32,
            rect.height() as f32,
        )
        .ok_or_else(|| OverlayError::Render("card rectangle is invalid".into()))?;
        pixmap.fill_rect(card, &paint, Transform::identity(), None);

        tracing::debug!(
            x = rect.x(),
            y = rect.y(),
            width = rect.width(),
            height = rect.height(),
            fitted_size = layout.fit.size,
            lines = layout.fit.lines,
            text_width = layout.fit.width,
            complete = layout.fit.complete,
            alpha,
            text = block.text(),
            "in-place card fit"
        );
        let text_color = style.text_color.0;
        draw_buffer_at(
            &mut self.font_system,
            &mut self.swash,
            pixmap,
            &mut layout.fit.buffer,
            (rect.x() as f32 + layout.padding).round() as i32,
            (rect.y() as f32 + layout.padding).round() as i32,
            [text_color[0], text_color[1], text_color[2]],
            (u16::from(text_color[3]) * u16::from(alpha) / 255) as u8,
        );
        Ok(())
    }

    /// Fits a block's text inside the surface. A current block may grow to
    /// avoid ellipsis; the fading previous block always keeps its source box.
    fn layout_in_place_block(
        &mut self,
        text: &str,
        style: &OverlayStyle,
        source: PixelRect,
        surface_width: u32,
        surface_height: u32,
        grow: bool,
    ) -> Result<Option<CardLayout>, OverlayError> {
        let Some(source) = clip_in_place_rect(source, surface_width, surface_height) else {
            return Ok(None);
        };
        let padding = in_place_padding(style, source.width(), source.height());
        let available_width = (source.width() as f32 - 2.0 * padding).max(1.0);
        let available_height = (source.height() as f32 - 2.0 * padding).max(1.0);
        let fit = self.fit_card_text(text, style, available_width, available_height)?;
        if !grow || fit.complete {
            return Ok(Some(CardLayout {
                rect: source,
                padding,
                fit,
            }));
        }

        let floor = in_place_font_floor(style, available_height);
        let mut size = in_place_font_size(style, available_height).max(floor);
        loop {
            if let Some(layout) = self.grow_in_place_card(
                text,
                style,
                source,
                padding,
                surface_width,
                surface_height,
                size,
            )? {
                return Ok(Some(layout));
            }
            if size <= floor + f32::EPSILON {
                break;
            }
            size = (size - 2.0).max(floor);
        }

        let padding = in_place_padding(style, surface_width, surface_height);
        let available_width = (surface_width as f32 - 2.0 * padding).max(1.0);
        let available_height = (surface_height as f32 - 2.0 * padding).max(1.0);
        let fit = self.fit_card_text(text, style, available_width, available_height)?;
        Ok(Some(CardLayout {
            rect: pixel_rect(0, 0, surface_width, surface_height)?,
            padding,
            fit,
        }))
    }

    /// Tries one font size for a grown card. Width grows first: the card takes
    /// the natural one-line width when possible, otherwise the full surface
    /// width. Height then follows the wrapped line count.
    fn grow_in_place_card(
        &mut self,
        text: &str,
        style: &OverlayStyle,
        source: PixelRect,
        padding: f32,
        surface_width: u32,
        surface_height: u32,
        size: f32,
    ) -> Result<Option<CardLayout>, OverlayError> {
        let mut candidate = style.clone();
        candidate.font_size = size;
        let family = resolved_family(&self.font_system, &candidate);
        let metrics = Metrics::new(size, size * 1.25);
        let align = cosmic_align(style.text_align);
        let full_width = surface_width as f32;
        let full_available = (full_width - 2.0 * padding).max(1.0);
        let full = self.shape_aligned(text, metrics, full_available, family, align);
        let (full_lines, full_text_width) = measure(&full);

        let (buffer, lines, text_width, card_width) = if full_lines == 1 {
            let target = (full_text_width + 2.0 * padding)
                .ceil()
                .max(source.width() as f32)
                .min(full_width) as u32;
            if target >= surface_width {
                (full, full_lines, full_text_width, surface_width)
            } else {
                let target_available = (target as f32 - 2.0 * padding).max(1.0);
                let shaped = self.shape_aligned(text, metrics, target_available, family, align);
                let (lines, text_width) = measure(&shaped);
                (shaped, lines, text_width, target)
            }
        } else {
            (full, full_lines, full_text_width, surface_width)
        };

        let height = (lines as f32 * size * 1.25 + 2.0 * padding)
            .ceil()
            .max(source.height() as f32) as u32;
        if height > surface_height {
            return Ok(None);
        }
        let x = source
            .center_x()
            .saturating_sub(card_width / 2)
            .min(surface_width - card_width);
        let y = if source.y().saturating_add(height) <= surface_height {
            source.y()
        } else {
            surface_height - height
        };
        Ok(Some(CardLayout {
            rect: pixel_rect(x, y, card_width, height)?,
            padding,
            fit: CardTextFit {
                buffer,
                lines,
                width: text_width,
                size,
                complete: true,
            },
        }))
    }

    /// Padding is capped relative to the OCR box. A fixed padding larger than
    /// a short box would leave no line height and force the font to its floor.
    fn fit_card_text(
        &mut self,
        text: &str,
        style: &OverlayStyle,
        available_width: f32,
        available_height: f32,
    ) -> Result<CardTextFit, OverlayError> {
        let floor = in_place_font_floor(style, available_height);
        let mut size = in_place_font_size(style, available_height).max(floor);
        loop {
            let mut candidate = style.clone();
            candidate.font_size = size;
            let line_height = size * 1.25;
            let max_lines = (available_height / line_height).floor().max(1.0) as usize;
            let family = resolved_family(&self.font_system, &candidate);
            let metrics = Metrics::new(size, line_height);
            let align = cosmic_align(style.text_align);
            let buffer = self.shape_aligned(text, metrics, available_width, family, align);
            let (lines, width) = measure(&buffer);
            if lines <= max_lines && lines as f32 * line_height <= available_height + 0.5 {
                return Ok(CardTextFit {
                    buffer,
                    lines,
                    width,
                    size,
                    complete: true,
                });
            }
            if size <= floor + f32::EPSILON {
                let fitted =
                    self.shape_fitted_aligned(text, &candidate, available_width, max_lines, align)?;
                return Ok(CardTextFit {
                    buffer: fitted.0,
                    lines: fitted.1,
                    width: fitted.2,
                    size,
                    complete: false,
                });
            }
            size = (size - 2.0).max(floor);
        }
    }

    /// Shapes `text`, truncating it with an ellipsis when it needs more than
    /// `max_lines`. Returns the buffer, its line count, and its widest line.
    fn shape_fitted(
        &mut self,
        text: &str,
        style: &OverlayStyle,
        available_width: f32,
        max_lines: usize,
    ) -> Result<(Buffer, usize, f32), OverlayError> {
        self.shape_fitted_aligned(
            text,
            style,
            available_width,
            max_lines,
            cosmic_align(style.text_align),
        )
    }

    fn shape_fitted_aligned(
        &mut self,
        text: &str,
        style: &OverlayStyle,
        available_width: f32,
        max_lines: usize,
        align: Option<Align>,
    ) -> Result<(Buffer, usize, f32), OverlayError> {
        if align.is_none() {
            self.ensure_shape_signature(style, available_width);
            if let Some(cached) = self.shapes.get(text, max_lines) {
                return Ok((cached.buffer, cached.lines, cached.width));
            }
        }

        let family = resolved_family(&self.font_system, style);
        let metrics = Metrics::new(style.font_size, style.font_size * 1.25);
        let buffer = self.shape_aligned(text, metrics, available_width, family, align);
        let (lines, width) = measure(&buffer);
        let (buffer, lines, width) = if lines <= max_lines {
            (buffer, lines, width)
        } else {
            let chars: Vec<char> = text.chars().collect();
            let mut low = 1usize;
            let mut high = chars.len();
            let mut best = 0usize;
            while low <= high {
                let mid = (low + high) / 2;
                let candidate = truncate_with_ellipsis(&chars, mid);
                let shaped =
                    self.shape_aligned(&candidate, metrics, available_width, family, align);
                if measure(&shaped).0 <= max_lines {
                    best = mid;
                    low = mid + 1;
                } else {
                    high = mid - 1;
                }
            }
            let best = best.max(1);
            let candidate = truncate_with_ellipsis(&chars, best);
            let shaped = self.shape_aligned(&candidate, metrics, available_width, family, align);
            let (lines, width) = measure(&shaped);
            (shaped, lines, width)
        };

        if align.is_none() {
            self.shapes.insert(
                text.to_owned(),
                max_lines,
                CachedShape {
                    buffer: buffer.clone(),
                    lines,
                    width,
                },
            );
        }
        Ok((buffer, lines, width))
    }

    /// Measures a standalone text block for the history reader.
    fn measure_block(
        &mut self,
        text: &str,
        style: &OverlayStyle,
        available_width: f32,
        max_lines: usize,
    ) -> Result<u32, OverlayError> {
        let (_, lines, _) = self.shape_fitted(text, style, available_width, max_lines)?;
        Ok(lines as u32)
    }

    /// Draws a standalone text block at a pixel origin without panel chrome.
    fn draw_block(
        &mut self,
        target: &mut Pixmap,
        text: &str,
        style: &OverlayStyle,
        available_width: f32,
        max_lines: usize,
        origin_x: i32,
        origin_y: i32,
    ) -> Result<u32, OverlayError> {
        let (mut buffer, lines, _) = self.shape_fitted(text, style, available_width, max_lines)?;
        let [r, g, b, a] = style.text_color.0;
        draw_buffer_at(
            &mut self.font_system,
            &mut self.swash,
            target,
            &mut buffer,
            origin_x,
            origin_y,
            [r, g, b],
            a,
        );
        Ok(lines as u32)
    }

    fn ensure_shape_signature(&mut self, style: &OverlayStyle, available_width: f32) {
        let signature = ShapeSignature {
            font_size_bits: style.font_size.to_bits(),
            font_family: style.font_family.clone(),
            available_width_bits: available_width.to_bits(),
        };
        if self.shape_signature.as_ref() != Some(&signature) {
            self.shapes.clear();
            self.shape_signature = Some(signature);
        }
    }

    fn shape_aligned(
        &mut self,
        text: &str,
        metrics: Metrics,
        available_width: f32,
        family: Family<'_>,
        align: Option<Align>,
    ) -> Buffer {
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_size(Some(available_width), None);
        buffer.set_text(text, &Attrs::new().family(family), Shaping::Advanced, align);
        buffer.shape_until_scroll(&mut self.font_system, false);
        buffer
    }
}

fn cosmic_align(align: TextAlign) -> Option<Align> {
    match align {
        TextAlign::Left => None,
        TextAlign::Center => Some(Align::Center),
        TextAlign::Right => Some(Align::Right),
    }
}

fn history_style(style: &OverlayStyle, size_factor: f32, alpha: u8) -> OverlayStyle {
    let mut styled = style.clone();
    styled.font_size = (style.font_size * size_factor).max(1.0);
    styled.text_color = Rgba([
        style.text_color.0[0],
        style.text_color.0[1],
        style.text_color.0[2],
        alpha,
    ]);
    styled
}

fn history_line_height(style: &OverlayStyle) -> f32 {
    style.font_size * 1.25
}

/// Renders one page of the fullscreen translation-history reader.
///
/// The panel is centered by the session; this function returns its pixel
/// buffer plus the page bounds measured from the shaped rows. `first` is
/// clamped to the newest page.
pub fn render_history(
    renderer: &mut TextRenderer,
    entries: &[HistoryEntry],
    style: &OverlayStyle,
    language: Language,
    first: usize,
    output_width: u32,
    output_height: u32,
) -> Result<RenderedHistory, OverlayError> {
    if output_width == 0 || output_height == 0 {
        return Err(OverlayError::Render("output size is zero".into()));
    }
    style.validate()?;
    let margin = (style.font_size * 1.2).round().max(8.0) as u32;
    let available_width = output_width.saturating_sub(margin.saturating_mul(2)).max(1);
    let width = style.max_width_px.min(available_width).max(1);
    let padding = style.padding.max(0.0);
    let content_width = width as f32 - 2.0 * padding;
    if content_width <= 1.0 {
        return Err(OverlayError::Render("padding leaves no text width".into()));
    }
    let max_height = output_height
        .saturating_sub(margin.saturating_mul(2))
        .max(1);
    let max_content_height = max_height
        .saturating_sub((2.0 * padding).round().max(0.0) as u32)
        .max(1);

    let title_style = history_style(style, 1.0, style.text_color.0[3]);
    let source_alpha = (f32::from(style.text_color.0[3]) * style.previous_alpha.clamp(0.45, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8;
    let source_style = history_style(style, 0.75, source_alpha);
    let meta_alpha = (u32::from(style.text_color.0[3]) * 7 / 10) as u8;
    let meta_style = history_style(style, 0.6, meta_alpha);
    let mut failure_style = meta_style.clone();
    failure_style.text_color = Rgba([255, 200, 100, meta_alpha.max(180)]);

    let title_height = history_line_height(&title_style);
    let meta_height = history_line_height(&meta_style);
    let gap = style.font_size * 0.25;
    let header_height = title_height + gap + meta_height;
    let footer_height = meta_height;
    let fixed_height = header_height + gap + footer_height + gap;
    let rows_budget = max_content_height
        .saturating_sub(fixed_height.ceil() as u32)
        .max(1);

    let mut row_heights = Vec::with_capacity(entries.len());
    for entry in entries {
        let mut height = 0.0f32;
        match entry.state() {
            HistoryState::Ready => {
                let translation = entry.translation().unwrap_or_default();
                let lines = renderer.measure_block(
                    translation,
                    &title_style,
                    content_width,
                    HISTORY_TRANSLATION_LINES,
                )?;
                height += lines as f32 * title_height;
                height += gap * 0.5;
                let lines = renderer.measure_block(
                    entry.source(),
                    &source_style,
                    content_width,
                    HISTORY_SOURCE_LINES,
                )?;
                height += lines as f32 * history_line_height(&source_style);
            }
            HistoryState::Pending => {
                let lines = renderer.measure_block(
                    entry.source(),
                    &title_style,
                    content_width,
                    HISTORY_SOURCE_LINES,
                )?;
                height += lines as f32 * title_height;
                height += gap * 0.5;
                let lines = renderer.measure_block(
                    Key::HistoryPending.text(language),
                    &meta_style,
                    content_width,
                    1,
                )?;
                height += lines as f32 * meta_height;
            }
            HistoryState::Failed => {
                let lines = renderer.measure_block(
                    entry.source(),
                    &title_style,
                    content_width,
                    HISTORY_SOURCE_LINES,
                )?;
                height += lines as f32 * title_height;
                height += gap * 0.5;
                let lines = renderer.measure_block(
                    Key::HistoryFailed.text(language),
                    &failure_style,
                    content_width,
                    1,
                )?;
                height += lines as f32 * meta_height;
            }
        }
        height += gap;
        row_heights.push(height.ceil().max(1.0) as u32);
    }

    let max_first = crate::history::max_first(&row_heights, rows_budget);
    let first = first.min(max_first);
    let (start, end) = crate::history::visible_range(&row_heights, first, rows_budget);
    let visible = end.saturating_sub(start);

    let page_span = visible.max(1);
    let page = first / page_span + 1;
    let pages = max_first / page_span + 1;
    let page_text = Key::HistoryPage.format(
        language,
        &[
            ("page", &page.to_string()),
            ("pages", &pages.to_string()),
            ("count", &entries.len().to_string()),
        ],
    );

    let rows_height: u32 = row_heights[start..end].iter().sum();
    let empty_text = Key::HistoryEmpty.text(language);
    let empty_lines = if entries.is_empty() {
        renderer.measure_block(empty_text, &title_style, content_width, 2)?
    } else {
        0
    };
    let empty_height = if entries.is_empty() {
        empty_lines as f32 * title_height
    } else {
        0.0
    };
    let content_height =
        header_height + gap + rows_height as f32 + empty_height + gap + footer_height;
    let panel_height = ((2.0 * padding) + content_height)
        .ceil()
        .clamp(1.0, max_height as f32) as u32;

    let mut pixmap = render_background(style, width, panel_height)?;
    let padding_i = padding.round() as i32;
    let mut y = padding;
    let lines = renderer.draw_block(
        &mut pixmap,
        Key::HistoryTitle.text(language),
        &title_style,
        content_width,
        1,
        padding_i,
        y.round() as i32,
    )?;
    y += lines as f32 * title_height;
    y += gap;
    let lines = renderer.draw_block(
        &mut pixmap,
        &page_text,
        &meta_style,
        content_width,
        1,
        padding_i,
        y.round() as i32,
    )?;
    y += lines as f32 * meta_height;
    y += gap;

    if entries.is_empty() {
        renderer.draw_block(
            &mut pixmap,
            empty_text,
            &title_style,
            content_width,
            2,
            padding_i,
            y.round() as i32,
        )?;
    } else {
        for entry in &entries[start..end] {
            match entry.state() {
                HistoryState::Ready => {
                    let translation = entry.translation().unwrap_or_default();
                    let lines = renderer.draw_block(
                        &mut pixmap,
                        translation,
                        &title_style,
                        content_width,
                        HISTORY_TRANSLATION_LINES,
                        padding_i,
                        y.round() as i32,
                    )?;
                    y += lines as f32 * title_height;
                    y += gap * 0.5;
                    let lines = renderer.draw_block(
                        &mut pixmap,
                        entry.source(),
                        &source_style,
                        content_width,
                        HISTORY_SOURCE_LINES,
                        padding_i,
                        y.round() as i32,
                    )?;
                    y += lines as f32 * history_line_height(&source_style);
                }
                HistoryState::Pending => {
                    let lines = renderer.draw_block(
                        &mut pixmap,
                        entry.source(),
                        &title_style,
                        content_width,
                        HISTORY_SOURCE_LINES,
                        padding_i,
                        y.round() as i32,
                    )?;
                    y += lines as f32 * title_height;
                    y += gap * 0.5;
                    let lines = renderer.draw_block(
                        &mut pixmap,
                        Key::HistoryPending.text(language),
                        &meta_style,
                        content_width,
                        1,
                        padding_i,
                        y.round() as i32,
                    )?;
                    y += lines as f32 * meta_height;
                }
                HistoryState::Failed => {
                    let lines = renderer.draw_block(
                        &mut pixmap,
                        entry.source(),
                        &title_style,
                        content_width,
                        HISTORY_SOURCE_LINES,
                        padding_i,
                        y.round() as i32,
                    )?;
                    y += lines as f32 * title_height;
                    y += gap * 0.5;
                    let lines = renderer.draw_block(
                        &mut pixmap,
                        Key::HistoryFailed.text(language),
                        &failure_style,
                        content_width,
                        1,
                        padding_i,
                        y.round() as i32,
                    )?;
                    y += lines as f32 * meta_height;
                }
            }
            y += gap;
        }
    }

    let footer_y = panel_height as f32 - padding - meta_height;
    renderer.draw_block(
        &mut pixmap,
        Key::HistoryCloseHint.text(language),
        &meta_style,
        content_width,
        1,
        padding_i,
        footer_y.max(0.0).round() as i32,
    )?;

    Ok(RenderedHistory {
        width,
        height: panel_height,
        pixels: pixmap.data().to_vec(),
        first,
        visible,
        max_first,
        total: entries.len(),
        row_heights,
    })
}

fn render_background(
    style: &OverlayStyle,
    width: u32,
    height: u32,
) -> Result<Pixmap, OverlayError> {
    let mut pixmap = Pixmap::new(width, height)
        .ok_or_else(|| OverlayError::Render("could not allocate background pixmap".into()))?;
    let background = style.background.0;
    if background[3] > 0 {
        let paint = {
            let mut paint = Paint::default();
            paint.set_color_rgba8(background[0], background[1], background[2], background[3]);
            paint.anti_alias = true;
            paint
        };
        let path = rounded_rect(width as f32, height as f32, style.corner_radius)
            .ok_or_else(|| OverlayError::Render("could not build background path".into()))?;
        pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            None,
        );
    }
    Ok(pixmap)
}

fn copy_slot_from_background(
    panel: &mut Pixmap,
    background: &Pixmap,
    layout: &PanelLayout,
    slot: u32,
) {
    let top = layout
        .slot_top(slot)
        .floor()
        .clamp(0.0, layout.height as f32) as usize;
    let bottom = (layout.slot_top(slot) + layout.slot_height(slot))
        .ceil()
        .clamp(0.0, layout.height as f32) as usize;
    let stride = layout.width as usize * 4;
    let start = top * stride;
    let end = (bottom * stride).min(panel.data().len());
    panel.data_mut()[start..end].copy_from_slice(&background.data()[start..end]);
}

fn draw_slot(
    font_system: &mut FontSystem,
    swash: &mut SwashCache,
    panel: &mut Pixmap,
    layout: &PanelLayout,
    slot: usize,
    shaped: ShapedText,
    text_color: [u8; 4],
) {
    let ShapedText { mut buffer, alpha } = shaped;
    let origin_x = layout.padding.round() as i32;
    let origin_y = layout.slot_top(slot as u32).round() as i32;
    draw_buffer_at(
        font_system,
        swash,
        panel,
        &mut buffer,
        origin_x,
        origin_y,
        [text_color[0], text_color[1], text_color[2]],
        alpha,
    );
}

/// Composites a shaped buffer into a premultiplied RGBA pixmap at an origin.
fn draw_buffer_at(
    font_system: &mut FontSystem,
    swash: &mut SwashCache,
    panel: &mut Pixmap,
    buffer: &mut Buffer,
    origin_x: i32,
    origin_y: i32,
    rgb: [u8; 3],
    alpha: u8,
) {
    let width = panel.width() as i32;
    let height = panel.height() as i32;
    let color = Color::rgba(rgb[0], rgb[1], rgb[2], alpha);
    let pixels = panel.data_mut();
    buffer.draw(font_system, swash, color, |x, y, w, h, color| {
        for dy in 0..h as i32 {
            for dx in 0..w as i32 {
                let px = x + dx + origin_x;
                let py = y + dy + origin_y;
                if px < 0 || py < 0 || px >= width || py >= height {
                    continue;
                }
                let mask = u32::from(color.a());
                if mask == 0 {
                    continue;
                }
                let source_alpha = mask * u32::from(alpha) / 255;
                let source_r = u32::from(color.r()) * source_alpha / 255;
                let source_g = u32::from(color.g()) * source_alpha / 255;
                let source_b = u32::from(color.b()) * source_alpha / 255;
                let index = ((py as u32 * width as u32 + px as u32) * 4) as usize;
                let inverse = 255 - source_alpha;
                let destination_alpha = u32::from(pixels[index + 3]);
                pixels[index] = (source_r + u32::from(pixels[index]) * inverse / 255) as u8;
                pixels[index + 1] = (source_g + u32::from(pixels[index + 1]) * inverse / 255) as u8;
                pixels[index + 2] = (source_b + u32::from(pixels[index + 2]) * inverse / 255) as u8;
                pixels[index + 3] = (source_alpha + destination_alpha * inverse / 255) as u8;
            }
        }
    });
}

fn resolved_family<'a>(font_system: &FontSystem, style: &'a OverlayStyle) -> Family<'a> {
    let Some(name) = style.font_family.as_deref() else {
        return Family::SansSerif;
    };
    let query = fontdb::Query {
        families: &[Family::Name(name)],
        ..Default::default()
    };
    if font_system.db().query(&query).is_some() {
        Family::Name(name)
    } else {
        Family::SansSerif
    }
}

fn entry_text<'a>(entry: &'a PanelEntry, style: &OverlayStyle) -> Option<(&'a str, u8)> {
    if entry.is_placeholder() {
        match style.placeholder {
            PlaceholderMode::Source => non_empty(entry.text()).map(|text| (text, 255)),
            PlaceholderMode::Dots => Some(("…", 255)),
            PlaceholderMode::None => None,
        }
    } else {
        non_empty(entry.text()).map(|text| (text, 255))
    }
}

fn non_empty(text: &str) -> Option<&str> {
    let trimmed = text.trim();
    (!trimmed.is_empty()).then_some(trimmed)
}

fn measure(buffer: &Buffer) -> (usize, f32) {
    let mut lines = 0;
    let mut width = 0.0f32;
    for run in buffer.layout_runs() {
        lines += 1;
        width = width.max(run.line_w);
    }
    (lines, width)
}

fn truncate_with_ellipsis(chars: &[char], count: usize) -> String {
    let mut text: String = chars.iter().take(count).collect();
    text.push('…');
    text
}

/// Convenience wrapper for one-off single-line renders.
pub fn render_text(
    text: &str,
    style: &OverlayStyle,
    output_width: u32,
) -> Result<RenderedOverlay, OverlayError> {
    TextRenderer::new().render(text, style, output_width)
}

/// Convenience wrapper for one-off panel renders.
pub fn render_panel(
    panel: &PanelContent,
    style: &OverlayStyle,
    output_width: u32,
) -> Result<RenderedOverlay, OverlayError> {
    TextRenderer::new().render_panel(panel, style, output_width)
}

fn clip_in_place_rect(source: PixelRect, width: u32, height: u32) -> Option<PixelRect> {
    let left = source.x().min(width.saturating_sub(1));
    let top = source.y().min(height.saturating_sub(1));
    let right = source.right().min(width);
    let bottom = source.bottom().min(height);
    if right <= left || bottom <= top {
        return None;
    }
    PixelRect::new(left, top, right - left, bottom - top).ok()
}

fn pixel_rect(x: u32, y: u32, width: u32, height: u32) -> Result<PixelRect, OverlayError> {
    PixelRect::new(x, y, width, height)
        .map_err(|_| OverlayError::Render("card rectangle is invalid".into()))
}

fn in_place_padding(style: &OverlayStyle, width: u32, height: u32) -> f32 {
    style
        .padding
        .max(0.0)
        .min(width as f32 * 0.08)
        .min(height as f32 * 0.06)
        .min((width.saturating_sub(1)) as f32 / 2.0)
        .min((height.saturating_sub(1)) as f32 / 2.0)
}

/// In-place cards replace text whose size follows the game, not the panel
/// setting. Use the card height as the target while limiting growth so a tall
/// box does not look oversized. Never shrink below what the configured text
/// size allows, unless the card itself is shorter than one line.
fn in_place_font_floor(style: &OverlayStyle, available_height: f32) -> f32 {
    (available_height / 1.25).min(style.font_size).max(10.0)
}

fn in_place_font_size(style: &OverlayStyle, available_height: f32) -> f32 {
    in_place_font_floor(style, available_height)
        .max((available_height / 1.25).min(style.font_size * 1.5))
}

fn default_render_height(style: &OverlayStyle, output_width: u32) -> Result<u32, OverlayError> {
    let maximum = PanelLayout::new(style, output_width)?;
    let line_height = style.font_size * 1.25;
    let extra_lines = DEFAULT_CURRENT_SLOT_LINES.saturating_sub(style.slot_lines.max(1) as usize);
    let extra = (extra_lines as f32 * line_height).ceil() as u32;
    Ok(maximum.height.saturating_add(extra).max(1))
}

fn rounded_rect(width: f32, height: f32, radius: f32) -> Option<tiny_skia::Path> {
    let radius = radius.max(0.0).min(width / 2.0).min(height / 2.0);
    if radius <= 0.0 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(
            0.0, 0.0, width, height,
        )?));
    }
    let mut builder = PathBuilder::new();
    builder.move_to(radius, 0.0);
    builder.line_to(width - radius, 0.0);
    builder.quad_to(width, 0.0, width, radius);
    builder.line_to(width, height - radius);
    builder.quad_to(width, height, width - radius, height);
    builder.line_to(radius, height);
    builder.quad_to(0.0, height, 0.0, height - radius);
    builder.line_to(0.0, radius);
    builder.quad_to(0.0, 0.0, radius, 0.0);
    builder.close();
    builder.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use overglot_core::{InPlaceBlock, PixelRect};

    #[test]
    fn font_families_are_deduplicated_case_insensitively_and_sorted() {
        assert_eq!(
            normalize_families([
                "Noto Sans",
                "  noto sans  ",
                "Arial",
                "",
                "ARIAL",
                "DejaVu Sans",
            ]),
            vec![
                "Arial".to_owned(),
                "DejaVu Sans".to_owned(),
                "Noto Sans".to_owned(),
            ]
        );
    }

    #[test]
    fn system_font_families_are_listed_once_and_sorted() {
        let families = font_families();
        assert!(!families.is_empty());
        assert!(
            families
                .windows(2)
                .all(|pair| { pair[0].to_lowercase() < pair[1].to_lowercase() })
        );
    }

    fn test_style() -> OverlayStyle {
        OverlayStyle {
            font_size: 20.0,
            max_width_px: 400,
            history_slots: 2,
            slot_lines: 2,
            padding: 8.0,
            ..OverlayStyle::default()
        }
    }

    fn panel_text_bounds(align: TextAlign) -> (u32, u32) {
        let mut renderer = TextRenderer::new();
        let mut style = test_style();
        style.text_align = align;
        style.background = Rgba([0, 0, 0, 255]);
        style.text_color = Rgba([255, 255, 255, 255]);
        let content = PanelContent::new(vec![PanelEntry::current("Я")]);
        let rendered = renderer.render_panel(&content, &style, 400).unwrap();

        let mut min_x = rendered.width;
        let mut max_x = 0;
        for y in 0..rendered.height {
            for x in 0..rendered.width {
                let index = ((y * rendered.width + x) * 4) as usize;
                if &rendered.pixels[index..index + 3] != &[0, 0, 0] {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        (min_x, max_x)
    }

    #[test]
    fn panel_lines_follow_text_alignment() {
        let (left_min, left_max) = panel_text_bounds(TextAlign::Left);
        let (center_min, center_max) = panel_text_bounds(TextAlign::Center);
        let (right_min, right_max) = panel_text_bounds(TextAlign::Right);

        assert!(
            left_max + 100 < center_min,
            "left/center bounds: {left_min}..{left_max} / {center_min}..{center_max}"
        );
        assert!(
            center_max + 100 < right_min,
            "center/right bounds: {center_min}..{center_max} / {right_min}..{right_max}"
        );
    }

    #[test]
    fn in_place_render_draws_opaque_cards_and_transparent_gaps() {
        let mut renderer = TextRenderer::new();
        let mut scratch = InPlaceScratch::default();
        let mut style = test_style();
        style.background = Rgba([10, 20, 30, 80]);
        let content = InPlaceContent::new(vec![
            InPlaceBlock::new("Имя", PixelRect::new(10, 10, 80, 30).unwrap()).unwrap(),
            InPlaceBlock::new("Уровень", PixelRect::new(120, 60, 60, 30).unwrap()).unwrap(),
        ]);

        let render = renderer
            .render_in_place_into(&content, &style, 200, 100, &mut scratch)
            .unwrap();

        assert_eq!((render.width, render.height), (200, 100));
        let pixels = scratch.pixels().unwrap();
        let pixel = |x: u32, y: u32| {
            let index = ((y * 200 + x) * 4) as usize;
            &pixels[index..index + 4]
        };
        assert_eq!(pixel(10, 10), &[10, 20, 30, 255]);
        assert_eq!(pixel(89, 39), &[10, 20, 30, 255]);
        assert_eq!(pixel(100, 50)[3], 0);
    }

    #[test]
    fn in_place_draws_the_previous_card_semi_transparent() {
        let mut renderer = TextRenderer::new();
        let mut scratch = InPlaceScratch::default();
        let mut style = test_style();
        style.background = Rgba([10, 20, 30, 80]);
        style.previous_alpha = 0.5;
        let content = InPlaceContent::new(vec![
            InPlaceBlock::new("Сейчас", PixelRect::new(10, 60, 100, 30).unwrap()).unwrap(),
        ])
        .with_previous(
            InPlaceBlock::new("Было", PixelRect::new(10, 10, 100, 30).unwrap()).unwrap(),
        );

        renderer
            .render_in_place_into(&content, &style, 200, 100, &mut scratch)
            .unwrap();

        let pixels = scratch.pixels().unwrap();
        let alpha = |x: u32, y: u32| pixels[((y * 200 + x) * 4 + 3) as usize];
        assert_eq!(alpha(10, 10), 128);
        assert_eq!(alpha(10, 60), 255);
    }

    #[test]
    fn in_place_previous_alpha_overrides_the_style() {
        let mut renderer = TextRenderer::new();
        let mut scratch = InPlaceScratch::default();
        let mut style = test_style();
        style.background = Rgba([10, 20, 30, 80]);
        style.previous_alpha = 0.5;
        let content = InPlaceContent::new(vec![
            InPlaceBlock::new("Сейчас", PixelRect::new(10, 60, 100, 30).unwrap()).unwrap(),
        ])
        .with_previous(InPlaceBlock::new("Было", PixelRect::new(10, 10, 100, 30).unwrap()).unwrap())
        .with_previous_alpha(0.25);

        renderer
            .render_in_place_into(&content, &style, 200, 100, &mut scratch)
            .unwrap();

        let pixels = scratch.pixels().unwrap();
        let alpha = |x: u32, y: u32| pixels[((y * 200 + x) * 4 + 3) as usize];
        assert_eq!(alpha(10, 10), 64);
    }

    #[test]
    fn in_place_previous_is_drawn_over_the_current_card() {
        let mut renderer = TextRenderer::new();
        let mut scratch = InPlaceScratch::default();
        let mut style = test_style();
        style.background = Rgba([10, 20, 30, 80]);
        style.previous_alpha = 0.5;
        let current =
            InPlaceBlock::new("Сейчас", PixelRect::new(10, 10, 100, 30).unwrap()).unwrap();
        let without_previous = InPlaceContent::new(vec![current.clone()]);
        let with_previous = without_previous
            .clone()
            .with_previous(InPlaceBlock::new("Было", current.rect()).unwrap());

        renderer
            .render_in_place_into(&without_previous, &style, 200, 100, &mut scratch)
            .unwrap();
        let without = scratch.pixels().unwrap().to_vec();
        renderer
            .render_in_place_into(&with_previous, &style, 200, 100, &mut scratch)
            .unwrap();
        let with = scratch.pixels().unwrap();

        assert_ne!(without, with);
    }

    #[test]
    fn in_place_grown_card_clamps_inside_the_surface() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let source = PixelRect::new(540, 40, 60, 30).unwrap();

        let layout = renderer
            .layout_in_place_block(
                "Девушка с короткими волосами",
                &style,
                source,
                600,
                200,
                true,
            )
            .unwrap()
            .unwrap();

        assert!(layout.fit.complete);
        assert!(layout.rect.width() > source.width());
        assert_eq!(
            layout.rect.x() + layout.rect.width(),
            600,
            "the card must be clamped to the right edge"
        );
    }

    #[test]
    fn in_place_grown_card_shifts_up_at_the_bottom_edge() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let source = PixelRect::new(250, 150, 100, 30).unwrap();

        let layout = renderer
            .layout_in_place_block(
                "Девушка с короткими волосами и очень длинной причёской, которая не помещается в блок",
                &style,
                source,
                400,
                200,
                true,
            )
            .unwrap()
            .unwrap();

        assert!(layout.fit.complete);
        assert!(layout.rect.height() > source.height());
        assert!(layout.rect.y() < source.y());
        assert_eq!(layout.rect.y() + layout.rect.height(), 200);
    }

    #[test]
    fn in_place_unfit_translation_falls_back_to_ellipsis_inside_the_surface() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let source = PixelRect::new(10, 10, 40, 16).unwrap();

        let layout = renderer
            .layout_in_place_block(
                "Девушка с короткими волосами и очень длинной причёской, которая не помещается в блок",
                &style,
                source,
                100,
                30,
                true,
            )
            .unwrap()
            .unwrap();

        assert!(!layout.fit.complete);
        assert_eq!(layout.rect.x(), 0);
        assert_eq!(layout.rect.y(), 0);
        assert_eq!(layout.rect.width(), 100);
        assert_eq!(layout.rect.height(), 30);
    }

    #[test]
    fn in_place_render_draws_a_grown_card_below_the_source() {
        let mut renderer = TextRenderer::new();
        let mut scratch = InPlaceScratch::default();
        let mut style = test_style();
        style.background = Rgba([10, 20, 30, 255]);
        let content = InPlaceContent::new(vec![
            InPlaceBlock::new(
                "Девушка с короткими волосами и очень длинной причёской, которая не помещается в блок",
                PixelRect::new(10, 10, 100, 30).unwrap(),
            )
            .unwrap(),
        ]);

        renderer
            .render_in_place_into(&content, &style, 400, 200, &mut scratch)
            .unwrap();

        let pixels = scratch.pixels().unwrap();
        let alpha = |x: u32, y: u32| pixels[((y * 400 + x) * 4 + 3) as usize];
        assert_eq!(alpha(10, 50), 255, "the grown card must cover this area");
        assert_eq!(
            alpha(10, 9),
            0,
            "the card must still start at the source top"
        );
    }

    #[test]
    fn in_place_previous_card_keeps_its_source_box() {
        let mut renderer = TextRenderer::new();
        let mut scratch = InPlaceScratch::default();
        let mut style = test_style();
        style.background = Rgba([10, 20, 30, 255]);
        style.previous_alpha = 0.5;
        let content = InPlaceContent::new(vec![
            InPlaceBlock::new("Сейчас", PixelRect::new(10, 100, 100, 30).unwrap()).unwrap(),
        ])
        .with_previous(
            InPlaceBlock::new(
                "Девушка с короткими волосами и очень длинной причёской",
                PixelRect::new(10, 10, 100, 30).unwrap(),
            )
            .unwrap(),
        );

        renderer
            .render_in_place_into(&content, &style, 400, 200, &mut scratch)
            .unwrap();

        let pixels = scratch.pixels().unwrap();
        let alpha = |x: u32, y: u32| pixels[((y * 400 + x) * 4 + 3) as usize];
        assert_eq!(alpha(10, 10), 128);
        assert_eq!(alpha(200, 20), 0, "the previous card must not grow");
    }

    #[test]
    fn short_in_place_cards_do_not_collapse_to_the_font_floor() {
        let mut renderer = TextRenderer::new();
        let style = OverlayStyle {
            font_size: 28.0,
            padding: 12.0,
            ..test_style()
        };
        let padding = in_place_padding(&style, 180, 40);
        let fit = renderer
            .fit_card_text(
                "Короткая реплика",
                &style,
                180.0 - 2.0 * padding,
                40.0 - 2.0 * padding,
            )
            .unwrap();
        assert!(
            fit.size >= 24.0,
            "a 40 px card must keep a readable font, fitted {} px",
            fit.size
        );
    }

    #[test]
    fn tall_in_place_cards_use_a_larger_font() {
        let mut renderer = TextRenderer::new();
        let style = OverlayStyle {
            font_size: 28.0,
            padding: 12.0,
            ..test_style()
        };
        let padding = in_place_padding(&style, 600, 68);
        let fit = renderer
            .fit_card_text(
                "Короткая реплика",
                &style,
                600.0 - 2.0 * padding,
                68.0 - 2.0 * padding,
            )
            .unwrap();
        assert!(
            fit.size > style.font_size,
            "a tall card should use the space, got {} px",
            fit.size
        );
        assert!(fit.complete, "the short text must not be truncated");
    }

    #[test]
    fn in_place_fit_reports_whether_the_full_text_fits() {
        let mut renderer = TextRenderer::new();
        let style = test_style();

        let fitting = renderer
            .fit_card_text("Короткая реплика", &style, 300.0, 40.0)
            .unwrap();
        assert!(fitting.complete);

        let truncated = renderer
            .fit_card_text(
                "Девушка с короткими волосами и очень длинной причёской",
                &style,
                60.0,
                20.0,
            )
            .unwrap();
        assert!(!truncated.complete);
    }

    #[test]
    fn in_place_overflowing_card_grows_in_both_directions() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let source = PixelRect::new(150, 40, 100, 30).unwrap();

        let layout = renderer
            .layout_in_place_block(
                "Девушка с короткими волосами и очень длинной причёской, которая не помещается в блок",
                &style,
                source,
                400,
                200,
                true,
            )
            .unwrap()
            .unwrap();

        assert!(layout.fit.complete, "the full translation must fit");
        assert!(
            layout.rect.width() > source.width(),
            "the card must widen, got {} px",
            layout.rect.width()
        );
        assert!(
            layout.rect.height() > source.height(),
            "the card must become taller, got {} px",
            layout.rect.height()
        );
        assert!(layout.rect.x() + layout.rect.width() <= 400);
        assert!(layout.rect.y() + layout.rect.height() <= 200);
    }

    #[test]
    fn in_place_grown_card_widens_around_the_source_center() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let source = PixelRect::new(250, 40, 100, 30).unwrap();

        let layout = renderer
            .layout_in_place_block(
                "Девушка с короткими волосами",
                &style,
                source,
                600,
                200,
                true,
            )
            .unwrap()
            .unwrap();

        assert!(layout.fit.complete);
        assert!(layout.rect.width() > source.width());
        assert_eq!(layout.rect.height(), source.height());
        assert!(
            layout.rect.center_x().abs_diff(source.center_x()) <= 1,
            "card center {} must follow source center {}",
            layout.rect.center_x(),
            source.center_x()
        );
    }

    fn in_place_margins(align: TextAlign) -> (u32, u32) {
        let mut renderer = TextRenderer::new();
        let mut scratch = InPlaceScratch::default();
        let mut style = test_style();
        style.text_align = align;
        style.background = Rgba([10, 20, 30, 255]);
        style.text_color = Rgba([255, 255, 255, 255]);
        let content = InPlaceContent::new(vec![
            InPlaceBlock::new("Я", PixelRect::new(0, 0, 400, 80).unwrap()).unwrap(),
        ]);

        renderer
            .render_in_place_into(&content, &style, 400, 80, &mut scratch)
            .unwrap();

        let pixels = scratch.pixels().unwrap();
        let mut min_x = 400u32;
        let mut max_x = 0u32;
        for y in 0..80 {
            for x in 0..400 {
                let index = ((y * 400 + x) * 4) as usize;
                if &pixels[index..index + 3] != &[10, 20, 30] {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }
        (min_x, 399 - max_x)
    }

    #[test]
    fn in_place_card_text_is_centered() {
        let (left, right) = in_place_margins(TextAlign::Center);
        assert!(
            left.abs_diff(right) < 30,
            "text should be centered, left margin {left}, right margin {right}"
        );
    }

    #[test]
    fn in_place_card_text_follows_left_and_right_alignment() {
        let (left_margin, right_margin) = in_place_margins(TextAlign::Left);
        assert!(
            left_margin + 100 < right_margin,
            "left alignment margins: {left_margin} / {right_margin}"
        );

        let (left_margin, right_margin) = in_place_margins(TextAlign::Right);
        assert!(
            right_margin + 100 < left_margin,
            "right alignment margins: {left_margin} / {right_margin}"
        );
    }

    #[test]
    fn in_place_render_clamps_cards_to_the_surface() {
        let mut renderer = TextRenderer::new();
        let mut scratch = InPlaceScratch::default();
        let style = test_style();
        let content = InPlaceContent::new(vec![
            InPlaceBlock::new(
                "длинный текст для переноса и уменьшения",
                PixelRect::new(180, 80, 80, 60).unwrap(),
            )
            .unwrap(),
        ]);

        let render = renderer
            .render_in_place_into(&content, &style, 200, 100, &mut scratch)
            .unwrap();

        assert_eq!((render.width, render.height), (200, 100));
        let pixels = scratch.pixels().unwrap();
        let last = ((99 * 200 + 199) * 4) as usize;
        assert_eq!(pixels[last + 3], 255);
    }

    #[test]
    fn shaped_cache_reuses_a_repeated_text() {
        let mut renderer = TextRenderer::new();
        renderer.render("Привет", &test_style(), 1920).unwrap();
        renderer.render("Привет", &test_style(), 1920).unwrap();

        assert_eq!(renderer.shapes.hits, 1);
        assert_eq!(renderer.shapes.len(), 1);
    }

    #[test]
    fn shaped_cache_shapes_each_new_text_once() {
        let mut renderer = TextRenderer::new();
        renderer.render("Привет", &test_style(), 1920).unwrap();
        renderer.render("Мир", &test_style(), 1920).unwrap();

        assert_eq!(renderer.shapes.hits, 0);
        assert_eq!(renderer.shapes.len(), 2);
    }

    #[test]
    fn shaped_cache_invalidates_on_font_size_change() {
        let mut renderer = TextRenderer::new();
        let mut style = test_style();
        renderer.render("Привет", &style, 1920).unwrap();
        let hits = renderer.shapes.hits;

        style.font_size += 2.0;
        renderer.render("Привет", &style, 1920).unwrap();

        assert_eq!(renderer.shapes.hits, hits);
        assert_eq!(renderer.shapes.len(), 1);
    }

    #[test]
    fn shaped_cache_invalidates_on_font_family_change() {
        let mut renderer = TextRenderer::new();
        let mut style = test_style();
        renderer.render("Привет", &style, 1920).unwrap();
        let hits = renderer.shapes.hits;

        style.font_family = Some("Overglot Missing Family".into());
        renderer.render("Привет", &style, 1920).unwrap();

        assert_eq!(renderer.shapes.hits, hits);
        assert_eq!(renderer.shapes.len(), 1);
    }

    #[test]
    fn shaped_cache_invalidates_on_available_width_change() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        renderer.render("Привет", &style, 1920).unwrap();
        let hits = renderer.shapes.hits;

        renderer.render("Привет", &style, 300).unwrap();

        assert_eq!(renderer.shapes.hits, hits);
        assert_eq!(renderer.shapes.len(), 1);
    }

    #[test]
    fn shaped_cache_keeps_shapes_for_different_line_caps() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let text = "Слово ".repeat(40);
        let width = style.max_width_px as f32 - 2.0 * style.padding;

        let (_, one_line, _) = renderer.shape_fitted(&text, &style, width, 1).unwrap();
        let (_, three_lines, _) = renderer.shape_fitted(&text, &style, width, 3).unwrap();
        assert_eq!(one_line, 1);
        assert_eq!(three_lines, 3);

        let hits = renderer.shapes.hits;
        let (_, one_line_again, _) = renderer.shape_fitted(&text, &style, width, 1).unwrap();

        assert_eq!(one_line_again, 1);
        assert_eq!(renderer.shapes.hits, hits + 1);
        assert_eq!(renderer.shapes.len(), 2);
    }

    #[test]
    fn shaped_cache_evicts_the_oldest_entry_when_full() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        for index in 0..=SHAPE_CACHE_CAPACITY {
            renderer
                .render(&format!("Строка {index}"), &style, 1920)
                .unwrap();
        }

        assert_eq!(renderer.shapes.len(), SHAPE_CACHE_CAPACITY);
        assert!(
            !renderer
                .shapes
                .entries
                .contains_key(&("Строка 0".to_owned(), 2))
        );

        let hits = renderer.shapes.hits;
        renderer.render("Строка 0", &style, 1920).unwrap();
        assert_eq!(renderer.shapes.hits, hits);
        assert_eq!(renderer.shapes.len(), SHAPE_CACHE_CAPACITY);
    }

    fn panel(entries: Vec<PanelEntry>) -> PanelContent {
        PanelContent::new(entries)
    }

    #[test]
    fn incremental_render_damages_only_the_changed_slot() {
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let style = test_style();
        let first = panel(vec![
            PanelEntry::previous("Старая строка"),
            PanelEntry::current("Первая строка"),
        ]);
        let initial = renderer
            .render_panel_into(&first, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(initial.damage, RenderDamage::Full);

        let second = panel(vec![
            PanelEntry::previous("Старая строка"),
            PanelEntry::current("Вторая строка"),
        ]);
        let updated = renderer
            .render_panel_into(&second, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(updated.damage, RenderDamage::Slots(vec![1]));
        assert_eq!(updated.height, initial.height);
    }

    #[test]
    fn history_reordering_damages_every_changed_slot() {
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let style = test_style();
        let first = panel(vec![
            PanelEntry::previous("Первая"),
            PanelEntry::current("Вторая"),
        ]);
        renderer
            .render_panel_into(&first, &style, 1920, &mut scratch)
            .unwrap();

        let reordered = panel(vec![
            PanelEntry::previous("Вторая"),
            PanelEntry::current("Первая"),
        ]);
        let updated = renderer
            .render_panel_into(&reordered, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(updated.damage, RenderDamage::Slots(vec![0, 1]));
    }

    #[test]
    fn height_change_forces_a_full_redraw() {
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let style = test_style();
        let first = panel(vec![PanelEntry::current("Одна")]);
        renderer
            .render_panel_into(&first, &style, 1920, &mut scratch)
            .unwrap();

        let taller = panel(vec![
            PanelEntry::previous("Одна"),
            PanelEntry::current("Две"),
        ]);
        let updated = renderer
            .render_panel_into(&taller, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(updated.damage, RenderDamage::Full);
    }

    #[test]
    fn style_change_rebuilds_the_background_and_redraws() {
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let mut style = test_style();
        let content = panel(vec![PanelEntry::current("Привет")]);
        renderer
            .render_panel_into(&content, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(scratch.background_renders, 1);

        style.background = overglot_core::Rgba([10, 20, 30, 200]);
        let updated = renderer
            .render_panel_into(&content, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(updated.damage, RenderDamage::Full);
        assert_eq!(scratch.background_renders, 2);
    }

    #[test]
    fn unchanged_content_produces_no_damage_and_reuses_the_background() {
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let style = test_style();
        let content = panel(vec![PanelEntry::current("Привет")]);
        let first = renderer
            .render_panel_into(&content, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(first.damage, RenderDamage::Full);

        let again = renderer
            .render_panel_into(&content, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(again.damage, RenderDamage::Slots(Vec::new()));
        assert_eq!(scratch.background_renders, 1);
    }

    #[test]
    fn content_version_advances_only_when_the_panel_changes() {
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let style = test_style();
        let first_panel = panel(vec![PanelEntry::current("Первая")]);
        let first = renderer
            .render_panel_into(&first_panel, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(first.damage, RenderDamage::Full);
        assert_eq!(first.previous_content_version, 0);
        assert_eq!(first.content_version, 1);

        let same = renderer
            .render_panel_into(&first_panel, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(same.damage, RenderDamage::Slots(Vec::new()));
        assert_eq!(same.previous_content_version, 1);
        assert_eq!(same.content_version, 1);

        let second_panel = panel(vec![PanelEntry::current("Вторая")]);
        let second = renderer
            .render_panel_into(&second_panel, &style, 1920, &mut scratch)
            .unwrap();
        assert_eq!(second.damage, RenderDamage::Slots(vec![0]));
        assert_eq!(second.previous_content_version, 1);
        assert_eq!(second.content_version, 2);
    }

    #[test]
    fn two_line_entry_renders_two_text_lines_in_one_slot() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let one = renderer
            .render_panel(&panel(vec![PanelEntry::current("Первая")]), &style, 1920)
            .unwrap();
        let two = renderer
            .render_panel(
                &panel(vec![PanelEntry::current("Первая\nВторая")]),
                &style,
                1920,
            )
            .unwrap();
        assert_eq!(two.lines, 2);
        assert!(two.height > one.height);
    }

    #[test]
    fn current_entry_wraps_beyond_slot_lines_and_grows_the_panel() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let text = "Слово ".repeat(40);
        let rendered = renderer
            .render_panel(&panel(vec![PanelEntry::current(&text)]), &style, 1920)
            .unwrap();
        let expected =
            PanelLayout::with_slot_lines(&style, 1920, &[rendered.lines as usize]).unwrap();

        assert!(rendered.lines > style.slot_lines as u32);
        assert_eq!(rendered.height, expected.height);
    }

    #[test]
    fn previous_entry_stays_capped_when_the_current_entry_grows() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let text = "Слово ".repeat(40);
        let current = renderer
            .render_panel(&panel(vec![PanelEntry::current(&text)]), &style, 1920)
            .unwrap();
        let rendered = renderer
            .render_panel(
                &panel(vec![
                    PanelEntry::previous(&text),
                    PanelEntry::current(&text),
                ]),
                &style,
                1920,
            )
            .unwrap();
        let expected = PanelLayout::with_slot_lines(
            &style,
            1920,
            &[style.slot_lines as usize, current.lines as usize],
        )
        .unwrap();

        assert!(current.lines > style.slot_lines as u32);
        assert_eq!(rendered.height, expected.height);
        assert_eq!(rendered.lines, current.lines);
    }

    #[test]
    fn pending_newest_entry_grows_like_a_ready_one() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let text = "Слово ".repeat(40);
        let rendered = renderer
            .render_panel(
                &panel(vec![
                    PanelEntry::previous("Короткая строка"),
                    PanelEntry::provisional(&text),
                ]),
                &style,
                1920,
            )
            .unwrap();

        assert!(rendered.lines > style.slot_lines as u32);
    }

    #[test]
    fn bounded_render_truncates_the_current_entry_to_the_height_budget() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let text = "Слово ".repeat(40);
        let budget = PanelLayout::with_slot_lines(&style, 1920, &[3])
            .unwrap()
            .height;
        let rendered = renderer
            .render_panel_bounded(
                &panel(vec![PanelEntry::current(&text)]),
                &style,
                1920,
                budget,
            )
            .unwrap();

        assert_eq!(rendered.lines, 3);
        assert!(rendered.height <= budget);
    }

    #[test]
    fn slot_lines_one_truncates_a_previous_multiline_block() {
        let mut renderer = TextRenderer::new();
        let mut style = test_style();
        style.slot_lines = 1;
        let rendered = renderer
            .render_panel(
                &panel(vec![
                    PanelEntry::previous("Первая\nВторая"),
                    PanelEntry::current("Текущая"),
                ]),
                &style,
                1920,
            )
            .unwrap();
        let expected = PanelLayout::with_slot_lines(&style, 1920, &[1, 1]).unwrap();
        assert_eq!(rendered.height, expected.height);
        assert_eq!(rendered.lines, 1);
    }

    #[test]
    fn a_one_line_translation_still_occupies_one_slot() {
        let mut renderer = TextRenderer::new();
        let style = test_style();
        let rendered = renderer
            .render_panel(
                &panel(vec![PanelEntry::current("Один перевод")]),
                &style,
                1920,
            )
            .unwrap();
        assert_eq!(rendered.lines, 1);
    }

    fn assert_incremental_matches_full(
        renderer: &mut TextRenderer,
        scratch: &mut PanelScratch,
        panel: &PanelContent,
        style: &OverlayStyle,
    ) {
        let incremental = renderer
            .render_panel_into(panel, style, 1920, scratch)
            .unwrap();
        let full = renderer.render_panel(panel, style, 1920).unwrap();
        assert_eq!(incremental.width, full.width);
        assert_eq!(incremental.height, full.height);
        assert_eq!(incremental.lines, full.lines);
        assert_eq!(incremental.text_width, full.text_width);
        assert_eq!(
            scratch.pixels().unwrap(),
            full.pixels.as_slice(),
            "incremental pixels differ from a full redraw"
        );
    }

    #[test]
    fn incremental_sequence_matches_a_full_redraw() {
        let style = test_style();
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let long = "Длинная строка, которая должна переноситься и обрезаться внутри слота";
        let sequence = [
            panel(vec![PanelEntry::current("Первая")]),
            panel(vec![
                PanelEntry::previous("Первая"),
                PanelEntry::current("Вторая"),
            ]),
            panel(vec![
                PanelEntry::previous("Первая"),
                PanelEntry::previous("Вторая"),
                PanelEntry::current("Третья"),
            ]),
            panel(vec![
                PanelEntry::previous("Первая"),
                PanelEntry::previous("Вторая"),
                PanelEntry::current(long),
            ]),
            panel(vec![
                PanelEntry::previous("Первая"),
                PanelEntry::current("Короткая"),
            ]),
            panel(vec![PanelEntry::current("Короткая")]),
        ];
        for panel in &sequence {
            assert_incremental_matches_full(&mut renderer, &mut scratch, panel, &style);
        }
    }

    #[test]
    fn current_growth_and_shrink_match_a_full_redraw() {
        let style = test_style();
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let long = "Слово ".repeat(40);
        let sequence = [
            panel(vec![PanelEntry::current("Короткая")]),
            panel(vec![PanelEntry::current(&long)]),
            panel(vec![
                PanelEntry::previous("Первая"),
                PanelEntry::current(&long),
            ]),
            panel(vec![PanelEntry::current("Короткая")]),
        ];
        for panel in &sequence {
            assert_incremental_matches_full(&mut renderer, &mut scratch, panel, &style);
        }
    }

    #[test]
    fn role_change_matches_a_full_redraw() {
        let style = test_style();
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        for panel in [
            panel(vec![PanelEntry::current("Одинаковая")]),
            panel(vec![PanelEntry::previous("Одинаковая")]),
            panel(vec![
                PanelEntry::previous("Одинаковая"),
                PanelEntry::current("Одинаковая"),
            ]),
        ] {
            assert_incremental_matches_full(&mut renderer, &mut scratch, &panel, &style);
        }
    }

    #[test]
    fn placeholder_and_style_changes_match_a_full_redraw() {
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let content = panel(vec![PanelEntry::pending("Ожидание")]);
        let mut style = test_style();
        for placeholder in [
            PlaceholderMode::Source,
            PlaceholderMode::Dots,
            PlaceholderMode::None,
        ] {
            style.placeholder = placeholder;
            assert_incremental_matches_full(&mut renderer, &mut scratch, &content, &style);
        }

        let content = panel(vec![PanelEntry::current("Стиль")]);
        style.font_size = 26.0;
        assert_incremental_matches_full(&mut renderer, &mut scratch, &content, &style);
        style.background = overglot_core::Rgba([20, 10, 40, 200]);
        assert_incremental_matches_full(&mut renderer, &mut scratch, &content, &style);
        style.text_color = overglot_core::Rgba([255, 220, 180, 255]);
        assert_incremental_matches_full(&mut renderer, &mut scratch, &content, &style);
    }

    fn rendered_scratch(style: &OverlayStyle) -> PanelScratch {
        let mut renderer = TextRenderer::new();
        let mut scratch = PanelScratch::default();
        let content = panel(vec![
            PanelEntry::previous("Первая строка"),
            PanelEntry::current("Вторая строка"),
        ]);
        renderer
            .render_panel_into(&content, style, 1920, &mut scratch)
            .unwrap();
        scratch
    }

    #[test]
    fn damage_rects_cover_only_requested_slots() {
        let style = test_style();
        let scratch = rendered_scratch(&style);
        let layout = PanelLayout::with_slot_lines(&style, 1920, &[1, 1]).unwrap();

        let second = scratch.damage_rects(&[1]);
        assert_eq!(second.len(), 1);
        assert_eq!(
            second[0],
            DamageRect {
                x: 0,
                y: layout.slot_top(1).floor() as u32,
                width: layout.width,
                height: layout.slot_height(1).ceil() as u32,
            }
        );
    }

    #[test]
    fn damage_rects_for_adjacent_slots_do_not_overlap() {
        let style = test_style();
        let scratch = rendered_scratch(&style);
        let rects = scratch.damage_rects(&[0, 1]);

        assert_eq!(rects.len(), 2);
        assert_eq!(rects[0].x, 0);
        assert_eq!(rects[1].x, 0);
        assert_eq!(rects[0].width, rects[1].width);
        assert!(rects[0].y + rects[0].height <= rects[1].y);
    }

    #[test]
    fn damage_rects_for_the_last_slot_stay_inside_the_panel() {
        let style = test_style();
        let scratch = rendered_scratch(&style);
        let rects = scratch.damage_rects(&[1]);

        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].x, 0);
        assert!(rects[0].y + rects[0].height <= scratch.panel.as_ref().unwrap().height());
    }

    #[test]
    fn empty_and_out_of_range_damage_rects_are_ignored() {
        let style = test_style();
        let scratch = rendered_scratch(&style);
        assert!(scratch.damage_rects(&[]).is_empty());
        assert!(scratch.damage_rects(&[9]).is_empty());
    }

    #[test]
    fn history_render_clamps_to_the_output_and_style_width() {
        let style = test_style();
        let mut renderer = TextRenderer::new();
        let entries = vec![HistoryEntry::ready("source", "перевод")];

        let wide = render_history(
            &mut renderer,
            &entries,
            &style,
            Language::Russian,
            0,
            1920,
            1080,
        )
        .unwrap();
        assert!(wide.width <= style.max_width_px);
        assert_eq!(wide.pixels.len(), (wide.width * wide.height * 4) as usize);
        assert_eq!(wide.total, 1);
        assert_eq!(wide.visible, 1);

        let narrow = render_history(
            &mut renderer,
            &entries,
            &style,
            Language::Russian,
            0,
            200,
            120,
        )
        .unwrap();
        assert!(narrow.width <= 152, "the panel stays inside the margins");
        assert!(narrow.height <= 72, "the panel stays inside the output");
    }

    #[test]
    fn history_render_wraps_and_truncates_a_long_translation() {
        let style = test_style();
        let mut renderer = TextRenderer::new();
        let short = vec![HistoryEntry::ready("source", "коротко")];
        let long_text = "очень длинный перевод ".repeat(40);
        let long = vec![HistoryEntry::ready("source", &long_text)];

        let short_render = render_history(
            &mut renderer,
            &short,
            &style,
            Language::Russian,
            0,
            1920,
            1080,
        )
        .unwrap();
        let long_render = render_history(
            &mut renderer,
            &long,
            &style,
            Language::Russian,
            0,
            1920,
            1080,
        )
        .unwrap();

        assert!(
            long_render.row_heights[0] > short_render.row_heights[0],
            "the long translation wraps onto more lines"
        );
        assert!(
            long_render.row_heights[0] <= 220,
            "the row is truncated instead of growing without a bound"
        );
    }

    #[test]
    fn history_render_opens_on_the_newest_page() {
        let style = test_style();
        let mut renderer = TextRenderer::new();
        let entries: Vec<HistoryEntry> = (0..12)
            .map(|index| HistoryEntry::ready(format!("source {index}"), format!("перевод {index}")))
            .collect();

        let newest = render_history(
            &mut renderer,
            &entries,
            &style,
            Language::Russian,
            usize::MAX,
            800,
            300,
        )
        .unwrap();
        assert!(newest.max_first > 0);
        assert_eq!(newest.first, newest.max_first);
        assert!(newest.visible > 0);
    }

    #[test]
    fn history_render_draws_an_empty_state() {
        let style = test_style();
        let mut renderer = TextRenderer::new();
        let rendered =
            render_history(&mut renderer, &[], &style, Language::English, 0, 800, 300).unwrap();

        assert_eq!(rendered.total, 0);
        assert_eq!(rendered.visible, 0);
        assert!(rendered.height > 0);
        assert_eq!(
            rendered.pixels.len(),
            (rendered.width * rendered.height * 4) as usize
        );
    }
}
