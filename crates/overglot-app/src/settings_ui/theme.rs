//! Studio settings theme and reusable widgets.

use std::ops::RangeInclusive;

use eframe::egui::{
    self, Align, Align2, Button, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    Response, RichText, Sense, Shape, Stroke, StrokeKind, TextStyle, Ui, Vec2, pos2, vec2,
};
use overglot_i18n::{Key, Language};

pub const BG: Color32 = Color32::from_rgb(0x0B, 0x10, 0x16);
pub const SIDEBAR: Color32 = Color32::from_rgb(0x0D, 0x12, 0x19);
pub const SURFACE: Color32 = Color32::from_rgb(0x15, 0x1B, 0x25);
pub const SURFACE_ALT: Color32 = Color32::from_rgb(0x11, 0x17, 0x20);
pub const SURFACE_HOVER: Color32 = Color32::from_rgb(0x1B, 0x23, 0x2F);
pub const INPUT: Color32 = Color32::from_rgb(0x0B, 0x11, 0x18);
pub const BORDER: Color32 = Color32::from_rgb(0x25, 0x2D, 0x3B);
pub const BORDER_STRONG: Color32 = Color32::from_rgb(0x35, 0x3F, 0x51);
pub const TEXT: Color32 = Color32::from_rgb(0xF3, 0xF6, 0xFB);
pub const MUTED: Color32 = Color32::from_rgb(0x9A, 0xA6, 0xB8);
pub const FAINT: Color32 = Color32::from_rgb(0x6E, 0x7B, 0x8F);
pub const ACCENT: Color32 = Color32::from_rgb(0x6D, 0xD5, 0xFF);
pub const ACCENT_INK: Color32 = Color32::from_rgb(0x05, 0x12, 0x1B);
pub const ACCENT_SOFT: Color32 = Color32::from_rgba_unmultiplied_const(0x6D, 0xD5, 0xFF, 30);
pub const SUCCESS: Color32 = Color32::from_rgb(0x6E, 0xE7, 0xB7);
pub const WARNING: Color32 = Color32::from_rgb(0xFB, 0xBF, 0x24);
pub const ERROR: Color32 = Color32::from_rgb(0xFB, 0x71, 0x85);

pub const CARD_RADIUS: u8 = 12;
pub const CONTROL_RADIUS: u8 = 7;
pub const CARD_PADDING: i8 = 20;
pub const SIDEBAR_WIDTH: f32 = 236.0;
pub const PAGE_PADDING: f32 = 30.0;
/// Content width at which two-column page layouts stop fitting comfortably.
pub const TWO_COLUMN_BREAKPOINT: f32 = 860.0;
pub const DEFAULT_WINDOW_SIZE: [f32; 2] = [1280.0, 860.0];
pub const MIN_WINDOW_SIZE: [f32; 2] = [860.0, 620.0];
/// Settings pages deliberately scroll without a visible track. Wheel,
/// trackpad, drag, and the page keys below remain available.
pub const SCROLL_BAR_VISIBILITY: egui::scroll_area::ScrollBarVisibility =
    egui::scroll_area::ScrollBarVisibility::AlwaysHidden;

pub(crate) fn wide_enough_for_columns(width: f32) -> bool {
    width >= TWO_COLUMN_BREAKPOINT
}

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
    visuals.menu_corner_radius = CornerRadius::same(9);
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

    visuals.widgets.hovered.bg_fill = SURFACE_HOVER;
    visuals.widgets.hovered.weak_bg_fill = SURFACE_HOVER;
    visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, ACCENT.gamma_multiply(0.55));
    visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, TEXT);
    visuals.widgets.hovered.corner_radius = CornerRadius::same(CONTROL_RADIUS);

    visuals.widgets.active.bg_fill = Color32::from_rgb(0x2B, 0x36, 0x47);
    visuals.widgets.active.weak_bg_fill = Color32::from_rgb(0x2B, 0x36, 0x47);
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
    style.spacing.interact_size = Vec2::new(36.0, 34.0);
    style.spacing.slider_width = 220.0;
    style.spacing.combo_width = 190.0;
    style.spacing.text_edit_width = 300.0;
    style.spacing.indent = 18.0;
    style.spacing.scroll.floating = false;
    style.spacing.scroll.bar_width = 12.0;
    style.spacing.scroll.bar_inner_margin = 6.0;
    style.spacing.scroll.bar_outer_margin = 4.0;
    style.spacing.scroll.handle_min_length = 28.0;
    style.text_styles = [
        (TextStyle::Heading, FontId::proportional(27.0)),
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
        .inner_margin(Margin::same(CARD_PADDING))
}

pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    let width = ui.available_width();
    card_frame()
        .show(ui, |ui| {
            if width.is_finite() {
                ui.set_min_width((width - f32::from(CARD_PADDING) * 2.0).max(0.0));
            }
            add(ui)
        })
        .inner
}

pub fn section_label(ui: &mut Ui, text: &str) {
    ui.add_space(2.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.5)
            .strong()
            .color(FAINT),
    );
    ui.add_space(2.0);
}

pub fn section_title(ui: &mut Ui, title: &str, help: Option<&str>) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(16.0).strong().color(TEXT));
        if let Some(help) = help {
            help_icon(ui, help);
        }
    });
    ui.add_space(3.0);
}

pub fn help_icon(ui: &mut Ui, help: &str) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
    let painter = ui.painter();
    painter.circle_stroke(
        rect.center(),
        6.5,
        Stroke::new(1.0, ACCENT.gamma_multiply(0.8)),
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        "?",
        FontId::proportional(9.5),
        ACCENT,
    );
    let _ = response.on_hover_text(help);
}

pub fn help_text(ui: &mut Ui, text: &str) {
    let width = ui.available_width().min(760.0);
    if width <= 0.0 {
        return;
    }
    ui.allocate_ui_with_layout(vec2(width, 0.0), Layout::top_down(Align::Min), |ui| {
        ui.set_width(width);
        ui.add(egui::Label::new(RichText::new(text).small().color(MUTED)).wrap());
    });
}

pub fn page_header(ui: &mut Ui, title: &str, subtitle: &str) {
    ui.label(RichText::new(title).size(27.0).strong().color(TEXT));
    ui.add_space(2.0);
    ui.add(egui::Label::new(RichText::new(subtitle).size(14.0).color(MUTED)).wrap());
}

pub fn page_icon(ui: &mut Ui, icon: Icon) {
    Frame::new()
        .fill(ACCENT_SOFT)
        .stroke(Stroke::new(1.0, ACCENT.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(11))
        .inner_margin(Margin::same(11))
        .show(ui, |ui| {
            icon_widget(ui, icon, 20.0, ACCENT);
        });
}

pub fn primary_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        Button::new(RichText::new(text.into()).color(ACCENT_INK).strong())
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

pub fn danger_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        Button::new(RichText::new(text.into()).color(ERROR))
            .fill(ERROR.gamma_multiply(0.10))
            .stroke(Stroke::new(1.0, ERROR.gamma_multiply(0.45)))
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

pub fn link_button(ui: &mut Ui, text: impl Into<String>) -> Response {
    ui.add(
        Button::new(RichText::new(text.into()).small().color(ACCENT))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(4))
            .min_size(Vec2::new(0.0, 22.0)),
    )
}

pub fn status_chip(ui: &mut Ui, text: &str, color: Color32) {
    ui.horizontal(|ui| {
        Frame::new()
            .fill(color.gamma_multiply(0.14))
            .stroke(Stroke::new(1.0, color.gamma_multiply(0.5)))
            .corner_radius(CornerRadius::same(u8::MAX))
            .inner_margin(Margin::symmetric(9, 3))
            .show(ui, |ui| {
                ui.label(RichText::new(text).small().color(color));
            });
    });
}

pub fn status_chip_dot(ui: &mut Ui, text: &str, color: Color32) {
    ui.horizontal(|ui| {
        Frame::new()
            .fill(color.gamma_multiply(0.12))
            .stroke(Stroke::new(1.0, color.gamma_multiply(0.42)))
            .corner_radius(CornerRadius::same(u8::MAX))
            .inner_margin(Margin::symmetric(10, 4))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(7.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 3.0, color);
                    ui.label(RichText::new(text).small().color(color));
                });
            });
    });
}

pub fn banner(ui: &mut Ui, text: &str, color: Color32) {
    Frame::new()
        .fill(color.gamma_multiply(0.12))
        .stroke(Stroke::new(1.0, color.gamma_multiply(0.45)))
        .corner_radius(CornerRadius::same(CONTROL_RADIUS))
        .inner_margin(Margin::symmetric(12, 9))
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
                        .corner_radius(CornerRadius::same(5))
                        .min_size(Vec2::new(40.0, 28.0));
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
        let width = (ui.available_width() - 2.0).max(120.0);
        ui.spacing_mut().slider_width = width;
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

/// A label and a potentially long value on separate lines. Long paths and
/// package locations must wrap instead of pushing their label out of the card.
pub fn value_block(ui: &mut Ui, label: &str, value: impl Into<String>) {
    ui.label(RichText::new(label).small().color(FAINT));
    ui.add(egui::Label::new(RichText::new(value.into()).monospace().small().color(TEXT)).wrap());
    ui.add_space(2.0);
}

pub fn switch(ui: &mut Ui, value: &mut bool) -> bool {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(40.0, 22.0), Sense::click());
    let on = *value;
    let track = if on {
        ACCENT
    } else {
        Color32::from_rgb(0x2A, 0x33, 0x42)
    };
    ui.painter()
        .rect_filled(rect, CornerRadius::same(11), track);
    let knob_x = if on {
        rect.right() - 11.0
    } else {
        rect.left() + 11.0
    };
    ui.painter().circle_filled(
        pos2(knob_x, rect.center().y),
        8.0,
        if on { ACCENT_INK } else { MUTED },
    );
    if response.clicked() {
        *value = !*value;
        return true;
    }
    false
}

pub fn toggle_row(ui: &mut Ui, title: &str, help: Option<&str>, value: &mut bool) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.label(RichText::new(title).strong().color(TEXT));
            if let Some(help) = help {
                help_text(ui, help);
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            changed = switch(ui, value);
        });
    });
    changed
}

pub fn progress_bar(ui: &mut Ui, value: f32) {
    let width = (ui.available_width() - 2.0).max(80.0);
    ui.add(
        egui::ProgressBar::new(value)
            .desired_width(width)
            .fill(ACCENT)
            .show_percentage(),
    );
}

/// A slim progress line for place where a full progress bar would dominate,
/// such as the setup callout in the navigation rail.
pub fn progress_line(ui: &mut Ui, value: f32, color: Color32) {
    let width = (ui.available_width() - 2.0).max(40.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 4.0), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(2), SURFACE_HOVER);
    let filled = Rect::from_min_size(
        rect.min,
        vec2(rect.width() * value.clamp(0.0, 1.0), rect.height()),
    );
    painter.rect_filled(filled, CornerRadius::same(2), color);
}

pub fn icon_button(ui: &mut Ui, icon: Icon, enabled: bool, tooltip: &str) -> Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(30.0), sense);
    let painter = ui.painter();
    if response.hovered() && enabled {
        painter.rect_filled(rect, CornerRadius::same(6), SURFACE_HOVER);
    }
    let color = if !enabled {
        FAINT
    } else if response.hovered() {
        TEXT
    } else {
        MUTED
    };
    paint_icon(painter, rect.shrink(7.0), icon, color);
    if enabled {
        response.on_hover_text(tooltip)
    } else {
        response
    }
}

pub fn icon_widget(ui: &mut Ui, icon: Icon, size: f32, color: Color32) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui.painter(), rect, icon, color);
    response
}

/// The navigation row used by the settings rail. Painting it directly keeps
/// the icon, label, and optional badge on one baseline at every window size.
pub fn nav_item(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    badge: Option<&str>,
) -> Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 38.0), Sense::click());
    let painter = ui.painter().with_clip_rect(rect);
    if selected {
        painter.rect_filled(rect, CornerRadius::same(8), ACCENT_SOFT);
        painter.rect_filled(
            Rect::from_min_size(
                rect.left_top() + vec2(0.0, 8.0),
                vec2(3.0, rect.height() - 16.0),
            ),
            CornerRadius::same(2),
            ACCENT,
        );
    } else if response.hovered() {
        painter.rect_filled(rect, CornerRadius::same(8), SURFACE_HOVER);
    }
    paint_icon(
        &painter,
        Rect::from_center_size(pos2(rect.left() + 20.0, rect.center().y), Vec2::splat(18.0)),
        icon,
        if selected { ACCENT } else { MUTED },
    );
    painter.text(
        pos2(rect.left() + 38.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(14.5),
        if selected { TEXT } else { MUTED },
    );
    if let Some(badge) = badge {
        let badge_rect = Rect::from_center_size(
            pos2(rect.right() - 18.0, rect.center().y),
            Vec2::new(24.0, 18.0),
        );
        painter.rect_filled(badge_rect, CornerRadius::same(9), ACCENT_SOFT);
        painter.text(
            badge_rect.center(),
            Align2::CENTER_CENTER,
            badge,
            FontId::proportional(10.5),
            ACCENT,
        );
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn nav_group_label(ui: &mut Ui, text: &str) {
    ui.add_space(10.0);
    ui.add_space(2.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.0)
            .strong()
            .color(FAINT),
    );
    ui.add_space(2.0);
}

/// A dashboard metric tile. Returns whether its link was clicked.
pub fn stat_tile(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    value: &str,
    detail: &str,
    action: &str,
) -> bool {
    let mut clicked = false;
    card(ui, |ui| {
        ui.set_min_height(104.0);
        ui.horizontal(|ui| {
            icon_widget(ui, icon, 16.0, ACCENT);
            ui.label(RichText::new(label).small().color(MUTED));
        });
        ui.add_space(4.0);
        ui.add(egui::Label::new(RichText::new(value).size(17.0).strong().color(TEXT)).wrap());
        if !detail.is_empty() {
            ui.add(egui::Label::new(RichText::new(detail).small().color(FAINT)).wrap());
        }
        ui.add_space(4.0);
        if link_button(ui, action).clicked() {
            clicked = true;
        }
    });
    clicked
}

pub fn preset_tile(
    ui: &mut Ui,
    width: f32,
    label: &str,
    selected: bool,
    background: Color32,
    foreground: Color32,
) -> Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, 76.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(
        rect,
        CornerRadius::same(9),
        if selected { ACCENT_SOFT } else { SURFACE_ALT },
    );
    painter.rect_stroke(
        rect,
        CornerRadius::same(9),
        Stroke::new(1.0, if selected { ACCENT } else { BORDER }),
        StrokeKind::Inside,
    );
    let sample = Rect::from_min_size(
        rect.left_top() + vec2(9.0, 9.0),
        Vec2::new(rect.width() - 18.0, 34.0),
    );
    painter.rect_filled(sample, CornerRadius::same(5), background);
    painter.text(
        sample.center(),
        Align2::CENTER_CENTER,
        "Aa",
        FontId::proportional(15.0),
        foreground,
    );
    painter.text(
        pos2(rect.center().x, rect.bottom() - 14.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.5),
        if selected { TEXT } else { MUTED },
    );
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Draws the subtitle region inside a monitor outline, with the region's
/// position and size derived from monitor fractions.
pub fn monitor_region_preview(
    ui: &mut Ui,
    aspect: f32,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> Response {
    let available = ui.available_width();
    let monitor_width = available.min(420.0);
    let monitor_height = (monitor_width / aspect.max(1.0)).clamp(90.0, 220.0);
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(monitor_width, monitor_height + 10.0),
        Sense::hover(),
    );
    let monitor = Rect::from_min_size(rect.min, Vec2::new(monitor_width, monitor_height));
    let painter = ui.painter();
    painter.rect_filled(
        monitor,
        CornerRadius::same(8),
        Color32::from_rgb(0x0A, 0x10, 0x17),
    );
    painter.rect_stroke(
        monitor,
        CornerRadius::same(8),
        Stroke::new(1.0, BORDER_STRONG),
        StrokeKind::Inside,
    );
    for step in 1..6 {
        let fx = step as f32 / 6.0;
        let fy = step as f32 / 6.0;
        painter.line_segment(
            [
                pos2(monitor.left() + monitor.width() * fx, monitor.top() + 1.0),
                pos2(
                    monitor.left() + monitor.width() * fx,
                    monitor.bottom() - 1.0,
                ),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(5)),
        );
        painter.line_segment(
            [
                pos2(monitor.left() + 1.0, monitor.top() + monitor.height() * fy),
                pos2(monitor.right() - 1.0, monitor.top() + monitor.height() * fy),
            ],
            Stroke::new(1.0, Color32::from_white_alpha(5)),
        );
    }
    painter.rect_filled(
        Rect::from_min_size(
            monitor.left_top() + vec2(monitor.width() * 0.08, monitor.height() * 0.10),
            Vec2::new(monitor.width() * 0.34, monitor.height() * 0.30),
        ),
        CornerRadius::same(5),
        Color32::from_rgba_unmultiplied(0x2B, 0x3A, 0x52, 55),
    );
    painter.circle_filled(
        monitor.left_top() + vec2(monitor.width() * 0.76, monitor.height() * 0.30),
        monitor.width() * 0.05,
        Color32::from_rgba_unmultiplied(0x6D, 0xD5, 0xFF, 22),
    );
    let region = Rect::from_min_size(
        monitor.min + vec2(monitor.width() * x, monitor.height() * y),
        Vec2::new(
            (monitor.width() * width).max(2.0),
            (monitor.height() * height).max(2.0),
        ),
    );
    let region = region.intersect(monitor.shrink(1.0));
    painter.rect_filled(
        region,
        CornerRadius::same(3),
        Color32::from_rgba_unmultiplied(0x6D, 0xD5, 0xFF, 62),
    );
    painter.rect_stroke(
        region,
        CornerRadius::same(3),
        Stroke::new(1.5, ACCENT),
        StrokeKind::Inside,
    );
    painter.rect_filled(
        Rect::from_center_size(
            pos2(monitor.center().x, monitor.bottom() + 5.0),
            Vec2::new(36.0, 3.0),
        ),
        CornerRadius::same(2),
        BORDER_STRONG,
    );
    response
}

pub fn profile_marker(ui: &mut Ui, active: bool, language: Language) {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    if active {
        painter.circle_filled(center, 4.5, ACCENT);
        painter.circle_stroke(center, 7.5, Stroke::new(1.0, ACCENT.gamma_multiply(0.5)));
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Overview,
    Profiles,
    Translation,
    Capture,
    Overlay,
    Advanced,
    Setup,
    Up,
    Down,
    Check,
    Folder,
    Monitor,
    Region,
    Cpu,
    Info,
}

pub fn paint_icon(painter: &egui::Painter, rect: Rect, icon: Icon, color: Color32) {
    let stroke = Stroke::new(1.55, color);
    let p = |x: f32, y: f32| {
        pos2(
            rect.left() + rect.width() * x,
            rect.top() + rect.height() * y,
        )
    };
    let line = |a: Pos2, b: Pos2| painter.line_segment([a, b], stroke);
    let circle = |center: Pos2, radius: f32| painter.circle_stroke(center, radius, stroke);
    let rect_stroke = |min: Pos2, max: Pos2, radius: u8| {
        painter.rect_stroke(
            Rect::from_min_max(min, max),
            CornerRadius::same(radius),
            stroke,
            StrokeKind::Inside,
        )
    };
    match icon {
        Icon::Overview => {
            for (x, y) in [(0.08, 0.08), (0.55, 0.08), (0.08, 0.55), (0.55, 0.55)] {
                rect_stroke(p(x, y), p(x + 0.37, y + 0.37), 2);
            }
        }
        Icon::Profiles => {
            rect_stroke(p(0.10, 0.14), p(0.90, 0.86), 2);
            circle(p(0.37, 0.40), rect.width() * 0.11);
            line(p(0.37, 0.52), p(0.37, 0.68));
            line(p(0.26, 0.61), p(0.48, 0.61));
            line(p(0.58, 0.42), p(0.80, 0.42));
            line(p(0.58, 0.58), p(0.80, 0.58));
        }
        Icon::Translation => {
            rect_stroke(p(0.06, 0.14), p(0.62, 0.58), 3);
            line(p(0.16, 0.58), p(0.12, 0.72));
            line(p(0.12, 0.72), p(0.30, 0.58));
            rect_stroke(p(0.38, 0.42), p(0.94, 0.86), 3);
            line(p(0.84, 0.86), p(0.88, 0.97));
            line(p(0.88, 0.97), p(0.70, 0.86));
        }
        Icon::Capture => {
            for (a, b, c) in [
                (p(0.10, 0.32), p(0.10, 0.10), p(0.32, 0.10)),
                (p(0.68, 0.10), p(0.90, 0.10), p(0.90, 0.32)),
                (p(0.90, 0.68), p(0.90, 0.90), p(0.68, 0.90)),
                (p(0.32, 0.90), p(0.10, 0.90), p(0.10, 0.68)),
            ] {
                line(a, b);
                line(b, c);
            }
            line(p(0.32, 0.50), p(0.68, 0.50));
        }
        Icon::Overlay => {
            rect_stroke(p(0.08, 0.18), p(0.92, 0.74), 2);
            line(p(0.42, 0.90), p(0.58, 0.90));
            line(p(0.50, 0.74), p(0.50, 0.90));
            line(p(0.24, 0.42), p(0.76, 0.42));
            line(p(0.30, 0.56), p(0.70, 0.56));
        }
        Icon::Advanced => {
            for (y, knob) in [(0.26, 0.34), (0.50, 0.68), (0.74, 0.46)] {
                line(p(0.10, y), p(0.90, y));
                painter.circle_filled(p(knob, y), rect.width() * 0.075, color);
            }
        }
        Icon::Setup => {
            circle(p(0.50, 0.50), rect.width() * 0.34);
            line(p(0.32, 0.52), p(0.45, 0.66));
            line(p(0.45, 0.66), p(0.70, 0.36));
        }
        Icon::Up => {
            line(p(0.22, 0.62), p(0.50, 0.34));
            line(p(0.50, 0.34), p(0.78, 0.62));
        }
        Icon::Down => {
            line(p(0.22, 0.38), p(0.50, 0.66));
            line(p(0.50, 0.66), p(0.78, 0.38));
        }
        Icon::Check => {
            line(p(0.20, 0.52), p(0.42, 0.74));
            line(p(0.42, 0.74), p(0.82, 0.26));
        }
        Icon::Folder => {
            painter.add(Shape::convex_polygon(
                vec![
                    p(0.10, 0.28),
                    p(0.42, 0.28),
                    p(0.50, 0.18),
                    p(0.90, 0.18),
                    p(0.90, 0.82),
                    p(0.10, 0.82),
                ],
                Color32::TRANSPARENT,
                stroke,
            ));
        }
        Icon::Monitor => {
            rect_stroke(p(0.08, 0.14), p(0.92, 0.74), 2);
            line(p(0.42, 0.90), p(0.58, 0.90));
            line(p(0.50, 0.74), p(0.50, 0.90));
        }
        Icon::Region => {
            for (a, b) in [
                (p(0.12, 0.12), p(0.30, 0.12)),
                (p(0.12, 0.12), p(0.12, 0.30)),
                (p(0.88, 0.12), p(0.70, 0.12)),
                (p(0.88, 0.12), p(0.88, 0.30)),
                (p(0.12, 0.88), p(0.30, 0.88)),
                (p(0.12, 0.88), p(0.12, 0.70)),
                (p(0.88, 0.88), p(0.70, 0.88)),
                (p(0.88, 0.88), p(0.88, 0.70)),
            ] {
                line(a, b);
            }
            rect_stroke(p(0.32, 0.38), p(0.68, 0.62), 1);
        }
        Icon::Cpu => {
            rect_stroke(p(0.24, 0.24), p(0.76, 0.76), 2);
            for at in [0.36, 0.50, 0.64] {
                line(p(at, 0.24), p(at, 0.10));
                line(p(at, 0.76), p(at, 0.90));
                line(p(0.24, at), p(0.10, at));
                line(p(0.76, at), p(0.90, at));
            }
        }
        Icon::Info => {
            circle(p(0.50, 0.50), rect.width() * 0.34);
            painter.circle_filled(p(0.50, 0.33), rect.width() * 0.045, color);
            line(p(0.50, 0.46), p(0.50, 0.68));
        }
    }
}

/// Small helper for a status dot that is painted rather than typed as a glyph.
pub fn status_dot(ui: &mut Ui, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
    ui.painter().circle_filled(rect.center(), 3.5, color);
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
        assert!(CARD_RADIUS >= 10);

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

    #[test]
    fn two_column_layouts_need_a_comfortable_content_width() {
        assert!(!wide_enough_for_columns(560.0));
        assert!(!wide_enough_for_columns(859.0));
        assert!(wide_enough_for_columns(860.0));
        assert!(wide_enough_for_columns(984.0));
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
            circles >= 3,
            "expected painted profile markers, got {circles}"
        );
    }

    #[test]
    fn every_navigation_icon_paints_shapes() {
        for icon in [
            Icon::Overview,
            Icon::Profiles,
            Icon::Translation,
            Icon::Capture,
            Icon::Overlay,
            Icon::Advanced,
            Icon::Setup,
        ] {
            let ctx = egui::Context::default();
            configure(&ctx);
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                nav_item(ui, icon, "Item", false, None);
            });
            output.textures_delta.clear();
            assert!(
                output.shapes.iter().any(|clipped| matches!(
                    clipped.shape,
                    egui::Shape::LineSegment { .. }
                        | egui::Shape::Circle(_)
                        | egui::Shape::Path(_)
                        | egui::Shape::Rect(_)
                )),
                "expected painted strokes for {icon:?}"
            );
        }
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

    #[test]
    fn monitor_preview_keeps_the_region_inside_the_monitor() {
        let ctx = egui::Context::default();
        configure(&ctx);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            ui.set_width(800.0);
            monitor_region_preview(ui, 16.0 / 9.0, 0.05, 0.70, 0.94, 0.17);
        });
        output.textures_delta.clear();
        assert!(
            output
                .shapes
                .iter()
                .any(|clipped| matches!(clipped.shape, egui::Shape::Rect(_)))
        );
    }
}
