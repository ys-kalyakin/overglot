//! Overlay page composition.

use eframe::egui::{self, Align, Color32, Layout, RichText, ScrollArea, Vec2};
use overglot_core::{
    AdvanceMode, InPlaceGrouping, OutputInfo, OverlayMode, OverlayPlacement, OverlayPosition,
    PlaceholderMode, Rgba, TextAlign, TextRevealMode,
};
use overglot_i18n::{Key, Language};

use super::presets::{self, OverlayGroup, OverlayPreset};
use super::{SettingsApp, theme};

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
        let in_place = self.draft.config().overlay.mode == OverlayMode::InPlace;
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                theme::section_title(
                    ui,
                    Key::OverlayPreviewTitle.text(self.language),
                    Some(Key::OverlayPreviewHelp.text(self.language)),
                );
                if !in_place {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .checkbox(
                                &mut show_pending,
                                Key::OverlayPreviewPending.text(self.language),
                            )
                            .changed()
                        {
                            self.preview.state_mut().show_pending = show_pending;
                        }
                        if ui
                            .checkbox(
                                &mut show_history,
                                Key::OverlayPreviewHistory.text(self.language),
                            )
                            .changed()
                        {
                            self.preview.state_mut().show_history = show_history;
                        }
                    });
                }
            });
            ui.add_space(8.0);
            let style = self.draft.config().overlay.style.clone();
            let position = self.draft.config().overlay.position;
            let output = self.preview_output();
            if in_place {
                self.preview
                    .show_in_place_canvas(ui, &style, &output, self.language);
            } else {
                self.preview
                    .show_canvas(ui, &style, &position, &output, self.language);
            }
            if let Some(caption) = self.preview.caption() {
                theme::help_text(ui, caption);
            }
            if let Some(error) = self.preview.last_error() {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            theme::help_text(ui, Key::OverlayPreviewNoPermission.text(self.language));
        });
    }

    fn overlay_inspector(&mut self, ui: &mut egui::Ui) {
        theme::section_label(ui, Key::OverlayGroupLayout.text(self.language));
        self.overlay_mode_card(ui);
        if !panel_controls_visible(self.draft.config().overlay.mode) {
            ui.add_space(12.0);
            theme::section_label(ui, Key::OverlayGroupText.text(self.language));
            self.overlay_text_card(ui);
            ui.add_space(12.0);
            theme::section_label(ui, Key::OverlayGroupBehavior.text(self.language));
            self.in_place_min_visible_card(ui);
            ui.add_space(12.0);
            self.in_place_previous_card(ui);
            ui.add_space(12.0);
            self.in_place_grouping_card(ui);
            ui.add_space(12.0);
            theme::help_text(ui, Key::OverlayModePanelOnly.text(self.language));
            return;
        }
        let current = presets::current(&self.draft.config().overlay.style);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayPresetsTitle.text(self.language),
                Some(Key::OverlayPresetsHelp.text(self.language)),
            );
            let width = ui.available_width();
            let gap = 8.0;
            let tile_width = ((width - gap * 3.0) / 4.0).max(86.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for preset in OverlayPreset::ALL {
                    let selected = current == Some(preset);
                    let preview = preset.style();
                    let [r, g, b, _] = preview.background.0;
                    let background = Color32::from_rgb(r, g, b);
                    let foreground = Color32::from_rgb(
                        preview.text_color.0[0],
                        preview.text_color.0[1],
                        preview.text_color.0[2],
                    );
                    if theme::preset_tile(
                        ui,
                        tile_width,
                        preset.label(self.language),
                        selected,
                        background,
                        foreground,
                    )
                    .clicked()
                    {
                        self.draft
                            .edit(|config| preset.apply(&mut config.overlay.style));
                    }
                }
            });
            if current.is_none() {
                ui.add_space(4.0);
                theme::status_chip(ui, Key::OverlayCustom.text(self.language), theme::WARNING);
            }
        });

        self.inline_error(ui, "overlay.style");
        self.inline_error(ui, "overlay.position");
        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayPositionTitle.text(self.language),
                Some(Key::OverlayPositionHelp.text(self.language)),
            );
            let profile_name = self.controller.active_profile_name().to_owned();
            let profile_position = self.controller.active_profile_overlay_position();
            let global_position = self.controller.global_overlay_position();
            theme::help_text(
                ui,
                &position_source_label(
                    self.language,
                    &profile_name,
                    profile_position,
                    global_position,
                ),
            );
            let current = self.draft.config().overlay.position;
            let has_manual = current.manual.is_some();
            let mut placement = current.placement;
            if theme::segmented(
                ui,
                &mut placement,
                &[
                    (
                        OverlayPlacement::Below,
                        Key::PlacementBelow.text(self.language),
                    ),
                    (
                        OverlayPlacement::Above,
                        Key::PlacementAbove.text(self.language),
                    ),
                    (
                        OverlayPlacement::Overlay,
                        Key::PlacementOverlayFull.text(self.language),
                    ),
                    (
                        OverlayPlacement::Manual,
                        Key::PlacementManual.text(self.language),
                    ),
                ],
            ) {
                if placement == OverlayPlacement::Manual && !has_manual {
                    self.positioner_message =
                        Some(Key::OverlayPreviewPlaceFirst.text(self.language).to_owned());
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
                        Key::OverlayGap.text(self.language),
                        &mut config.overlay.position.gap_px,
                        0..=200,
                        Key::UnitPx.text(self.language),
                    );
                });
                changed
            });
            if position.placement == OverlayPlacement::Manual {
                if let Some(manual) = position.manual {
                    theme::help_text(
                        ui,
                        &Key::OverlayManualCoords.format(
                            self.language,
                            &[("x", &manual.x.to_string()), ("y", &manual.y.to_string())],
                        ),
                    );
                }
            } else if position.placement == OverlayPlacement::Overlay {
                theme::help_text(ui, Key::OverlayOverlayHelp.text(self.language));
            }
            if profile_position.is_some() {
                if ui
                    .button(Key::OverlayUseGlobal.text(self.language))
                    .clicked()
                {
                    match self.controller.clear_overlay_position_override() {
                        Ok(()) => {
                            let merged = self.controller.config().overlay.position;
                            self.draft.apply_saved_position(merged);
                            self.positioner_message =
                                Some(Key::OverlayGlobalApplied.text(self.language).to_owned());
                            self.status =
                                Some(Key::OverlayProfileReset.text(self.language).to_owned());
                            let _ = self.send(super::UiCommand::SettingsChanged);
                        }
                        Err(error) => {
                            self.positioner_message = Some(
                                Key::OverlayResetFailed
                                    .format(self.language, &[("error", &error.to_string())]),
                            );
                        }
                    }
                }
                theme::help_text(ui, Key::OverlayResetHelp.text(self.language));
            }
            if ui
                .button(Key::OverlayPlaceOnScreen.text(self.language))
                .clicked()
            {
                self.begin_position_selection();
            }
            if let Some(message) = &self.positioner_message {
                theme::help_text(ui, message);
            }
            theme::help_text(ui, Key::OverlayDragHelp.text(self.language));
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(ui, Key::OverlayPanelTitle.text(self.language), None);
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                changed |= theme::slider_row(
                    ui,
                    Key::OverlayPanelWidth.text(self.language),
                    &mut config.overlay.style.max_width_px,
                    100..=2000,
                    Key::UnitPx.text(self.language),
                );
                changed |= theme::slider_row(
                    ui,
                    Key::OverlayPanelPadding.text(self.language),
                    &mut config.overlay.style.padding,
                    0.0..=64.0,
                    Key::UnitPx.text(self.language),
                );
                changed |= theme::slider_row(
                    ui,
                    Key::OverlayPanelCorners.text(self.language),
                    &mut config.overlay.style.corner_radius,
                    0.0..=64.0,
                    Key::UnitPx.text(self.language),
                );
                changed
            });
        });

        ui.add_space(12.0);
        theme::section_label(ui, Key::OverlayGroupText.text(self.language));
        self.overlay_text_card(ui);

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayHistoryTitle.text(self.language),
                Some(Key::OverlayHistoryHelp.text(self.language)),
            );
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                ui.label(
                    RichText::new(Key::OverlayHistorySlots.text(self.language)).color(theme::MUTED),
                );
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
                ui.label(
                    RichText::new(Key::OverlayHistoryLines.text(self.language)).color(theme::MUTED),
                );
                let mut lines = config.overlay.style.slot_lines;
                if theme::segmented(ui, &mut lines, &[(1, "1"), (2, "2"), (3, "3"), (4, "4")]) {
                    config.overlay.style.slot_lines = lines;
                    changed = true;
                }
                let mut percent = (config.overlay.style.previous_alpha * 100.0).round();
                if theme::slider_row(
                    ui,
                    Key::OverlayHistoryOpacity.text(self.language),
                    &mut percent,
                    0.0..=100.0,
                    Key::UnitPercent.text(self.language),
                ) {
                    config.overlay.style.previous_alpha = (percent / 100.0).clamp(0.0, 1.0);
                    changed = true;
                }
                theme::help_text(ui, Key::OverlayHistoryExplanation.text(self.language));
                changed
            });
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayPendingTitle.text(self.language),
                Some(Key::OverlayPendingHelp.text(self.language)),
            );
            self.draft.edit_if_changed(|config| {
                let mut placeholder = config.overlay.style.placeholder;
                if theme::segmented(
                    ui,
                    &mut placeholder,
                    &[
                        (
                            PlaceholderMode::Source,
                            Key::PendingSource.text(self.language),
                        ),
                        (PlaceholderMode::Dots, Key::PendingDots.text(self.language)),
                        (PlaceholderMode::None, Key::PendingNone.text(self.language)),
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
        theme::section_label(ui, Key::OverlayGroupBehavior.text(self.language));
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayBehaviorTitle.text(self.language),
                Some(Key::OverlayBehaviorHelp.text(self.language)),
            );
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                let mut mode = config.dialogue.advance_mode;
                if theme::segmented(
                    ui,
                    &mut mode,
                    &[
                        (AdvanceMode::Auto, Key::AdvanceAuto.text(self.language)),
                        (AdvanceMode::Manual, Key::AdvanceManual.text(self.language)),
                    ],
                ) {
                    config.dialogue.advance_mode = mode;
                    changed = true;
                }
                theme::help_text(ui, Key::OverlayAdvanceHelp.text(self.language));

                ui.add_space(8.0);
                ui.label(RichText::new(Key::OverlayReveal.text(self.language)).color(theme::MUTED));
                let mut reveal = config.dialogue.text_reveal;
                if theme::segmented(
                    ui,
                    &mut reveal,
                    &[
                        (
                            TextRevealMode::Instant,
                            Key::RevealInstant.text(self.language),
                        ),
                        (
                            TextRevealMode::Typewriter,
                            Key::RevealTypewriter.text(self.language),
                        ),
                    ],
                ) {
                    config.dialogue.text_reveal = reveal;
                    changed = true;
                }
                theme::help_text(ui, Key::OverlayRevealHelp.text(self.language));

                let auto = min_visible_enabled(config.dialogue.advance_mode);
                ui.add_enabled_ui(auto, |ui| {
                    changed |= theme::slider_row(
                        ui,
                        Key::OverlayMinVisible.text(self.language),
                        &mut config.dialogue.min_visible_ms,
                        0..=10_000,
                        Key::UnitMs.text(self.language),
                    );
                });
                theme::help_text(ui, Key::OverlayMinVisibleHelp.text(self.language));
                changed
            });
        });

        ui.add_space(12.0);
        theme::section_label(ui, Key::OverlayGroupReset.text(self.language));
        theme::card(ui, |ui| {
            theme::section_title(ui, Key::OverlayResetTitle.text(self.language), None);
            ui.horizontal_wrapped(|ui| {
                for (label, group) in [
                    (
                        Key::OverlayPositionTitle.text(self.language),
                        OverlayGroup::Position,
                    ),
                    (
                        Key::OverlayResetText.text(self.language),
                        OverlayGroup::Text,
                    ),
                    (
                        Key::OverlayResetPanel.text(self.language),
                        OverlayGroup::Panel,
                    ),
                    (
                        Key::OverlayResetHistory.text(self.language),
                        OverlayGroup::History,
                    ),
                    (
                        Key::OverlayResetPending.text(self.language),
                        OverlayGroup::Pending,
                    ),
                ] {
                    if ui.button(label).clicked() {
                        self.draft
                            .edit(|config| presets::reset_group(config, group));
                    }
                }
                if ui
                    .button(Key::OverlayResetBehavior.text(self.language))
                    .clicked()
                {
                    self.draft.edit(presets::reset_behavior);
                }
            });
            ui.add_space(6.0);
            if ui
                .button(Key::OverlayResetAll.text(self.language))
                .clicked()
            {
                self.draft.edit(presets::reset_overlay_section);
            }
        });
    }

    fn in_place_min_visible_card(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayBehaviorTitle.text(self.language),
                Some(Key::OverlayInPlaceMinVisibleHelp.text(self.language)),
            );
            self.draft.edit_if_changed(|config| {
                theme::slider_row(
                    ui,
                    Key::OverlayMinVisible.text(self.language),
                    &mut config.dialogue.min_visible_ms,
                    0..=10_000,
                    Key::UnitMs.text(self.language),
                )
            });
        });
    }

    fn in_place_previous_card(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayInPlacePreviousTitle.text(self.language),
                Some(Key::OverlayInPlacePreviousHelp.text(self.language)),
            );
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                let mut percent = (config.overlay.style.previous_alpha * 100.0).round();
                changed |= theme::slider_row(
                    ui,
                    Key::OverlayInPlacePreviousOpacity.text(self.language),
                    &mut percent,
                    0.0..=100.0,
                    Key::UnitPercent.text(self.language),
                );
                if changed {
                    config.overlay.style.previous_alpha = (percent / 100.0).clamp(0.0, 1.0);
                }
                changed |= theme::slider_row(
                    ui,
                    Key::OverlayInPlacePreviousDuration.text(self.language),
                    &mut config.pipeline.linger_ms,
                    0..=60_000,
                    Key::UnitMs.text(self.language),
                );
                changed
            });
        });
    }

    fn in_place_grouping_card(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayInPlaceGroupingTitle.text(self.language),
                Some(Key::OverlayInPlaceGroupingHelp.text(self.language)),
            );
            let mut grouping = self.draft.config().overlay.in_place_grouping;
            if theme::segmented(
                ui,
                &mut grouping,
                &[
                    (
                        InPlaceGrouping::Nearby,
                        Key::OverlayInPlaceGroupingNearby.text(self.language),
                    ),
                    (
                        InPlaceGrouping::Background,
                        Key::OverlayInPlaceGroupingBackground.text(self.language),
                    ),
                ],
            ) {
                self.draft
                    .edit(|config| config.overlay.in_place_grouping = grouping);
            }
        });
    }

    fn overlay_mode_card(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OverlayModeTitle.text(self.language),
                Some(Key::OverlayModeHelp.text(self.language)),
            );
            let mut mode = self.draft.config().overlay.mode;
            if theme::segmented(
                ui,
                &mut mode,
                &[
                    (
                        OverlayMode::Panel,
                        Key::OverlayModePanel.text(self.language),
                    ),
                    (
                        OverlayMode::InPlace,
                        Key::OverlayModeInPlace.text(self.language),
                    ),
                ],
            ) {
                self.draft.edit(|config| config.overlay.mode = mode);
            }
            if mode == OverlayMode::InPlace {
                theme::help_text(ui, Key::OverlayModeInPlaceHelp.text(self.language));
            }
        });
    }

    fn overlay_text_card(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, |ui| {
            theme::section_title(ui, Key::OverlayTextTitle.text(self.language), None);
            self.font_family_picker(ui);
            ui.add_space(4.0);
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                ui.label(
                    RichText::new(Key::OverlayTextAlign.text(self.language)).color(theme::MUTED),
                );
                changed |= theme::segmented(
                    ui,
                    &mut config.overlay.style.text_align,
                    &text_align_options(self.language),
                );
                ui.add_space(4.0);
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
                    Key::OverlayTextSize.text(self.language),
                    &mut config.overlay.style.font_size,
                    6.0..=72.0,
                    Key::UnitPx.text(self.language),
                );
                changed |= color_edit(
                    ui,
                    Key::OverlayTextColor.text(self.language),
                    &mut config.overlay.style.text_color,
                );
                changed |= background_edit(ui, &mut config.overlay.style.background, self.language);
                changed
            });
        });
    }

    fn font_family_picker(&mut self, ui: &mut egui::Ui) {
        let installed = self.font_families;
        let mut selected = self.draft.config().overlay.style.font_family.clone();
        let mut filter = std::mem::take(&mut self.font_filter);
        let mut changed = false;

        ui.horizontal(|ui| {
            ui.label(RichText::new(Key::OverlayFont.text(self.language)).color(theme::MUTED));
            egui::ComboBox::from_id_salt("overlay_font_family")
                .selected_text(
                    selected
                        .as_deref()
                        .unwrap_or(Key::OverlaySystemFont.text(self.language)),
                )
                .width(260.0)
                .height(320.0)
                .show_ui(ui, |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut filter)
                            .hint_text(Key::OverlayFontSearch.text(self.language))
                            .desired_width(240.0),
                    );
                    ui.add_space(4.0);
                    if let Some(saved) = selected.as_deref()
                        && !installed.iter().any(|name| name == saved)
                    {
                        ui.label(
                            RichText::new(
                                Key::OverlayFontNotInstalled
                                    .format(self.language, &[("font", saved)]),
                            )
                            .color(theme::WARNING),
                        );
                        ui.separator();
                    }
                    if ui
                        .selectable_label(
                            selected.is_none(),
                            Key::OverlaySystemFont.text(self.language),
                        )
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
                &Key::OverlayFontFallback.format(self.language, &[("font", saved)]),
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

fn background_edit(ui: &mut egui::Ui, background: &mut Rgba, language: Language) -> bool {
    let mut changed = false;
    let mut rgb = [background.0[0], background.0[1], background.0[2]];
    ui.horizontal(|ui| {
        ui.label(RichText::new(Key::OverlayBackground.text(language)).color(theme::MUTED));
        if ui.color_edit_button_srgb(&mut rgb).changed() {
            background.0[0] = rgb[0];
            background.0[1] = rgb[1];
            background.0[2] = rgb[2];
            changed = true;
        }
    });
    let mut opacity = alpha_to_percent(background.0[3]).round();
    if theme::slider_row(
        ui,
        Key::OverlayBackgroundOpacity.text(language),
        &mut opacity,
        0.0..=100.0,
        Key::UnitPercent.text(language),
    ) {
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

fn placement_label(placement: OverlayPlacement, language: Language) -> &'static str {
    match placement {
        OverlayPlacement::Below => Key::PlacementBelow.text(language),
        OverlayPlacement::Above => Key::PlacementAbove.text(language),
        OverlayPlacement::Overlay => Key::PlacementOverlayFull.text(language),
        OverlayPlacement::Manual => Key::PlacementManual.text(language),
    }
}

fn describe_position(position: OverlayPosition, language: Language) -> String {
    let mut text = placement_label(position.placement, language).to_owned();
    if position.placement.is_adjacent() {
        text.push_str(
            &Key::PositionGapSuffix.format(language, &[("gap", &position.gap_px.to_string())]),
        );
    }
    if let Some(manual) = position.manual {
        let values = [("x", manual.x.to_string()), ("y", manual.y.to_string())];
        let values = [("x", values[0].1.as_str()), ("y", values[1].1.as_str())];
        if position.placement == OverlayPlacement::Manual {
            text.push_str(&Key::PositionManualSuffix.format(language, &values));
        } else {
            text.push_str(&Key::PositionManualExtra.format(language, &values));
        }
    }
    text
}

pub(crate) fn position_source_label(
    language: Language,
    profile_name: &str,
    profile: Option<OverlayPosition>,
    global: OverlayPosition,
) -> String {
    match profile {
        Some(position) => Key::PositionProfileSource.format(
            language,
            &[
                ("profile", profile_name),
                ("position", &describe_position(position, language)),
            ],
        ),
        None => Key::PositionGlobalSource.format(
            language,
            &[("position", &describe_position(global, language))],
        ),
    }
}

fn text_align_options(language: Language) -> [(TextAlign, &'static str); 3] {
    [
        (TextAlign::Left, Key::OverlayTextAlignLeft.text(language)),
        (
            TextAlign::Center,
            Key::OverlayTextAlignCenter.text(language),
        ),
        (TextAlign::Right, Key::OverlayTextAlignRight.text(language)),
    ]
}

pub(crate) fn panel_controls_visible(mode: OverlayMode) -> bool {
    mode == OverlayMode::Panel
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
    fn panel_only_controls_are_hidden_in_place() {
        assert!(panel_controls_visible(OverlayMode::Panel));
        assert!(!panel_controls_visible(OverlayMode::InPlace));
    }

    #[test]
    fn display_mode_has_user_facing_labels() {
        use overglot_core::OverlayMode;

        assert!(OverlayMode::Panel.as_str() == "panel");
        assert!(OverlayMode::InPlace.as_str() == "in_place");
        assert_eq!(
            Key::OverlayModeInPlace.text(Language::Russian),
            "Поверх текста"
        );
        assert_eq!(Key::OverlayModePanel.text(Language::English), "Panel");
        assert_eq!(
            Key::OverlayModePanelOnly.text(Language::Russian),
            "Эти настройки относятся только к режиму панели."
        );
    }

    #[test]
    fn text_alignment_control_offers_all_values_and_updates_the_draft() {
        let options = text_align_options(Language::English);
        assert_eq!(
            options.map(|(align, _)| align),
            [TextAlign::Left, TextAlign::Center, TextAlign::Right]
        );
        let mut draft =
            overglot_settings::SettingsDraft::new(&overglot_settings::Config::default());
        draft.edit(|config| config.overlay.style.text_align = TextAlign::Right);
        for (align, _) in options {
            assert!(draft.edit_if_changed(|config| {
                let changed = config.overlay.style.text_align != align;
                config.overlay.style.text_align = align;
                changed
            }));
            assert_eq!(draft.config().overlay.style.text_align, align);
        }
    }

    #[test]
    fn history_controls_have_user_facing_labels() {
        assert_eq!(
            Key::OverlayHistorySlots.text(Language::Russian),
            "Предыдущих реплик"
        );
        assert_eq!(
            Key::OverlayHistoryLines.text(Language::Russian),
            "Строк в реплике"
        );
        assert_eq!(
            Key::OverlayHistorySlots.text(Language::English),
            "Previous lines"
        );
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
            Language::Russian,
            "Default",
            Some(profile),
            overglot_core::OverlayPosition::default(),
        );

        assert!(label.contains("Профиль «Default»"), "{label}");
        assert!(label.contains("Вручную"), "{label}");
        assert!(label.contains("X 320"), "{label}");
        assert!(label.contains("Y 640"), "{label}");

        let english = position_source_label(
            Language::English,
            "Default",
            Some(profile),
            overglot_core::OverlayPosition::default(),
        );
        assert!(english.contains("Profile “Default”"), "{english}");
        assert!(english.contains("Manual"), "{english}");
    }

    #[test]
    fn position_source_labels_global_defaults() {
        let global = overglot_core::OverlayPosition {
            placement: OverlayPlacement::Above,
            gap_px: 40,
            manual: None,
        };
        let label = position_source_label(Language::Russian, "Default", None, global);

        assert!(label.contains("Глобальные настройки"), "{label}");
        assert!(label.contains("Сверху"), "{label}");
        assert!(label.contains("40"), "{label}");

        let english = position_source_label(Language::English, "Default", None, global);
        assert!(english.contains("Global settings"), "{english}");
        assert!(english.contains("Above"), "{english}");
    }
}
