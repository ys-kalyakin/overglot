//! Overlay page composition.

use eframe::egui::{
    self, Align, Button, Color32, CornerRadius, Layout, RichText, ScrollArea, Stroke, Vec2,
};
use overglot_core::{
    AdvanceMode, OutputInfo, OverlayPlacement, OverlayPosition, PlaceholderMode, Rgba,
    TextRevealMode,
};

use super::presets::{self, OverlayGroup, OverlayPreset};
use super::{SettingsApp, theme};

const HISTORY_SLOTS_LABEL: &str = "Предыдущих реплик";
const HISTORY_LINES_LABEL: &str = "Строк в реплике";

impl SettingsApp {
    pub(super) fn overlay_page(&mut self, ui: &mut egui::Ui) {
        if use_wide_layout(ui.available_width()) {
            let total_width = ui.available_width();
            let gap = 16.0;
            let preview_width = (total_width * 0.55).clamp(320.0, total_width - 300.0 - gap);
            let inspector_width = total_width - preview_width - gap;
            let height = ui.available_height();
            ui.horizontal_top(|ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(preview_width, height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ui.set_width(preview_width);
                        self.preview_card(ui);
                    },
                );
                ui.add_space(gap);
                ui.allocate_ui_with_layout(
                    Vec2::new(inspector_width, height),
                    Layout::top_down(Align::Min),
                    |ui| {
                        ScrollArea::vertical()
                            .id_salt("overlay_inspector")
                            .scroll_bar_visibility(theme::SCROLL_BAR_VISIBILITY)
                            .auto_shrink([false, false])
                            .show(ui, |ui| {
                                theme::handle_page_keys(ui);
                                self.overlay_inspector(ui);
                            });
                    },
                );
            });
        } else {
            ScrollArea::vertical()
                .id_salt("overlay_narrow")
                .scroll_bar_visibility(theme::SCROLL_BAR_VISIBILITY)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    theme::handle_page_keys(ui);
                    self.preview_card(ui);
                    ui.add_space(12.0);
                    self.overlay_inspector(ui);
                });
        }
    }

    fn preview_card(&mut self, ui: &mut egui::Ui) {
        let mut show_history = self.preview.state().show_history;
        let mut show_pending = self.preview.state().show_pending;
        let current = self.draft.config().overlay.position;
        let has_manual = current.manual.is_some();
        let mut placement = current.placement;
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                theme::section_title(
                    ui,
                    "Предпросмотр",
                    Some("Панель рисуется тем же кодом, что и настоящий оверлей."),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.checkbox(&mut show_pending, "Ожидание").changed() {
                        self.preview.state_mut().show_pending = show_pending;
                    }
                    if ui.checkbox(&mut show_history, "История").changed() {
                        self.preview.state_mut().show_history = show_history;
                    }
                });
            });
            if theme::segmented(
                ui,
                &mut placement,
                &[
                    (OverlayPlacement::Below, "Снизу"),
                    (OverlayPlacement::Above, "Сверху"),
                    (OverlayPlacement::Overlay, "Поверх"),
                    (OverlayPlacement::Manual, "Вручную"),
                ],
            ) {
                if placement == OverlayPlacement::Manual && !has_manual {
                    self.positioner_message = Some("Сначала разместите панель на экране".into());
                } else {
                    self.draft
                        .edit(|config| config.overlay.position.placement = placement);
                }
            }
            ui.add_space(8.0);
            let style = self.draft.config().overlay.style.clone();
            let position = self.draft.config().overlay.position;
            let output = self.preview_output();
            self.preview.show_canvas(ui, &style, &position, &output);
            if let Some(caption) = self.preview.caption() {
                theme::help_text(ui, caption);
            }
            if let Some(error) = self.preview.last_error() {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            theme::help_text(
                ui,
                "Превью использует стилизованную сцену и не требует разрешения на захват.",
            );
        });
    }

    fn overlay_inspector(&mut self, ui: &mut egui::Ui) {
        let current = presets::current(&self.draft.config().overlay.style);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Пресеты",
                Some("Меняют только внешний вид, не положение."),
            );
            ui.horizontal_wrapped(|ui| {
                for preset in OverlayPreset::ALL {
                    let selected = current == Some(preset);
                    let response = ui.add(
                        Button::new(RichText::new(preset.label()).color(if selected {
                            theme::ACCENT_INK
                        } else {
                            theme::MUTED
                        }))
                        .fill(if selected {
                            theme::ACCENT
                        } else {
                            theme::SURFACE_ALT
                        })
                        .stroke(if selected {
                            Stroke::NONE
                        } else {
                            Stroke::new(1.0, theme::BORDER)
                        })
                        .corner_radius(CornerRadius::same(theme::CONTROL_RADIUS)),
                    );
                    if response.clicked() {
                        self.draft
                            .edit(|config| preset.apply(&mut config.overlay.style));
                    }
                }
                if current.is_none() {
                    theme::status_chip(ui, "Custom", theme::WARNING);
                }
            });
        });

        self.inline_error(ui, "overlay.style");
        self.inline_error(ui, "overlay.position");
        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Положение",
                Some(
                    "Позиция хранится в активном игровом профиле; глобальные [overlay] — значения по умолчанию.",
                ),
            );
            let profile_name = self.controller.active_profile_name().to_owned();
            let profile_position = self.controller.active_profile_overlay_position();
            let global_position = self.controller.global_overlay_position();
            theme::help_text(
                ui,
                &position_source_label(&profile_name, profile_position, global_position),
            );
            let current = self.draft.config().overlay.position;
            let has_manual = current.manual.is_some();
            let mut placement = current.placement;
            if theme::segmented(
                ui,
                &mut placement,
                &[
                    (OverlayPlacement::Below, "Под субтитрами"),
                    (OverlayPlacement::Above, "Над субтитрами"),
                    (OverlayPlacement::Overlay, "Поверх субтитров"),
                    (OverlayPlacement::Manual, "Вручную"),
                ],
            ) {
                if placement == OverlayPlacement::Manual && !has_manual {
                    self.positioner_message = Some("Сначала разместите панель на экране".into());
                } else {
                    self.draft
                        .edit(|config| config.overlay.position.placement = placement);
                }
            }
            let position = self.draft.config().overlay.position;
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                ui.add_enabled_ui(position.placement.is_adjacent(), |ui| {
                    changed |= theme::slider_row(
                        ui,
                        "Отступ от субтитров",
                        &mut config.overlay.position.gap_px,
                        0..=200,
                        " px",
                    );
                });
                changed
            });
            if position.placement == OverlayPlacement::Manual {
                if let Some(manual) = position.manual {
                    theme::help_text(ui, &format!("Вручную: X {}, Y {}", manual.x, manual.y));
                }
            } else if position.placement == OverlayPlacement::Overlay {
                theme::help_text(
                    ui,
                    "Панель по центру субтитров. Для перекрытия нужен KWin capture exclusion.",
                );
            }
            if profile_position.is_some() {
                if ui.button("Использовать глобальные настройки").clicked()
                {
                    match self.controller.clear_overlay_position_override() {
                        Ok(()) => {
                            let merged = self.controller.config().overlay.position;
                            self.draft.apply_saved_position(merged);
                            self.positioner_message =
                                Some("Используются глобальные настройки положения".into());
                            self.status = Some("Профильная позиция сброшена".into());
                            let _ = self.send(super::UiCommand::SettingsChanged);
                        }
                        Err(error) => {
                            self.positioner_message =
                                Some(format!("Не удалось сбросить позицию профиля: {error}"));
                        }
                    }
                }
                theme::help_text(ui, "Сброс удалит сохранённые в профиле ручные координаты.");
            }
            if ui.button("Разместить на экране…").clicked() {
                self.begin_position_selection();
            }
            if let Some(message) = &self.positioner_message {
                theme::help_text(ui, message);
            }
            theme::help_text(
                ui,
                "Перетащите панель на игровом экране; Enter или двойной клик сохраняет, Esc отменяет.",
            );
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(ui, "Текст", None);
            self.font_family_picker(ui);
            ui.add_space(4.0);
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                let mut size = config.overlay.style.font_size;
                ui.horizontal(|ui| {
                    if ui.button("A−").clicked() {
                        size = (size - 1.0).max(6.0);
                        changed = true;
                    }
                    ui.label(
                        RichText::new(format!("{size:.0} px"))
                            .monospace()
                            .color(theme::TEXT),
                    );
                    if ui.button("A+").clicked() {
                        size = (size + 1.0).min(72.0);
                        changed = true;
                    }
                });
                if changed {
                    config.overlay.style.font_size = size;
                }
                changed |= theme::slider_row(
                    ui,
                    "Размер текста",
                    &mut config.overlay.style.font_size,
                    6.0..=72.0,
                    " px",
                );
                changed |= color_edit(ui, "Цвет текста", &mut config.overlay.style.text_color);
                changed
            });
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(ui, "Панель", None);
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                changed |= theme::slider_row(
                    ui,
                    "Ширина панели",
                    &mut config.overlay.style.max_width_px,
                    100..=2000,
                    " px",
                );
                changed |= theme::slider_row(
                    ui,
                    "Внутренние поля",
                    &mut config.overlay.style.padding,
                    0.0..=64.0,
                    " px",
                );
                changed |= theme::slider_row(
                    ui,
                    "Скругление углов",
                    &mut config.overlay.style.corner_radius,
                    0.0..=64.0,
                    " px",
                );
                changed |= background_edit(ui, &mut config.overlay.style.background);
                changed
            });
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "История",
                Some(
                    "Сколько прошлых реплик остаётся на экране и сколько строк помещается в каждой.",
                ),
            );
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                ui.label(RichText::new(HISTORY_SLOTS_LABEL).color(theme::MUTED));
                let mut slots = config.overlay.style.history_slots;
                if theme::segmented(
                    ui,
                    &mut slots,
                    &[(0, "0"), (1, "1"), (2, "2"), (3, "3"), (4, "4")],
                ) {
                    config.overlay.style.history_slots = slots;
                    changed = true;
                }
                ui.add_space(10.0);
                ui.label(RichText::new(HISTORY_LINES_LABEL).color(theme::MUTED));
                let mut lines = config.overlay.style.slot_lines;
                if theme::segmented(ui, &mut lines, &[(1, "1"), (2, "2"), (3, "3"), (4, "4")]) {
                    config.overlay.style.slot_lines = lines;
                    changed = true;
                }
                let mut percent = config.overlay.style.previous_alpha * 100.0;
                if theme::slider_row(ui, "Прозрачность истории", &mut percent, 0.0..=100.0, " %")
                {
                    config.overlay.style.previous_alpha = (percent / 100.0).clamp(0.0, 1.0);
                    changed = true;
                }
                theme::help_text(
                    ui,
                    "«Предыдущих реплик» — сколько прошлых реплик остаётся на экране. «Строк в реплике» — сколько строк текста помещается в одной реплике. Оба значения задают высоту панели.",
                );
                changed
            });
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Пока идёт перевод",
                Some("Что показывать в зарезервированном слоте до ответа провайдера."),
            );
            self.draft.edit_if_changed(|config| {
                let mut placeholder = config.overlay.style.placeholder;
                if theme::segmented(
                    ui,
                    &mut placeholder,
                    &[
                        (PlaceholderMode::Source, "Исходный текст"),
                        (PlaceholderMode::Dots, "Точки"),
                        (PlaceholderMode::None, "Ничего"),
                    ],
                ) {
                    config.overlay.style.placeholder = placeholder;
                    true
                } else {
                    false
                }
            });
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Поведение",
                Some(
                    "Режим диалога и появление текста сохраняются в активном профиле. Минимальное время показа задаётся глобально.",
                ),
            );
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                let mut mode = config.dialogue.advance_mode;
                if theme::segmented(
                    ui,
                    &mut mode,
                    &[
                        (AdvanceMode::Auto, "Авто"),
                        (AdvanceMode::Manual, "Вручную"),
                    ],
                ) {
                    config.dialogue.advance_mode = mode;
                    changed = true;
                }
                theme::help_text(
                    ui,
                    "Авто — игра листает реплики сама, вручную — ждёт игрока.",
                );

                ui.add_space(8.0);
                ui.label(RichText::new("Появление текста").color(theme::MUTED));
                let mut reveal = config.dialogue.text_reveal;
                if theme::segmented(
                    ui,
                    &mut reveal,
                    &[
                        (TextRevealMode::Instant, "Сразу"),
                        (TextRevealMode::Typewriter, "Печатается"),
                    ],
                ) {
                    config.dialogue.text_reveal = reveal;
                    changed = true;
                }
                theme::help_text(
                    ui,
                    "«Сразу» отключает ожидание стабилизации и дописывание для этого профиля. «Печатается» использует задержки из расширенных настроек; если OCR поймал фрагмент, возможен повторный перевод.",
                );

                let auto = min_visible_enabled(config.dialogue.advance_mode);
                ui.add_enabled_ui(auto, |ui| {
                    changed |= theme::slider_row(
                        ui,
                        "Минимальное время показа",
                        &mut config.dialogue.min_visible_ms,
                        0..=10_000,
                        " мс",
                    );
                });
                theme::help_text(ui, "В ручном режиме минимальное время не применяется.");
                changed
            });
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(ui, "Сброс", None);
            ui.horizontal_wrapped(|ui| {
                for (label, group) in [
                    ("Положение", OverlayGroup::Position),
                    ("Текст", OverlayGroup::Text),
                    ("Панель", OverlayGroup::Panel),
                    ("История", OverlayGroup::History),
                    ("Ожидание", OverlayGroup::Pending),
                ] {
                    if ui.button(label).clicked() {
                        self.draft
                            .edit(|config| presets::reset_group(config, group));
                    }
                }
                if ui.button("Поведение").clicked() {
                    self.draft.edit(presets::reset_behavior);
                }
            });
            ui.add_space(6.0);
            if ui.button("Сбросить весь оверлей").clicked() {
                self.draft.edit(presets::reset_overlay_section);
            }
        });
    }

    fn font_family_picker(&mut self, ui: &mut egui::Ui) {
        let installed = self.font_families;
        let mut selected = self.draft.config().overlay.style.font_family.clone();
        let mut filter = std::mem::take(&mut self.font_filter);
        let mut changed = false;

        ui.horizontal(|ui| {
            ui.label(RichText::new("Шрифт").color(theme::MUTED));
            egui::ComboBox::from_id_salt("overlay_font_family")
                .selected_text(selected.as_deref().unwrap_or("Системный"))
                .width(260.0)
                .height(320.0)
                .show_ui(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut filter)
                            .hint_text("Поиск шрифта")
                            .desired_width(240.0),
                    );
                    ui.add_space(4.0);
                    if let Some(saved) = selected.as_deref()
                        && !installed.iter().any(|name| name == saved)
                    {
                        ui.label(
                            RichText::new(format!("{saved} (не установлен)")).color(theme::WARNING),
                        );
                        ui.separator();
                    }
                    if ui
                        .selectable_label(selected.is_none(), "Системный")
                        .clicked()
                    {
                        selected = None;
                        changed = true;
                    }
                    for name in filtered_font_families(installed, &filter) {
                        if ui
                            .selectable_label(selected.as_deref() == Some(name.as_str()), name)
                            .clicked()
                        {
                            selected = Some(name.clone());
                            changed = true;
                        }
                    }
                });
        });

        self.font_filter = filter;
        if changed {
            self.draft
                .edit(|config| config.overlay.style.font_family = selected.clone());
        }
        if let Some(saved) = self.draft.config().overlay.style.font_family.as_deref()
            && !installed.iter().any(|name| name == saved)
        {
            theme::help_text(
                ui,
                &format!(
                    "Шрифт «{saved}» не установлен; используется системный fallback. \
                     Выберите установленный шрифт или «Системный»."
                ),
            );
        }
    }

    fn preview_output(&self) -> OutputInfo {
        let selected = self.draft.config().capture.output.as_deref();
        self.outputs
            .iter()
            .find(|output| Some(output.name()) == selected)
            .or_else(|| self.outputs.first())
            .cloned()
            .unwrap_or_else(|| {
                OutputInfo::new("preview", 1920, 1080, 1.0).expect("valid preview output")
            })
    }
}

fn color_edit(ui: &mut egui::Ui, label: &str, color: &mut Rgba) -> bool {
    let mut value = Color32::from_rgba_unmultiplied(color.0[0], color.0[1], color.0[2], color.0[3]);
    let changed = ui
        .horizontal(|ui| {
            ui.label(RichText::new(label).color(theme::MUTED));
            ui.color_edit_button_srgba(&mut value).changed()
        })
        .inner;
    if changed {
        *color = Rgba([value.r(), value.g(), value.b(), value.a()]);
    }
    changed
}

fn background_edit(ui: &mut egui::Ui, background: &mut Rgba) -> bool {
    let mut changed = false;
    let mut rgb = [background.0[0], background.0[1], background.0[2]];
    ui.horizontal(|ui| {
        ui.label(RichText::new("Фон").color(theme::MUTED));
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            background.0[0] = rgb[0];
            background.0[1] = rgb[1];
            background.0[2] = rgb[2];
            changed = true;
        }
    });
    let mut opacity = alpha_to_percent(background.0[3]);
    if theme::slider_row(ui, "Непрозрачность фона", &mut opacity, 0.0..=100.0, " %")
    {
        background.0[3] = percent_to_alpha(opacity);
        changed = true;
    }
    changed
}

pub(crate) fn alpha_to_percent(alpha: u8) -> f32 {
    f32::from(alpha) / 255.0 * 100.0
}

pub(crate) fn percent_to_alpha(percent: f32) -> u8 {
    (percent.clamp(0.0, 100.0) / 100.0 * 255.0).round() as u8
}

pub(crate) fn min_visible_enabled(mode: AdvanceMode) -> bool {
    mode == AdvanceMode::Auto
}

fn placement_label(placement: OverlayPlacement) -> &'static str {
    match placement {
        OverlayPlacement::Below => "Снизу",
        OverlayPlacement::Above => "Сверху",
        OverlayPlacement::Overlay => "Поверх субтитров",
        OverlayPlacement::Manual => "Вручную",
    }
}

fn describe_position(position: OverlayPosition) -> String {
    let mut text = placement_label(position.placement).to_owned();
    if position.placement.is_adjacent() {
        text.push_str(&format!(", отступ {} px", position.gap_px));
    }
    if let Some(manual) = position.manual {
        if position.placement == OverlayPlacement::Manual {
            text.push_str(&format!(" (X {}, Y {})", manual.x, manual.y));
        } else {
            text.push_str(&format!("; ручные: X {}, Y {}", manual.x, manual.y));
        }
    }
    text
}

pub(crate) fn position_source_label(
    profile_name: &str,
    profile: Option<OverlayPosition>,
    global: OverlayPosition,
) -> String {
    match profile {
        Some(position) => format!("Профиль «{profile_name}»: {}", describe_position(position)),
        None => format!("Глобальные настройки: {}", describe_position(global)),
    }
}

pub(crate) fn use_wide_layout(content_width: f32) -> bool {
    content_width >= 820.0
}

pub(crate) fn filtered_font_families<'a>(families: &'a [String], query: &str) -> Vec<&'a String> {
    let query = query.trim().to_lowercase();
    families
        .iter()
        .filter(|name| query.is_empty() || name.to_lowercase().contains(&query))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlay_uses_one_column_at_narrow_content_widths() {
        assert!(!use_wide_layout(536.0));
        assert!(use_wide_layout(820.0));
        assert!(use_wide_layout(900.0));
    }

    #[test]
    fn history_controls_have_user_facing_labels() {
        assert_eq!(HISTORY_SLOTS_LABEL, "Предыдущих реплик");
        assert_eq!(HISTORY_LINES_LABEL, "Строк в реплике");
    }

    #[test]
    fn font_family_filter_is_case_insensitive_and_trimmed() {
        let families = vec![
            "Noto Sans".to_owned(),
            "DejaVu Sans".to_owned(),
            "Adwaita Mono".to_owned(),
        ];
        assert_eq!(
            filtered_font_families(&families, "  sans "),
            vec![&families[0], &families[1]]
        );
        assert_eq!(filtered_font_families(&families, "").len(), 3);
        assert!(filtered_font_families(&families, "missing").is_empty());
    }

    #[test]
    fn opacity_percentages_round_trip() {
        assert_eq!(percent_to_alpha(alpha_to_percent(0)), 0);
        assert_eq!(percent_to_alpha(alpha_to_percent(176)), 176);
        assert_eq!(percent_to_alpha(alpha_to_percent(255)), 255);
        assert_eq!(percent_to_alpha(-10.0), 0);
        assert_eq!(percent_to_alpha(120.0), 255);
    }

    #[test]
    fn manual_advance_mode_disables_minimum_visible_time() {
        assert!(min_visible_enabled(AdvanceMode::Auto));
        assert!(!min_visible_enabled(AdvanceMode::Manual));
    }

    #[test]
    fn position_source_labels_a_profile_override() {
        let profile = overglot_core::OverlayPosition {
            placement: OverlayPlacement::Manual,
            gap_px: 24,
            manual: Some(overglot_core::ManualPosition { x: 320, y: 640 }),
        };
        let label = position_source_label(
            "Default",
            Some(profile),
            overglot_core::OverlayPosition::default(),
        );

        assert!(label.contains("Профиль «Default»"), "{label}");
        assert!(label.contains("Вручную"), "{label}");
        assert!(label.contains("X 320"), "{label}");
        assert!(label.contains("Y 640"), "{label}");
    }

    #[test]
    fn position_source_labels_global_defaults() {
        let global = overglot_core::OverlayPosition {
            placement: OverlayPlacement::Above,
            gap_px: 40,
            manual: None,
        };
        let label = position_source_label("Default", None, global);

        assert!(label.contains("Глобальные настройки"), "{label}");
        assert!(label.contains("Сверху"), "{label}");
        assert!(label.contains("40"), "{label}");
    }
}
