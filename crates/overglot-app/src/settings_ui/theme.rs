//! Studio settings theme and reusable widgets.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, FontId, Frame, Layout, Margin, Response, RichText,
    Sense, Stroke, TextStyle, Ui, Vec2,
};
use overglot_i18n::{Key, Language};

pub const BG: Color32 = Color32::from_rgb(0x0F, 0x13, 0x1A);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x14, 0x19, 0x24);
pub const SURFACE: Color32 = Color32::from_rgb(0x1B, 0x1F, 0x2A);
pub const SURFACE_ALT: Color32 = Color32::from_rgb(0x12, 0x17, 0x22);
pub const INPUT: Color32 = Color32::from_rgb(0x12, 0x17, 0x22);
pub const BORDER: Color32 = Color32::from_rgb(0x2A, 0x31, 0x40);
pub const TEXT: Color32 = Color32::from_rgb(0xF4, 0xF6, 0xFB);
pub const MUTED: Color32 = Color32::from_rgb(0xA7, 0xB0, 0xC2);
pub const ACCENT: Color32 = Color32::from_rgb(0x6E, 0xC7, 0xFF);
pub const ACCENT_INK: Color32 = Color32::from_rgb(0x0B, 0x12, 0x1A);
pub const SUCCESS: Color32 = Color32::from_rgb(0x6E, 0xE7, 0xB7);
pub const WARNING: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const ERROR: Color32 = Color32::from_rgb(0xFB, 0x71, 0x85);

pub const CARD_RADIUS: u8 = 10;
pub const CONTROL_RADIUS: u8 = 6;
pub const SIDEBAR_WIDTH: f32 = 188.0;
pub const PAGE_PADDING: f32 = 28.0;
pub const DEFAULT_WINDOW_SIZE: [f32; 2] = [1280.0, 860.0];
pub const MIN_WINDOW_SIZE: [f32; 2] = [860.0, 620.0];
/// Settings pages deliberately scroll without a visible track. Wheel,
/// trackpad, drag, and the page keys below remain available.
pub const SCROLL_BAR_VISIBILITY: egui::scroll_area::ScrollBarVisibility =
    egui::scroll_area::ScrollBarVisibility::AlwaysHidden;

/// Handles Page Up/Page Down for the scroll area that contains `ui`.
///
/// Text fields keep their keyboard focus: paging is ignored while egui is
/// listening for text input.
pub fn handle_page_keys(ui: &Ui) {
    if ui.ctx().egui_wants_keyboard_input() {
        return;
    }
    let page = ui.clip_rect().height() * 0.9;
    if page <= 0.0 {
        return;
    }
    let delta = if ui.input(|input| input.key_pressed(egui::Key::PageDown)) {
        -page
    } else if ui.input(|input| input.key_pressed(egui::Key::PageUp)) {
        page
    } else {
        return;
    };
    ui.scroll_with_delta_animation(Vec2::new(0.0, delta), egui::style::ScrollAnimation::none());
}

pub fn configure(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    let mut style = (*ctx.style_of(egui::Theme::Dark)).clone();
    let mut visuals = egui::Visuals::dark();

    visuals.panel_fill = BG;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = INPUT;
    visuals.text_edit_bg_color = Some(INPUT);
    visuals.faint_bg_color = SURFACE_ALT;
    visuals.code_bg_color = SURFACE_ALT;
    visuals.window_corner_radius = CornerRadius::same(CARD_RADIUS);
    visuals.menu_corner_radius = CornerRadius::same(8);
    visuals.window_stroke = Stroke::new(1.0, BORDER);
    visuals.hyperlink_color = ACCENT;
    visuals.warn_fg_color = WARNING;
    visuals.error_fg_color = ERROR;
    visuals.selection.bg_fill = ACCENT.gamma_multiply(0.32);
    visuals.selection.stroke = Stroke::new(1.0, ACCENT);
    visuals.button_frame = true;
    visuals.striped = false;
    visuals.slider_trailing_fill = true;
    visuals.interact_cursor = Some(egui::CursorIcon::PointingHand);

    visuals.widgets.noninteractive.bg_fill = SURFACE;
    visuals.widgets.noninteractive.weak_bg_fill = SURFACE;
    visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.noninteractive.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.inactive.bg_fill = SURFACE_ALT;
    visuals.widgets.inactive.weak_bg_fill = SURFACE_ALT;
    visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.inactive.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.hovered.bg_fill = Color32::from_rgb(0x23, 0x2A, 0x38);
    visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(0x23, 0x2A, 0x38);
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.55));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.active.bg_fill = Color32::from_rgb(0x2B, 0x34, 0x45);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(0x2B, 0x34, 0x45);
    visuals.widgets.active.bg_stroke = Stroke::new(1.0, ACCENT);
    visuals.widgets.active.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.active.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.open.bg_fill = SURFACE_ALT;
    visuals.widgets.open.weak_bg_fill = SURFACE_ALT;
    visuals.widgets.open.bg_stroke = Stroke::new(1.0, BORDER);
    visuals.widgets.open.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.open.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    style.visuals = visuals;
    style.animation_time = 0.12;
    style.spacing.item_spacing = Vec2::new(10.0, 10.0);
    style.spacing.button_padding = Vec2::new(14.0, 9.0);
    style.spacing.interact_size = Vec2::new(36.0, 32.0);
    style.spacing.slider_width = 220.0;
    style.spacing.combo_width = 160.0;
    style.spacing.text_edit_width = 280.0;
    style.spacing.indent = 18.0;
    style.spacing.scroll.floating = false;
    style.spacing.scroll.bar_width = 12.0;
    style.spacing.scroll.bar_inner_margin = 6.0;
    style.spacing.scroll.bar_outer_margin = 4.0;
    style.spacing.scroll.handle_min_length = 28.0;
    style.text_styles = [
        (TextStyle::Heading, FontId::proportional(26.0)),
        (TextStyle::Body, FontId::proportional(15.5)),
        (TextStyle::Button, FontId::proportional(15.0)),
        (TextStyle::Small, FontId::proportional(13.0)),
        (TextStyle::Monospace, FontId::monospace(14.0)),
    ]
    .into();

    ctx.set_style_of(egui::Theme::Dark, style);
}

pub fn card_frame() -> Frame {
    Frame::new()
        .fill(SURFACE)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(Margin::same(18))
}

/// Paints the active/inactive profile marker instead of relying on a font
/// glyph that the bundled fonts may not contain.
pub fn profile_marker(ui: &mut Ui, active: bool, language: Language) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    if active {
        painter.circle_filled(center, 4.5, ACCENT);
    } else {
        painter.circle_stroke(center, 4.5, Stroke::new(1.0, MUTED));
    }
    let label = if active {
        Key::ProfilesActiveMarker.text(language)
    } else {
        Key::ProfilesInactiveMarker.text(language)
    };
    let _ = response.on_hover_text(label);
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_frame().show(ui, add).inner
}

pub fn section_title(ui: &mut Ui, title: &str, help: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).strong().color(TEXT));
        if let Some(help) = help {
            ui.label(RichText::new("?").small().color(ACCENT))
                .on_hover_text(help);
        }
    });
    ui.add_space(2.0);
}

pub fn help_text(ui: &mut Ui, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).small().color(MUTED)).wrap());
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(26.0).strong().color(TEXT));
    ui.add(egui::Label::new(RichText::new(subtitle).size(14.0).color(MUTED)).wrap());
}

pub fn primary_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        Button::new(RichText::new(text.into()).color(ACCENT_INK))
            .fill(ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(CONTROL_RADIUS)),
    )
}

pub fn secondary_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        Button::new(RichText::new(text.into()).color(TEXT))
            .fill(SURFACE_ALT)
            .stroke(Stroke::new(1.0, BORDER))
            .corner_radius(CornerRadius::same(CONTROL_RADIUS)),
    )
}

pub fn ghost_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        Button::new(RichText::new(text.into()).color(MUTED))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(CONTROL_RADIUS)),
    )
}

pub fn status_chip(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(color.gamma_multiply(0.14))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.5)))
        .corner_radius(CornerRadius::same(u8::MAX))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.label(RichText::new(text).small().color(color));
        });
}

pub fn banner(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(color.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .inner_margin(Margin::symmetric(12, 8))
        .show(ui, |ui| {
            ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
        });
}

pub fn segmented<T: PartialEq + Copy>(
    ui: &mut Ui,
    value: &mut T,
    options: &[(T, &'static str)],
) -> bool {
    let mut changed = false;
    Frame::new()
        .fill(SURFACE_ALT)
        .stroke(Stroke::new(1.0, BORDER))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (option, label) in options {
                    let selected = *value == *option;
                    let text =
                        RichText::new(*label).color(if selected { ACCENT_INK } else { MUTED });
                    let button = Button::new(text)
                        .fill(if selected {
                            ACCENT
                        } else {
                            Color32::TRANSPARENT
                        })
                        .stroke(Stroke::NONE)
                        .corner_radius(CornerRadius::same(4))
                        .min_size(Vec2::new(40.0, 24.0));
                    if ui.add(button).clicked() {
                        *value = *option;
                        changed = true;
                    }
                }
            });
        });
    changed
}

pub fn slider_row<T>(
    ui: &mut Ui,
    label: &str,
    value: &mut T,
    range: RangeInclusive<T>,
    suffix: &str,
) -> bool
where
    T: egui::emath::Numeric + std::fmt::Display,
{
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(label).color(MUTED));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(4.0);
                ui.label(
                    RichText::new(format!("{value}{suffix}"))
                        .monospace()
                        .color(TEXT),
                );
            });
        });
        ui.add(
            egui::Slider::new(value, range)
                .show_value(false)
                .trailing_fill(true),
        )
        .changed()
    })
    .inner
}

pub fn value_row(ui: &mut Ui, label: &str, value: impl Into<String>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(label).color(MUTED));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_space(4.0);
            ui.label(RichText::new(value.into()).monospace().color(TEXT));
        });
    });
}

/// A progress bar that never asks the layout for an infinite width.
pub fn progress_bar(ui: &mut Ui, value: f32) {
    let width = (ui.available_width() - 2.0).max(80.0);
    ui.add(
        egui::ProgressBar::new(value)
            .desired_width(width)
            .show_percentage(),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[allow(clippy::assertions_on_constants)]
    fn theme_keeps_text_legible_and_scrollbars_hidden() {
        let ctx = egui::Context::default();
        configure(&ctx);
        let style = ctx.style_of(egui::Theme::Dark);
        let text_size = |text_style: TextStyle| style.text_styles[&text_style].size;

        assert!(text_size(TextStyle::Heading) >= 26.0);
        assert!(text_size(TextStyle::Body) >= 15.5);
        assert!(text_size(TextStyle::Button) >= 15.0);
        assert!(text_size(TextStyle::Small) >= 13.0);
        assert!(text_size(TextStyle::Monospace) >= 14.0);

        assert!(style.spacing.item_spacing.x >= 10.0);
        assert!(style.spacing.item_spacing.y >= 10.0);
        assert!(style.spacing.button_padding.x >= 14.0);
        assert!(style.spacing.button_padding.y >= 9.0);
        assert!(style.spacing.interact_size.x >= 36.0);
        assert!(style.spacing.interact_size.y >= 32.0);
        assert!(style.spacing.slider_width >= 220.0);
        assert!(style.spacing.combo_width >= 160.0);
        assert!(style.spacing.text_edit_width >= 280.0);

        assert!(SIDEBAR_WIDTH >= 188.0);
        assert!(PAGE_PADDING >= 28.0);
        assert!(card_frame().inner_margin.left >= 18);

        assert_eq!(DEFAULT_WINDOW_SIZE, [1280.0, 860.0]);
        assert_eq!(MIN_WINDOW_SIZE, [860.0, 620.0]);
        assert!(DEFAULT_WINDOW_SIZE[0] >= 1200.0);
        assert!(DEFAULT_WINDOW_SIZE[1] >= 840.0);
        assert!(DEFAULT_WINDOW_SIZE[0] > MIN_WINDOW_SIZE[0]);
        assert!(DEFAULT_WINDOW_SIZE[1] > MIN_WINDOW_SIZE[1]);

        assert_eq!(
            SCROLL_BAR_VISIBILITY,
            egui::scroll_area::ScrollBarVisibility::AlwaysHidden
        );
    }

    fn key_event(key: egui::Key) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        }
    }

    fn run_scroll_frame(ctx: &egui::Context, events: Vec<egui::Event>) -> f32 {
        let mut offset = 0.0;
        for pass in 0..2 {
            let input = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events: if pass == 0 {
                    events.clone()
                } else {
                    Vec::new()
                },
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| {
                let scroll = egui::ScrollArea::vertical()
                    .id_salt("page_key_test")
                    .show(ui, |ui| {
                        handle_page_keys(ui);
                        for index in 0..80 {
                            ui.label(format!("Строка {index}"));
                        }
                    });
                offset = scroll.state.clamped_offset().y;
            });
            output.textures_delta.clear();
        }
        offset
    }

    #[test]
    fn profile_marker_paints_circles_instead_of_text_glyphs() {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            profile_marker(ui, true, Language::English);
            profile_marker(ui, false, Language::English);
        });
        output.textures_delta.clear();
        let circles = output
            .shapes
            .iter()
            .filter(|clipped| matches!(clipped.shape, egui::Shape::Circle(_)))
            .count();
        assert!(
            circles >= 2,
            "expected two painted profile markers, got {circles}"
        );
    }

    #[test]
    fn page_keys_scroll_the_scroll_area() {
        let ctx = egui::Context::default();
        configure(&ctx);

        assert_eq!(run_scroll_frame(&ctx, vec![]), 0.0);
        let down = run_scroll_frame(&ctx, vec![key_event(egui::Key::PageDown)]);
        assert!(down > 0.0, "Page Down should scroll down, got {down}");
        let up = run_scroll_frame(&ctx, vec![key_event(egui::Key::PageUp)]);
        assert!(
            up < down,
            "Page Up should scroll back towards the top, got {up} after {down}"
        );
    }
}
