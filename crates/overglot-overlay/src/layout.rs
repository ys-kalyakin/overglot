use std::{collections::HashSet, sync::OnceLock};

use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, fontdb};
use overglot_core::{
    OverlayError, OverlayStyle, PanelContent, PanelEntry, PanelEntryKind, PlaceholderMode,
};
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Rect, Transform};

/// Extra space between slots, relative to the font size.
pub const SLOT_GAP_RATIO: f32 = 0.3;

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
        if lines_per_slot
            .iter()
            .any(|&lines| lines > style.slot_lines as usize)
        {
            return Err(OverlayError::Render(format!(
                "a slot needs more than {} lines",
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

impl TextRenderer {
    pub fn new() -> Self {
        Self {
            font_system: FontSystem::new(),
            swash: SwashCache::new(),
        }
    }

    /// Renders a single current line as a one-entry panel.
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
        self.render_panel(&panel, style, output_width)
    }

    /// Lays out every entry in its fixed slot and rasterizes the panel.
    ///
    /// Entries run from oldest to newest; the newest is drawn in the bottom
    /// slot and older entries fill upward. Missing entries leave their slots
    /// empty, and an entry that exceeds `slot_lines` is truncated with an
    /// ellipsis without changing the panel dimensions.
    pub fn render_panel(
        &mut self,
        panel: &PanelContent,
        style: &OverlayStyle,
        output_width: u32,
    ) -> Result<RenderedOverlay, OverlayError> {
        let maximum = PanelLayout::new(style, output_width)?;
        if panel.is_empty() {
            return Err(OverlayError::Render("empty panel".into()));
        }
        let entries = panel.entries();
        let visible = entries.len().min(maximum.slots as usize);
        let first_entry = entries.len() - visible;
        let text_color = style.text_color.0;

        let mut shaped_slots = Vec::with_capacity(visible);
        let mut lines_per_slot = Vec::with_capacity(visible);
        let mut max_lines = 0;
        let mut max_width = 0.0f32;
        for entry in entries.iter().skip(first_entry) {
            let factor = match entry.kind() {
                PanelEntryKind::Current => 1.0,
                PanelEntryKind::Previous => style.previous_alpha,
                PanelEntryKind::Pending => (style.previous_alpha * 0.8).max(0.35),
            };
            let Some((text, alpha)) = entry_text(entry, style) else {
                shaped_slots.push(None);
                lines_per_slot.push(0);
                continue;
            };
            let alpha = (f32::from(text_color[3]) * factor * f32::from(alpha) / 255.0).round();
            let alpha = alpha.clamp(0.0, 255.0) as u8;
            if alpha == 0 {
                shaped_slots.push(None);
                lines_per_slot.push(0);
                continue;
            }
            let (buffer, lines, width) = self.shape_fitted(
                text,
                style,
                maximum.available_width,
                style.slot_lines.max(1) as usize,
            )?;
            max_lines = max_lines.max(lines as u32);
            max_width = max_width.max(width);
            lines_per_slot.push(lines);
            shaped_slots.push(Some(ShapedText { buffer, alpha }));
        }

        let layout = PanelLayout::with_slot_lines(style, output_width, &lines_per_slot)?;
        let mut pixmap = Pixmap::new(layout.width, layout.height)
            .ok_or_else(|| OverlayError::Render("could not allocate panel pixmap".into()))?;
        let background = style.background.0;
        if background[3] > 0 {
            let paint = {
                let mut paint = Paint::default();
                paint.set_color_rgba8(background[0], background[1], background[2], background[3]);
                paint.anti_alias = true;
                paint
            };
            let path = rounded_rect(
                layout.width as f32,
                layout.height as f32,
                style.corner_radius,
            )
            .ok_or_else(|| OverlayError::Render("could not build background path".into()))?;
            pixmap.fill_path(
                &path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
        }

        let mut pixels = pixmap.data().to_vec();
        for (slot, shaped) in shaped_slots.into_iter().enumerate() {
            let Some(ShapedText { mut buffer, alpha }) = shaped else {
                continue;
            };
            let top = layout.slot_top(slot as u32);
            let color = Color::rgba(text_color[0], text_color[1], text_color[2], alpha);
            let padding_i = layout.padding.round() as i32;
            let top_i = top.round() as i32;
            buffer.draw(
                &mut self.font_system,
                &mut self.swash,
                color,
                |x, y, w, h, color| {
                    for dy in 0..h as i32 {
                        for dx in 0..w as i32 {
                            let px = x + dx + padding_i;
                            let py = y + dy + top_i;
                            if px < 0
                                || py < 0
                                || px >= layout.width as i32
                                || py >= layout.height as i32
                            {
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
                            let index = ((py as u32 * layout.width + px as u32) * 4) as usize;
                            let inverse = 255 - source_alpha;
                            let destination_alpha = u32::from(pixels[index + 3]);
                            pixels[index] =
                                (source_r + u32::from(pixels[index]) * inverse / 255) as u8;
                            pixels[index + 1] =
                                (source_g + u32::from(pixels[index + 1]) * inverse / 255) as u8;
                            pixels[index + 2] =
                                (source_b + u32::from(pixels[index + 2]) * inverse / 255) as u8;
                            pixels[index + 3] =
                                (source_alpha + destination_alpha * inverse / 255) as u8;
                        }
                    }
                },
            );
        }

        Ok(RenderedOverlay {
            width: layout.width,
            height: layout.height,
            pixels,
            lines: max_lines,
            text_width: max_width,
        })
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
        let family = resolved_family(&self.font_system, style);
        let metrics = Metrics::new(style.font_size, style.font_size * 1.25);
        let mut buffer = self.shape(text, metrics, available_width, family);
        let (lines, width) = measure(&buffer);
        if lines <= max_lines {
            return Ok((buffer, lines, width));
        }

        let chars: Vec<char> = text.chars().collect();
        let mut low = 1usize;
        let mut high = chars.len();
        let mut best = 0usize;
        while low <= high {
            let mid = (low + high) / 2;
            let candidate = truncate_with_ellipsis(&chars, mid);
            let shaped = self.shape(&candidate, metrics, available_width, family);
            if measure(&shaped).0 <= max_lines {
                best = mid;
                low = mid + 1;
            } else {
                high = mid - 1;
            }
        }
        let best = best.max(1);
        let candidate = truncate_with_ellipsis(&chars, best);
        let shaped = self.shape(&candidate, metrics, available_width, family);
        let (lines, width) = measure(&shaped);
        buffer = shaped;
        Ok((buffer, lines, width))
    }

    fn shape(
        &mut self,
        text: &str,
        metrics: Metrics,
        available_width: f32,
        family: Family<'_>,
    ) -> Buffer {
        let mut buffer = Buffer::new(&mut self.font_system, metrics);
        buffer.set_size(Some(available_width), None);
        buffer.set_text(text, &Attrs::new().family(family), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.font_system, false);
        buffer
    }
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
}
