//! Live overlay appearance preview.

use eframe::egui::{
    self, Align2, Color32, ColorImage, CornerRadius, FontId, Pos2, Rect, Shape, Stroke, StrokeKind,
    TextureHandle, TextureOptions, Ui, pos2, vec2,
};
use overglot_core::{
    OutputInfo, OverlayError, OverlayPosition, OverlayStyle, PanelContent, PanelEntry,
    PanelEntryKind, PixelRect, PlaceholderMode, TextAlign,
};
use overglot_i18n::{Key, Language};
use overglot_overlay::layout::{RenderedOverlay, TextRenderer};
use overglot_overlay::placement;

use super::theme;

const SAMPLE_PREVIOUS: [&str; 4] = [
    "Первая строка истории.",
    "Предыдущая строка перевода.",
    "Ещё одна строка для проверки.",
    "Длинная строка, которая показывает перенос текста внутри слота.",
];
const SAMPLE_CURRENT: &str = "Это длинная текущая реплика, которая проверяет, что новый перевод переносится на несколько строк целиком и не обрезается многоточием, как это происходит со строками истории, когда места в слоте не хватает.";
const SAMPLE_PENDING: &str = "Перевод загружается…";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PreviewState {
    pub show_history: bool,
    pub show_pending: bool,
}

impl Default for PreviewState {
    fn default() -> Self {
        Self {
            show_history: true,
            show_pending: true,
        }
    }
}

pub(crate) struct OverlayPreview {
    renderer: Option<TextRenderer>,
    texture: Option<TextureHandle>,
    rendered_style: Option<OverlayStyle>,
    rendered_state: Option<PreviewState>,
    rendered_output: Option<OutputInfo>,
    rendered_size: Option<(u32, u32)>,
    error: Option<String>,
    caption: Option<String>,
    state: PreviewState,
}

impl OverlayPreview {
    pub(crate) fn new() -> Self {
        Self {
            renderer: None,
            texture: None,
            rendered_style: None,
            rendered_state: None,
            rendered_output: None,
            rendered_size: None,
            error: None,
            caption: None,
            state: PreviewState::default(),
        }
    }

    pub(crate) fn state_mut(&mut self) -> &mut PreviewState {
        &mut self.state
    }

    pub(crate) fn state(&self) -> PreviewState {
        self.state
    }

    pub(crate) fn last_error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn caption(&self) -> Option<&str> {
        self.caption.as_deref()
    }

    pub(crate) fn show_canvas(
        &mut self,
        ui: &mut Ui,
        style: &OverlayStyle,
        position: &OverlayPosition,
        output: &OutputInfo,
        language: Language,
    ) {
        let width = ui.available_width().max(240.0);
        let height = (width * 0.58).clamp(220.0, 420.0);
        let (canvas, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
        let painter = ui.painter().with_clip_rect(canvas);
        painter.rect_filled(
            canvas,
            CornerRadius::same(8),
            Color32::from_rgb(0x0B, 0x0F, 0x16),
        );

        let region = match mock_region(output, style) {
            Ok(region) => region,
            Err(error) => {
                self.error = Some(error.to_string());
                self.draw_error(&painter, canvas, language);
                return;
            }
        };
        let maximum =
            match overglot_overlay::layout::PanelLayout::new(style, output.logical_width()) {
                Ok(layout) => layout,
                Err(error) => {
                    self.error = Some(error.to_string());
                    self.draw_error(&painter, canvas, language);
                    return;
                }
            };
        let anchor =
            match placement::anchor(output, region, maximum.width, maximum.height, position) {
                Ok(anchor) => anchor,
                Err(error) => {
                    self.error = Some(error.to_string());
                    self.draw_error(&painter, canvas, language);
                    self.caption = Some(caption(output, 1.0, language));
                    return;
                }
            };

        self.ensure_texture(ui.ctx(), style, output);
        let Some(texture) = &self.texture else {
            self.draw_error(&painter, canvas, language);
            return;
        };
        let rendered = match self.rendered_size() {
            Some(size) => size,
            None => {
                self.draw_error(&painter, canvas, language);
                return;
            }
        };
        let panel = match placement::anchored_rect(
            output, region, anchor, rendered.0, rendered.1, position,
        ) {
            Ok(panel) => panel,
            Err(error) => {
                self.error = Some(error.to_string());
                self.draw_error(&painter, canvas, language);
                self.caption = Some(caption(output, 1.0, language));
                return;
            }
        };

        let manual_clamped = position.placement == overglot_core::OverlayPlacement::Manual
            && position.manual.is_some_and(|manual| {
                panel.x() != manual.x.max(0) as u32 || panel.y() != manual.y.max(0) as u32
            });
        let focus = focus_rect(output, region, panel);
        let scale = ((canvas.width() - 28.0) / focus.width().max(1.0))
            .min((canvas.height() - 28.0) / focus.height().max(1.0))
            .min(1.0);
        let origin = canvas.center() - focus.center().to_vec2() * scale;
        let map = |rect: PixelRect| {
            Rect::from_min_max(
                origin + vec2(rect.x() as f32, rect.y() as f32) * scale,
                origin + vec2(rect.right() as f32, rect.bottom() as f32) * scale,
            )
        };

        self.draw_scene(&painter, canvas);

        let region_screen = map(region);
        painter.rect_filled(
            region_screen,
            CornerRadius::same(3),
            Color32::from_rgba_unmultiplied(0x6E, 0xC7, 0xFF, 18),
        );
        dashed_rect(
            &painter,
            region_screen,
            Stroke::new(1.0, theme::ACCENT.gamma_multiply(0.75)),
        );
        painter.text(
            region_screen.left_top() + vec2(2.0, -3.0),
            Align2::LEFT_BOTTOM,
            Key::OverlayPreviewRegion.text(language),
            FontId::proportional(11.0),
            theme::ACCENT,
        );

        let panel_screen = map(panel);
        painter.image(
            texture.id(),
            panel_screen,
            Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)),
            Color32::WHITE,
        );
        painter.rect_stroke(
            panel_screen,
            CornerRadius::same(2),
            Stroke::new(1.0, Color32::from_white_alpha(24)),
            StrokeKind::Inside,
        );

        let mut caption = caption(output, scale, language);
        if manual_clamped {
            caption.push_str(Key::OverlayPreviewClamped.text(language));
        }
        self.caption = Some(caption);
        self.error = None;
    }

    pub(crate) fn show_in_place_canvas(
        &mut self,
        ui: &mut Ui,
        style: &OverlayStyle,
        output: &OutputInfo,
        language: Language,
    ) {
        let width = ui.available_width().max(240.0);
        let height = (width * 0.58).clamp(220.0, 420.0);
        let (canvas, _) = ui.allocate_exact_size(vec2(width, height), egui::Sense::hover());
        let painter = ui.painter().with_clip_rect(canvas);
        painter.rect_filled(
            canvas,
            CornerRadius::same(8),
            Color32::from_rgb(0x0B, 0x0F, 0x16),
        );
        let region = match mock_region(output, style) {
            Ok(region) => region,
            Err(error) => {
                self.error = Some(error.to_string());
                self.draw_error(&painter, canvas, language);
                return;
            }
        };
        let focus = Rect::from_min_max(
            pos2(
                (region.x() as f32 - 48.0).max(0.0),
                (region.y() as f32 - 48.0).max(0.0),
            ),
            pos2(
                (region.right() as f32 + 48.0).min(output.logical_width() as f32),
                (region.bottom() as f32 + 48.0).min(output.logical_height() as f32),
            ),
        );
        let scale = ((canvas.width() - 28.0) / focus.width().max(1.0))
            .min((canvas.height() - 28.0) / focus.height().max(1.0))
            .min(1.0);
        let origin = canvas.center() - focus.center().to_vec2() * scale;
        self.draw_scene(&painter, canvas);
        for (rect, text) in in_place_preview_blocks(region) {
            let screen = Rect::from_min_max(
                origin + vec2(rect.x() as f32, rect.y() as f32) * scale,
                origin + vec2(rect.right() as f32, rect.bottom() as f32) * scale,
            );
            let [r, g, b, _] = style.background.0;
            painter.rect_filled(screen, CornerRadius::ZERO, Color32::from_rgb(r, g, b));
            let (anchor, align) = in_place_text_anchor(screen, style.text_align, scale);
            painter.text(
                anchor,
                align,
                text,
                FontId::proportional((style.font_size * scale).clamp(9.0, 30.0)),
                Color32::from_rgb(
                    style.text_color.0[0],
                    style.text_color.0[1],
                    style.text_color.0[2],
                ),
            );
        }
        self.error = None;
        self.caption = Some(caption(output, 1.0, language));
        theme::help_text(ui, Key::OverlayPreviewInPlaceHelp.text(language));
    }

    fn draw_scene(&self, painter: &egui::Painter, canvas: Rect) {
        let mut mesh = egui::Mesh::default();
        let top = Color32::from_rgb(0x1A, 0x23, 0x33);
        let bottom = Color32::from_rgb(0x0A, 0x0D, 0x14);
        mesh.colored_vertex(canvas.left_top(), top);
        mesh.colored_vertex(canvas.right_top(), top);
        mesh.colored_vertex(canvas.right_bottom(), bottom);
        mesh.colored_vertex(canvas.left_bottom(), bottom);
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        painter.add(Shape::mesh(mesh));

        // Abstract, deliberately non-captured game-like shapes.
        let w = canvas.width();
        let h = canvas.height();
        painter.rect_filled(
            Rect::from_min_size(
                canvas.left_top() + vec2(w * 0.06, h * 0.18),
                vec2(w * 0.32, h * 0.38),
            ),
            CornerRadius::same(10),
            Color32::from_rgba_unmultiplied(0x2B, 0x3A, 0x52, 90),
        );
        painter.rect_filled(
            Rect::from_min_size(
                canvas.left_top() + vec2(w * 0.55, h * 0.10),
                vec2(w * 0.36, h * 0.52),
            ),
            CornerRadius::same(14),
            Color32::from_rgba_unmultiplied(0x23, 0x2F, 0x44, 80),
        );
        painter.circle_filled(
            canvas.left_top() + vec2(w * 0.78, h * 0.26),
            w * 0.07,
            Color32::from_rgba_unmultiplied(0x6E, 0xC7, 0xFF, 30),
        );
    }

    fn draw_error(&self, painter: &egui::Painter, canvas: Rect, language: Language) {
        let text = self
            .error
            .as_deref()
            .unwrap_or(Key::OverlayPreviewUnavailable.text(language));
        painter.text(
            canvas.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(13.0),
            theme::WARNING,
        );
    }

    fn ensure_texture(&mut self, ctx: &egui::Context, style: &OverlayStyle, output: &OutputInfo) {
        if self.rendered_style.as_ref() == Some(style)
            && self.rendered_state == Some(self.state)
            && self.rendered_output.as_ref() == Some(output)
        {
            return;
        }
        let renderer = self.renderer.get_or_insert_with(TextRenderer::new);
        match render_preview(renderer, style, output.logical_width(), self.state) {
            Ok(rendered) => {
                self.error = None;
                let image = ColorImage::from_rgba_premultiplied(
                    [rendered.width as usize, rendered.height as usize],
                    &rendered.pixels,
                );
                self.texture =
                    Some(ctx.load_texture("overlay-preview", image, TextureOptions::LINEAR));
                self.rendered_size = Some((rendered.width, rendered.height));
            }
            Err(error) => {
                self.texture = None;
                self.rendered_size = None;
                self.error = Some(error.to_string());
            }
        }
        self.rendered_style = Some(style.clone());
        self.rendered_state = Some(self.state);
        self.rendered_output = Some(output.clone());
    }

    fn rendered_size(&self) -> Option<(u32, u32)> {
        self.rendered_size
    }
}

fn in_place_text_anchor(screen: Rect, align: TextAlign, scale: f32) -> (Pos2, Align2) {
    let y = screen.top() + 4.0 * scale;
    match align {
        TextAlign::Left => (pos2(screen.left() + 5.0 * scale, y), Align2::LEFT_TOP),
        TextAlign::Center => (pos2(screen.center().x, y), Align2::CENTER_TOP),
        TextAlign::Right => (pos2(screen.right() - 5.0 * scale, y), Align2::RIGHT_TOP),
    }
}

pub(crate) fn in_place_preview_blocks(region: PixelRect) -> Vec<(PixelRect, &'static str)> {
    let rect = |fx: f32, fy: f32, fw: f32, fh: f32| {
        PixelRect::new(
            region.x() + (region.width() as f32 * fx) as u32,
            region.y() + (region.height() as f32 * fy) as u32,
            ((region.width() as f32 * fw) as u32).max(8),
            ((region.height() as f32 * fh) as u32).max(8),
        )
    };
    vec![
        (rect(0.04, 0.12, 0.26, 0.26).unwrap_or(region), "Имя"),
        (rect(0.36, 0.12, 0.42, 0.26).unwrap_or(region), "Уровень 12"),
        (
            rect(0.04, 0.52, 0.86, 0.34).unwrap_or(region),
            "Переведённый текст",
        ),
    ]
}

fn caption(output: &OutputInfo, scale: f32, language: Language) -> String {
    let width = output.logical_width().to_string();
    let height = output.logical_height().to_string();
    let scale = format!("{:.0}", scale * 100.0);
    Key::OverlayPreviewFragment.format(
        language,
        &[("width", &width), ("height", &height), ("scale", &scale)],
    )
}

pub(crate) fn build_preview_content(style: &OverlayStyle, state: PreviewState) -> PanelContent {
    let max_slots = style.history_slots.saturating_add(1) as usize;
    if state.show_pending && max_slots == 1 {
        return visible_preview_content(
            style,
            vec![PanelEntry::new(
                SAMPLE_PENDING,
                PanelEntryKind::Pending,
                true,
            )],
        );
    }
    let mut entries: Vec<PanelEntry> = Vec::new();
    if state.show_history {
        let count = (style.history_slots as usize).min(SAMPLE_PREVIOUS.len());
        for line in SAMPLE_PREVIOUS.iter().take(count) {
            entries.push(PanelEntry::new(*line, PanelEntryKind::Previous, false));
        }
    }
    if state.show_pending {
        entries.push(PanelEntry::new(
            SAMPLE_PENDING,
            PanelEntryKind::Pending,
            true,
        ));
    }
    entries.push(PanelEntry::new(
        SAMPLE_CURRENT,
        PanelEntryKind::Current,
        false,
    ));
    if entries.len() > max_slots {
        let excess = entries.len() - max_slots;
        entries.drain(0..excess);
    }
    visible_preview_content(style, entries)
}

fn visible_preview_content(style: &OverlayStyle, mut entries: Vec<PanelEntry>) -> PanelContent {
    if !entries
        .iter()
        .any(|entry| entry_has_visible_text(entry, style))
    {
        entries = vec![PanelEntry::current(SAMPLE_CURRENT)];
    }
    PanelContent::new(entries)
}

fn entry_has_visible_text(entry: &PanelEntry, style: &OverlayStyle) -> bool {
    if entry.is_placeholder() {
        match style.placeholder {
            PlaceholderMode::Source => !entry.text().trim().is_empty(),
            PlaceholderMode::Dots => true,
            PlaceholderMode::None => false,
        }
    } else {
        !entry.text().trim().is_empty()
    }
}

pub(crate) fn render_preview(
    renderer: &mut TextRenderer,
    style: &OverlayStyle,
    output_width: u32,
    state: PreviewState,
) -> Result<RenderedOverlay, OverlayError> {
    let content = build_preview_content(style, state);
    renderer.render_panel(&content, style, output_width)
}

pub(crate) fn mock_region(
    output: &OutputInfo,
    style: &OverlayStyle,
) -> Result<PixelRect, OverlayError> {
    let panel_width = style.max_width_px.min(output.logical_width());
    let width = ((panel_width as f32) * 1.05).round() as u32;
    let width = width.clamp(32, output.logical_width());
    let x = (output.logical_width().saturating_sub(width)) / 2;
    let y = output.logical_height() * 58 / 100;
    let height = (output.logical_height() * 14 / 100).max(16);
    PixelRect::new(x, y, width, height).map_err(|error| OverlayError::Placement(error.to_string()))
}

pub(crate) fn focus_rect(output: &OutputInfo, region: PixelRect, panel: PixelRect) -> Rect {
    let top = region.y().min(panel.y());
    let bottom = region.bottom().max(panel.bottom());
    let margin = 48.0;
    let width = (panel.width() as f32 + 2.0 * margin)
        .max(560.0)
        .min(output.logical_width() as f32);
    let center_x = panel.x() as f32 + panel.width() as f32 / 2.0;
    let left = (center_x - width / 2.0).max(0.0);
    let right = (left + width).min(output.logical_width() as f32);
    Rect::from_min_max(
        pos2(left, (top as f32 - margin).max(0.0)),
        pos2(
            right,
            (bottom as f32 + margin).min(output.logical_height() as f32),
        ),
    )
}

fn dashed_rect(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    let dash = 5.0;
    let gap = 4.0;
    for (a, b) in [
        (rect.left_top(), rect.right_top()),
        (rect.right_top(), rect.right_bottom()),
        (rect.right_bottom(), rect.left_bottom()),
        (rect.left_bottom(), rect.left_top()),
    ] {
        dashed_line(painter, a, b, dash, gap, stroke);
    }
}

fn dashed_line(painter: &egui::Painter, a: Pos2, b: Pos2, dash: f32, gap: f32, stroke: Stroke) {
    let delta = b - a;
    let len = delta.length();
    if len <= f32::EPSILON {
        return;
    }
    let dir = delta / len;
    let mut offset = 0.0;
    while offset < len {
        let start = a + dir * offset;
        let end = a + dir * (offset + dash).min(len);
        painter.line_segment([start, end], stroke);
        offset += dash + gap;
    }
}

#[cfg(test)]
mod tests {
    use overglot_overlay::layout::font_families;

    use super::*;

    fn output() -> OutputInfo {
        OutputInfo::new("test", 1920, 1080, 1.0).unwrap()
    }

    #[test]
    fn history_only_builds_previous_entries_in_order() {
        let style = OverlayStyle {
            history_slots: 2,
            ..OverlayStyle::default()
        };
        let content = build_preview_content(
            &style,
            PreviewState {
                show_history: true,
                show_pending: false,
            },
        );
        let entries = content.entries();
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].kind(), PanelEntryKind::Previous);
        assert_eq!(entries[1].kind(), PanelEntryKind::Previous);
        assert_eq!(entries[2].kind(), PanelEntryKind::Current);
    }

    #[test]
    fn pending_only_builds_pending_then_current() {
        let style = OverlayStyle::default();
        let content = build_preview_content(
            &style,
            PreviewState {
                show_history: false,
                show_pending: true,
            },
        );
        let entries = content.entries();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].kind(), PanelEntryKind::Pending);
        assert_eq!(entries[1].kind(), PanelEntryKind::Current);
    }

    #[test]
    fn pending_with_no_history_uses_the_current_slot() {
        let style = OverlayStyle {
            history_slots: 0,
            ..OverlayStyle::default()
        };
        let content = build_preview_content(
            &style,
            PreviewState {
                show_history: true,
                show_pending: true,
            },
        );
        assert_eq!(content.len(), 1);
        assert_eq!(content.entries()[0].kind(), PanelEntryKind::Pending);
    }

    #[test]
    fn pending_only_with_hidden_placeholder_falls_back_to_current() {
        let style = OverlayStyle {
            history_slots: 0,
            placeholder: PlaceholderMode::None,
            ..OverlayStyle::default()
        };
        let content = build_preview_content(&style, PreviewState::default());
        assert_eq!(content.len(), 1);
        assert_eq!(content.entries()[0].kind(), PanelEntryKind::Current);
    }

    #[test]
    fn pending_only_with_visible_source_placeholder_stays_pending() {
        let style = OverlayStyle {
            history_slots: 0,
            placeholder: PlaceholderMode::Source,
            ..OverlayStyle::default()
        };
        let content = build_preview_content(&style, PreviewState::default());
        assert_eq!(content.len(), 1);
        assert_eq!(content.entries()[0].kind(), PanelEntryKind::Pending);
    }

    #[test]
    fn fallback_preview_renders_text_color_pixels() {
        let style = OverlayStyle {
            history_slots: 0,
            placeholder: PlaceholderMode::None,
            text_color: overglot_core::Rgba([0xFF, 0x00, 0xFF, 0xFF]),
            ..OverlayStyle::default()
        };
        let mut renderer = TextRenderer::new();
        let rendered =
            render_preview(&mut renderer, &style, 1920, PreviewState::default()).unwrap();
        let expected = style.text_color.0;
        let count = rendered
            .pixels
            .chunks_exact(4)
            .filter(|pixel| *pixel == expected)
            .count();
        assert!(count > 0, "fallback preview contains no text pixels");
    }

    #[test]
    fn both_states_cap_to_history_slots_plus_current() {
        let style = OverlayStyle {
            history_slots: 2,
            ..OverlayStyle::default()
        };
        let content = build_preview_content(
            &style,
            PreviewState {
                show_history: true,
                show_pending: true,
            },
        );
        assert_eq!(content.len(), 3);
        assert_eq!(
            content.entries().last().unwrap().kind(),
            PanelEntryKind::Current
        );
    }

    #[test]
    fn current_is_always_newest() {
        let style = OverlayStyle {
            history_slots: 4,
            ..OverlayStyle::default()
        };
        let content = build_preview_content(
            &style,
            PreviewState {
                show_history: true,
                show_pending: true,
            },
        );
        assert_eq!(content.entries().len(), 5);
        assert_eq!(
            content.entries().last().unwrap().kind(),
            PanelEntryKind::Current
        );
        assert!(
            content
                .entries()
                .iter()
                .any(|entry| entry.kind() == PanelEntryKind::Pending)
        );
    }

    #[test]
    fn in_place_preview_blocks_stay_inside_the_region() {
        let output = output();
        let region = mock_region(&output, &OverlayStyle::default()).unwrap();
        let blocks = in_place_preview_blocks(region);
        assert_eq!(blocks.len(), 3);
        for (rect, text) in blocks {
            assert!(!text.is_empty());
            assert!(rect.x() >= region.x());
            assert!(rect.y() >= region.y());
            assert!(rect.right() <= region.right());
            assert!(rect.bottom() <= region.bottom());
        }
    }

    #[test]
    fn in_place_text_preview_moves_with_alignment() {
        let screen = Rect::from_min_size(pos2(10.0, 20.0), vec2(100.0, 40.0));
        let (left, left_align) = in_place_text_anchor(screen, TextAlign::Left, 2.0);
        assert_eq!(left, pos2(20.0, 28.0));
        assert_eq!(left_align, Align2::LEFT_TOP);
        let (center, center_align) = in_place_text_anchor(screen, TextAlign::Center, 2.0);
        assert_eq!(center, pos2(screen.center().x, 28.0));
        assert_eq!(center_align, Align2::CENTER_TOP);
        let (right, right_align) = in_place_text_anchor(screen, TextAlign::Right, 2.0);
        assert_eq!(right, pos2(100.0, 28.0));
        assert_eq!(right_align, Align2::RIGHT_TOP);
    }

    #[test]
    fn render_preview_grows_the_current_sample_beyond_slot_lines() {
        let style = OverlayStyle::default();
        let state = PreviewState::default();
        let mut renderer = TextRenderer::new();
        let rendered = render_preview(&mut renderer, &style, 1920, state).unwrap();
        assert!(rendered.lines > style.slot_lines);

        let long_previous = "Очень длинная предыдущая реплика, которая должна остаться в пределах слота и закончиться многоточием.".repeat(2);
        let content = PanelContent::new(vec![
            PanelEntry::previous(long_previous.as_str()),
            PanelEntry::current("Короткая текущая реплика."),
        ]);
        let rendered = renderer.render_panel(&content, &style, 1920).unwrap();
        assert_eq!(rendered.lines, style.slot_lines);
    }

    #[test]
    fn render_preview_produces_non_empty_pixels() {
        let style = OverlayStyle::default();
        let mut renderer = TextRenderer::new();
        let rendered =
            render_preview(&mut renderer, &style, 1920, PreviewState::default()).unwrap();
        assert_eq!(rendered.width, style.max_width_px.min(1920));
        assert!(rendered.height > 0);
        assert!(rendered.pixels.iter().any(|byte| *byte != 0));
    }

    #[test]
    fn render_preview_reflects_the_selected_font_family() {
        let Some(mono) = font_families()
            .iter()
            .find(|name| name.to_lowercase().contains("mono"))
            .cloned()
        else {
            return;
        };
        let default = OverlayStyle::default();
        let selected = OverlayStyle {
            font_family: Some(mono),
            ..default.clone()
        };
        let mut renderer = TextRenderer::new();
        let default_out =
            render_preview(&mut renderer, &default, 1920, PreviewState::default()).unwrap();
        let selected_out =
            render_preview(&mut renderer, &selected, 1920, PreviewState::default()).unwrap();
        assert!(selected_out.pixels.iter().any(|byte| *byte != 0));
        assert_ne!(default_out.pixels, selected_out.pixels);
    }

    #[test]
    fn render_preview_propagates_invalid_style_errors() {
        let style = OverlayStyle {
            font_size: 0.0,
            ..OverlayStyle::default()
        };
        let mut renderer = TextRenderer::new();
        assert!(render_preview(&mut renderer, &style, 1920, PreviewState::default()).is_err());
    }

    #[test]
    fn mock_region_and_focus_stay_inside_the_output() {
        let output = output();
        let style = OverlayStyle::default();
        let region = mock_region(&output, &style).unwrap();
        let panel = PixelRect::new(100, 10, 900, 120).unwrap();
        let focus = focus_rect(&output, region, panel);
        assert!(focus.left() >= 0.0);
        assert!(focus.top() >= 0.0);
        assert!(focus.right() <= output.logical_width() as f32);
        assert!(focus.bottom() <= output.logical_height() as f32);
    }

    #[test]
    fn preview_placement_stays_out_of_the_region_on_both_sides() {
        let output = output();
        for placement_side in [
            overglot_core::OverlayPlacement::Below,
            overglot_core::OverlayPlacement::Above,
        ] {
            let style = OverlayStyle::default();
            let position = OverlayPosition {
                placement: placement_side,
                gap_px: 24,
                manual: None,
            };
            let region = mock_region(&output, &style).unwrap();
            let maximum =
                overglot_overlay::layout::PanelLayout::new(&style, output.logical_width()).unwrap();
            let anchor =
                placement::anchor(&output, region, maximum.width, maximum.height, &position)
                    .unwrap();
            let rendered = PixelRect::new(anchor.x, 0, maximum.width, 120).unwrap();
            let panel = placement::anchored_rect(
                &output,
                region,
                anchor,
                rendered.width(),
                rendered.height(),
                &position,
            )
            .unwrap();
            assert!(!panel.intersects(&region), "{placement_side:?}");
        }
    }

    #[test]
    fn preview_supports_overlay_and_manual_positions() {
        let output = output();
        let style = OverlayStyle::default();
        let region = mock_region(&output, &style).unwrap();
        let maximum =
            overglot_overlay::layout::PanelLayout::new(&style, output.logical_width()).unwrap();
        let rendered = PixelRect::new(0, 0, maximum.width, 120).unwrap();

        let overlay = OverlayPosition {
            placement: overglot_core::OverlayPlacement::Overlay,
            gap_px: 24,
            manual: None,
        };
        let anchor =
            placement::anchor(&output, region, maximum.width, maximum.height, &overlay).unwrap();
        let panel = placement::anchored_rect(
            &output,
            region,
            anchor,
            rendered.width(),
            rendered.height(),
            &overlay,
        )
        .unwrap();
        assert!(panel.intersects(&region));

        let manual = OverlayPosition {
            placement: overglot_core::OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(overglot_core::ManualPosition { x: 100, y: 100 }),
        };
        let maximum_rect =
            placement::maximum_rect(&output, region, maximum.width, maximum.height, &manual)
                .unwrap();
        let anchor =
            placement::anchor(&output, region, maximum.width, maximum.height, &manual).unwrap();
        let panel = placement::anchored_rect(
            &output,
            region,
            anchor,
            rendered.width(),
            rendered.height(),
            &manual,
        )
        .unwrap();
        assert_eq!(panel.x(), 100);
        assert_eq!(panel.bottom(), maximum_rect.bottom());
        assert_eq!(panel.y(), maximum_rect.bottom() - rendered.height());
    }
}
