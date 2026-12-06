//! Overview, Translation, Capture, Advanced, and Setup pages.

use std::sync::atomic::Ordering;

use eframe::egui::{
    self, Align, Align2, Button, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense,
    Stroke, TextEdit, Vec2,
};
use overglot_core::{
    EngineKind, SourceLanguage, TextRevealMode, TranslationStyle, environment_key,
};
use overglot_i18n::{Key, Language, UiLanguage};
use overglot_settings::{
    CaptureBackendKind, CredentialSource, DEFAULT_PROFILE_SLUG, OcrEngineKind, OverlayBackendKind,
    ProviderPreset, SettingsDraft, SetupItem, mask_secret, resolve_credential,
    resolve_gigachat_credential,
};

use super::{
    SettingsApp, SettingsPage, UiCommand, filter_patterns_text, interface_language_label,
    parse_filter_patterns, select_interface_language, theme,
};
use crate::{
    bergamot_ui::{EngineUiState, plan_rows},
    models::ModelUiState,
    tray::TrayStatus,
};

const TARGET_LANGUAGES: &[&str] = &["ru", "en", "ja", "de", "fr", "es", "zh", "ko", "uk"];

fn target_language_label(code: &str, language: Language) -> Option<&'static str> {
    match code {
        "ru" => Some(Key::TargetLanguageRu.text(language)),
        "en" => Some(Key::TargetLanguageEn.text(language)),
        "ja" => Some(Key::TargetLanguageJa.text(language)),
        "de" => Some(Key::TargetLanguageDe.text(language)),
        "fr" => Some(Key::TargetLanguageFr.text(language)),
        "es" => Some(Key::TargetLanguageEs.text(language)),
        "zh" => Some(Key::TargetLanguageZh.text(language)),
        "ko" => Some(Key::TargetLanguageKo.text(language)),
        "uk" => Some(Key::TargetLanguageUk.text(language)),
        _ => None,
    }
}

fn target_language_selected_text(code: &str, custom: bool, language: Language) -> String {
    match (target_language_label(code, language), custom) {
        (Some(label), false) => format!("{label} ({code})"),
        _ if code.trim().is_empty() => Key::TargetLanguageCustom.text(language).to_owned(),
        _ => code.to_owned(),
    }
}

impl SettingsApp {
    pub(super) fn overview_page(&mut self, ui: &mut egui::Ui) {
        let facts = self.setup_facts();
        let remaining = facts.remaining();
        let total = SetupItem::ALL.len();
        let done = total - remaining.len();
        let paused = self.paused.load(Ordering::SeqCst);
        let (headline, detail, color) =
            super::runtime_headline(self.language, paused, &self.runtime_status_text());
        let config = self.draft.config().clone();
        let source = config.general.source_language.as_str().to_uppercase();
        let target = config.general.target_language.to_uppercase();
        let pair = format!("{source} / {target}");
        let models = if matches!(self.model.state(), ModelUiState::Ready) {
            Key::SetupReady.text(self.language).to_owned()
        } else {
            self.model.state().label(self.language)
        };

        let mut pause_clicked = false;
        let mut resume_clicked = false;
        let mut reconnect = false;
        let mut select_region = false;
        let mut open_setup = false;

        theme::card(ui, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        theme::status_dot(ui, color);
                        ui.label(
                            RichText::new(&headline)
                                .size(23.0)
                                .strong()
                                .color(theme::TEXT),
                        );
                    });
                    ui.add_space(3.0);
                    ui.add(egui::Label::new(RichText::new(&detail).color(theme::MUTED)).wrap());
                });
            });
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                theme::status_chip(ui, &pair, theme::MUTED);
            });
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if paused {
                    if theme::primary_button(ui, Key::CommonResume.text(self.language)).clicked() {
                        resume_clicked = true;
                    }
                } else if theme::secondary_button(ui, Key::CommonPause.text(self.language))
                    .clicked()
                {
                    pause_clicked = true;
                }
                if theme::secondary_button(ui, Key::OverviewReconnectCapture.text(self.language))
                    .clicked()
                {
                    reconnect = true;
                }
                if theme::secondary_button(ui, Key::CommonSelectRegion.text(self.language))
                    .clicked()
                {
                    select_region = true;
                }
            });
            ui.add_space(12.0);
            ui.separator();
            ui.add_space(8.0);
            if remaining.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    theme::icon_widget(ui, theme::Icon::Check, 16.0, theme::SUCCESS);
                    ui.label(
                        RichText::new(Key::SetupComplete.text(self.language))
                            .strong()
                            .color(theme::SUCCESS),
                    );
                    ui.label(
                        RichText::new(Key::SetupStartsAutomatically.text(self.language))
                            .small()
                            .color(theme::MUTED),
                    );
                });
            } else {
                let done_text = done.to_string();
                let total_text = total.to_string();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(Key::SetupProgress.format(
                            self.language,
                            &[("done", &done_text), ("total", &total_text)],
                        ))
                        .strong()
                        .color(theme::TEXT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::primary_button(ui, Key::SetupContinue.text(self.language))
                            .clicked()
                        {
                            open_setup = true;
                        }
                    });
                });
                theme::progress_line(ui, done as f32 / total as f32, theme::WARNING);
                ui.add_space(2.0);
                let next: Vec<&str> = remaining
                    .iter()
                    .map(|item| setup_label(*item, self.language))
                    .collect();
                theme::help_text(
                    ui,
                    &Key::SetupRemaining.format(self.language, &[("items", &next.join(", "))]),
                );
            }
        });

        if pause_clicked {
            let _ = self.send(UiCommand::Pause);
        }
        if resume_clicked {
            let _ = self.send(UiCommand::Resume);
        }
        if reconnect {
            self.request_capture_with_feedback();
        }
        if select_region {
            self.begin_region_selection();
        }
        if open_setup {
            self.page = SettingsPage::Setup;
            self.status = None;
        }

        ui.add_space(16.0);
        let monitor = config
            .capture
            .output
            .clone()
            .unwrap_or_else(|| Key::OverviewAuto.text(self.language).to_owned());
        let region = format!(
            "{:.0}% × {:.0}% · {:.0}%, {:.0}%",
            config.region.width() * 100.0,
            config.region.height() * 100.0,
            config.region.x() * 100.0,
            config.region.y() * 100.0
        );
        let languages = format!("{source} / {target}");
        let tiles = [
            (
                theme::Icon::Monitor,
                Key::OverviewMonitor.text(self.language),
                monitor.as_str(),
                Key::OverviewMonitorDetail.text(self.language),
                SettingsPage::Capture,
            ),
            (
                theme::Icon::Region,
                Key::OverviewRegion.text(self.language),
                region.as_str(),
                Key::OverviewRegionDetail.text(self.language),
                SettingsPage::Capture,
            ),
            (
                theme::Icon::Translation,
                Key::OverviewLanguages.text(self.language),
                languages.as_str(),
                Key::OverviewLanguagesDetail.text(self.language),
                SettingsPage::Translation,
            ),
            (
                theme::Icon::Cpu,
                Key::OverviewModels.text(self.language),
                models.as_str(),
                Key::OverviewModelsDetail.text(self.language),
                SettingsPage::Capture,
            ),
        ];
        let width = ui.available_width();
        let columns = if width >= 760.0 { 4 } else { 2 };
        let gap = 12.0;
        let tile_width = (width - gap * (columns - 1) as f32) / columns as f32;
        let mut go_to = None;
        for row in tiles.chunks(columns) {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                for (icon, label, value, detail, target_page) in row {
                    ui.allocate_ui_with_layout(
                        Vec2::new(tile_width, 0.0),
                        Layout::top_down(Align::Min),
                        |ui| {
                            ui.set_width(tile_width);
                            if theme::stat_tile(
                                ui,
                                *icon,
                                label,
                                value,
                                detail,
                                Key::OverviewChange.text(self.language),
                            ) {
                                go_to = Some(*target_page);
                            }
                        },
                    );
                }
            });
            ui.add_space(gap);
        }
        if let Some(page) = go_to {
            self.page = page;
            self.status = None;
        }

        ui.add_space(4.0);
        if theme::wide_enough_for_columns(ui.available_width()) {
            ui.columns(2, |columns| {
                self.overview_translation_card(&mut columns[0]);
                self.overview_interface_cards(&mut columns[1]);
            });
        } else {
            self.overview_translation_card(ui);
            ui.add_space(12.0);
            self.overview_interface_cards(ui);
        }
    }

    fn overview_translation_card(&mut self, ui: &mut egui::Ui) {
        let config = self.draft.config().clone();
        let chain = config.translation.engines.clone();
        let primary = chain
            .first()
            .map(|kind| kind.display_name().to_owned())
            .unwrap_or_else(|| Key::CommonNone.text(self.language).to_owned());
        let fallbacks = if chain.len() > 1 {
            chain[1..]
                .iter()
                .map(|kind| kind.display_name())
                .collect::<Vec<_>>()
                .join(", ")
        } else {
            Key::CommonNone.text(self.language).to_owned()
        };
        let style = style_label(config.general.translation_style, self.language);
        let credential = credential_summary(&config, self.language);
        let gigachat_credential = gigachat_credential_summary(&config, self.language);
        let mut open = false;
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(Key::OverviewTranslationTitle.text(self.language))
                        .size(16.0)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::link_button(ui, Key::OverviewManage.text(self.language)).clicked() {
                        open = true;
                    }
                });
            });
            ui.add_space(4.0);
            theme::value_row(ui, Key::OverviewPrimaryEngine.text(self.language), primary);
            theme::value_row(
                ui,
                Key::OverviewFallbackEngines.text(self.language),
                fallbacks,
            );
            theme::value_row(ui, Key::OverviewStyle.text(self.language), style);
            if chain.contains(&EngineKind::OpenAi) {
                theme::value_row(ui, Key::ApiKeyTitle.text(self.language), credential);
            }
            if chain.contains(&EngineKind::GigaChat) {
                theme::value_row(
                    ui,
                    Key::GigaChatAuthKey.text(self.language),
                    gigachat_credential,
                );
            }
        });
        if open {
            self.page = SettingsPage::Translation;
            self.status = None;
        }
    }

    fn overview_interface_cards(&mut self, ui: &mut egui::Ui) {
        let mut selected = self.draft.config().ui.language;
        let mut changed = false;
        theme::card(ui, |ui| {
            theme::section_title(ui, Key::InterfaceLanguage.text(self.language), None);
            egui::ComboBox::from_id_salt("interface_language")
                .selected_text(interface_language_label(self.language, selected))
                .width(200.0)
                .show_ui(ui, |ui| {
                    for option in UiLanguage::ALL {
                        if ui
                            .selectable_value(
                                &mut selected,
                                option,
                                interface_language_label(self.language, option),
                            )
                            .changed()
                        {
                            changed = true;
                        }
                    }
                });
            ui.add_space(4.0);
            theme::help_text(ui, Key::InterfaceLanguageHelp.text(self.language));
            theme::help_text(ui, Key::InterfaceLanguageGlobal.text(self.language));
        });
        if changed {
            select_interface_language(&mut self.draft, &mut self.language, selected);
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(
                Key::AppTitle.text(self.language).to_owned(),
            ));
        }

        ui.add_space(12.0);
        let warnings = self.controller.warnings().to_vec();
        theme::card(ui, |ui| {
            theme::section_title(ui, Key::CommonWarnings.text(self.language), None);
            if warnings.is_empty() {
                ui.horizontal(|ui| {
                    theme::icon_widget(ui, theme::Icon::Check, 15.0, theme::SUCCESS);
                    ui.label(
                        RichText::new(Key::OverviewNoWarnings.text(self.language))
                            .small()
                            .color(theme::SUCCESS),
                    );
                });
            } else {
                for warning in &warnings {
                    ui.horizontal_top(|ui| {
                        theme::icon_widget(ui, theme::Icon::Info, 14.0, theme::WARNING);
                        ui.add(
                            egui::Label::new(RichText::new(warning).small().color(theme::WARNING))
                                .wrap(),
                        );
                    });
                }
            }
        });
    }

    pub(super) fn translation_page(&mut self, ui: &mut egui::Ui) {
        if theme::wide_enough_for_columns(ui.available_width()) {
            ui.columns(2, |columns| {
                self.translation_language_column(&mut columns[0]);
                self.translation_engine_column(&mut columns[1]);
            });
        } else {
            self.translation_language_column(ui);
            ui.add_space(12.0);
            self.translation_engine_column(ui);
        }
    }

    fn translation_language_column(&mut self, ui: &mut egui::Ui) {
        self.translation_languages_card(ui);
        ui.add_space(12.0);
        self.translation_style_card(ui);
        ui.add_space(12.0);
        self.translation_context_card(ui);
    }

    fn translation_engine_column(&mut self, ui: &mut egui::Ui) {
        let chain = self.draft.config().translation.engines.clone();
        if let Some(first) = chain.first()
            && !chain.contains(&self.translation_panel)
        {
            self.translation_panel = *first;
        }
        self.engine_chain_card(ui);
        ui.add_space(12.0);
        match self.translation_panel {
            EngineKind::OpenAi => self.openai_engine_panel(ui),
            EngineKind::GigaChat => self.gigachat_engine_panel(ui),
            EngineKind::Ollama => self.ollama_engine_panel(ui),
            EngineKind::Deepl => self.deepl_engine_panel(ui),
            EngineKind::Google => self.google_engine_panel(ui),
            EngineKind::Bergamot => self.bergamot_engine_panel(ui),
        }
    }

    fn translation_languages_card(&mut self, ui: &mut egui::Ui) {
        let mut source = self.draft.config().general.source_language;
        let mut target = self.draft.config().general.target_language.clone();
        let target_error = if self.draft.last_error_field() == Some("target_language") {
            self.draft.last_error_message()
        } else {
            None
        };
        let mut confirm = false;
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::TranslationLanguagesTitle.text(self.language),
                Some(Key::TranslationLanguagesHelp.text(self.language)),
            );
            ui.label(
                RichText::new(Key::TranslationSourceLabel.text(self.language))
                    .small()
                    .color(theme::MUTED),
            );
            if theme::segmented(
                ui,
                &mut source,
                &[
                    (SourceLanguage::Auto, Key::SourceAuto.text(self.language)),
                    (
                        SourceLanguage::Ja,
                        Key::TargetLanguageJa.text(self.language),
                    ),
                    (
                        SourceLanguage::En,
                        Key::TargetLanguageEn.text(self.language),
                    ),
                ],
            ) {
                self.draft
                    .edit(|config| config.general.source_language = source);
            }
            ui.add_space(10.0);
            ui.label(
                RichText::new(Key::TargetLanguageLabel.text(self.language))
                    .small()
                    .color(theme::MUTED),
            );
            let current_target = target.clone();
            let known_label = target_language_label(&target, self.language);
            let mut target_custom = self.target_language_custom;
            let custom_mode = target_custom || known_label.is_none();
            egui::ComboBox::from_id_salt("target_language")
                .selected_text(target_language_selected_text(
                    &target,
                    custom_mode,
                    self.language,
                ))
                .width(240.0)
                .show_ui(ui, |ui| {
                    for code in TARGET_LANGUAGES {
                        let selected = !custom_mode && target == *code;
                        let label = target_language_label(code, self.language)
                            .expect("common target language");
                        if ui
                            .selectable_label(selected, format!("{label} ({code})"))
                            .clicked()
                        {
                            target = (*code).to_owned();
                            target_custom = false;
                        }
                    }
                    ui.separator();
                    if ui
                        .selectable_label(
                            custom_mode,
                            Key::TargetLanguageCustom.text(self.language),
                        )
                        .clicked()
                    {
                        target_custom = true;
                    }
                });
            if custom_mode {
                ui.add(
                    TextEdit::singleline(&mut target)
                        .desired_width(260.0)
                        .hint_text(Key::TargetLanguageHint.text(self.language)),
                );
            }
            self.target_language_custom = target_custom;
            if target != current_target {
                self.draft.edit(|config| {
                    config.general.target_language = target.trim().to_owned();
                });
            }
            if let Some(error) = &target_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            ui.add_space(10.0);
            ui.horizontal_wrapped(|ui| {
                if theme::secondary_button(ui, Key::TranslationConfirmPair.text(self.language))
                    .clicked()
                {
                    confirm = true;
                }
                if self.draft.config().setup.languages_confirmed {
                    theme::status_chip(
                        ui,
                        Key::TranslationConfirmed.text(self.language),
                        theme::SUCCESS,
                    );
                } else {
                    theme::status_chip(
                        ui,
                        Key::TranslationUnconfirmed.text(self.language),
                        theme::WARNING,
                    );
                }
            });
        });
        if confirm {
            self.confirm_languages();
        }
    }

    fn translation_style_card(&mut self, ui: &mut egui::Ui) {
        let current_style = self.draft.config().general.translation_style;
        let mut style = current_style;
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::TranslationStyleTitle.text(self.language),
                Some(Key::TranslationStyleHelp.text(self.language)),
            );
            ui.label(
                RichText::new(Key::TranslationStyleLabel.text(self.language))
                    .small()
                    .color(theme::MUTED),
            );
            egui::ComboBox::from_id_salt("translation_style")
                .selected_text(style_label(style, self.language))
                .width(280.0)
                .show_ui(ui, |ui| {
                    for option in TranslationStyle::ALL {
                        ui.selectable_value(&mut style, option, style_label(option, self.language));
                    }
                });
            ui.add_space(4.0);
            theme::help_text(ui, style_description(style, self.language));
            theme::help_text(ui, Key::TranslationStyleFooter.text(self.language));
        });
        if style != current_style {
            self.draft
                .edit(|config| config.general.translation_style = style);
        }
    }

    fn translation_context_card(&mut self, ui: &mut egui::Ui) {
        self.draft.edit_if_changed(|config| {
            theme::card(ui, |ui| {
                let mut changed = false;
                theme::section_title(ui, Key::TranslationContextTitle.text(self.language), None);
                changed |= theme::slider_row(
                    ui,
                    Key::TranslationContextLines.text(self.language),
                    &mut config.translation.openai.context_lines,
                    0..=10,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::TranslationMinContextChars.text(self.language),
                    &mut config.translation.openai.min_context_chars,
                    0..=1000,
                    "",
                );
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(8.0);
                theme::section_title(
                    ui,
                    Key::GameInfoTitle.text(self.language),
                    Some(Key::GameInfoHelp.text(self.language)),
                );
                changed |= ui
                    .add(
                        TextEdit::multiline(&mut config.general.game_notes)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text(Key::GameInfoHint.text(self.language)),
                    )
                    .changed();
                theme::help_text(ui, Key::TranslationAdvancedNote.text(self.language));
                changed
            })
        });
    }

    /// The fallback-chain editor: which engines are enabled, their order, and
    /// which is primary. Selecting a row opens that engine's settings below.
    fn engine_chain_card(&mut self, ui: &mut egui::Ui) {
        let chain = self.draft.config().translation.engines.clone();
        let mut enable: Option<EngineKind> = None;
        let mut disable: Option<EngineKind> = None;
        let mut make_primary: Option<EngineKind> = None;
        let mut moves: Vec<(EngineKind, bool)> = Vec::new();
        let mut configure: Option<EngineKind> = None;

        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::EnginesTitle.text(self.language),
                Some(Key::EnginesHelp.text(self.language)),
            );
            if chain.is_empty() {
                theme::help_text(ui, Key::TranslationNoEngines.text(self.language));
            }
            for (index, kind) in chain.iter().enumerate() {
                let selected = self.translation_panel == *kind;
                let row_width = ui.available_width();
                Frame::new()
                    .fill(if selected {
                        theme::ACCENT_SOFT
                    } else {
                        theme::SURFACE_ALT
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if selected {
                            theme::ACCENT.gamma_multiply(0.55)
                        } else {
                            theme::BORDER
                        },
                    ))
                    .corner_radius(CornerRadius::same(9))
                    .inner_margin(Margin::symmetric(12, 9))
                    .show(ui, |ui| {
                        ui.set_min_width((row_width - 24.0).max(0.0));
                        ui.horizontal(|ui| {
                            engine_index_badge(ui, index, selected);
                            ui.add_space(2.0);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                // A row-wide hit area would sit above the move/menu buttons.
                                let name = ui.add(
                                    egui::Label::new(
                                        RichText::new(kind.display_name())
                                            .strong()
                                            .color(theme::TEXT),
                                    )
                                    .sense(Sense::click()),
                                );
                                if name.clicked() {
                                    configure = Some(*kind);
                                }
                                let role = if index == 0 {
                                    Key::EnginePrimary.text(self.language).to_owned()
                                } else {
                                    Key::EngineFallback
                                        .format(self.language, &[("index", &index.to_string())])
                                };
                                ui.label(RichText::new(role).small().color(if index == 0 {
                                    theme::ACCENT
                                } else {
                                    theme::MUTED
                                }));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                ui.menu_button(RichText::new("…").color(theme::MUTED), |ui| {
                                    if ui
                                        .button(Key::EngineConfigure.text(self.language))
                                        .clicked()
                                    {
                                        configure = Some(*kind);
                                        ui.close();
                                    }
                                    if index > 0
                                        && ui
                                            .button(Key::EngineMakePrimary.text(self.language))
                                            .clicked()
                                    {
                                        make_primary = Some(*kind);
                                        ui.close();
                                    }
                                    if chain.len() > 1
                                        && ui
                                            .button(Key::EngineDisable.text(self.language))
                                            .clicked()
                                    {
                                        disable = Some(*kind);
                                        ui.close();
                                    }
                                });
                                if theme::icon_button(
                                    ui,
                                    theme::Icon::Down,
                                    index + 1 < chain.len(),
                                    Key::EngineMoveDownHelp.text(self.language),
                                )
                                .clicked()
                                {
                                    moves.push((*kind, false));
                                }
                                if theme::icon_button(
                                    ui,
                                    theme::Icon::Up,
                                    index > 0,
                                    Key::EngineMoveUpHelp.text(self.language),
                                )
                                .clicked()
                                {
                                    moves.push((*kind, true));
                                }
                            });
                        });
                    });
                ui.add_space(8.0);
            }
            let available: Vec<EngineKind> = EngineKind::ALL
                .into_iter()
                .filter(|kind| !chain.contains(kind))
                .collect();
            if !available.is_empty() {
                ui.add_space(2.0);
                ui.label(
                    RichText::new(Key::TranslationAddEngine.text(self.language))
                        .small()
                        .color(theme::FAINT),
                );
                ui.horizontal_wrapped(|ui| {
                    for kind in available {
                        if theme::secondary_button(ui, format!("+ {}", kind.display_name()))
                            .clicked()
                        {
                            enable = Some(kind);
                        }
                    }
                });
            } else {
                theme::help_text(ui, Key::EngineAllEnabled.text(self.language));
            }
            theme::help_text(ui, Key::TranslationEngineRowHelp.text(self.language));
            theme::help_text(ui, Key::EngineChainHelp.text(self.language));
        });

        let mut chain_changed = false;
        if let Some(kind) = enable {
            let current = self.draft.config().translation.engines.clone();
            let next = overglot_settings::chain_enable(&current, kind);
            self.draft.edit(|config| config.translation.engines = next);
            self.translation_panel = kind;
            self.sync_bergamot_pair();
            chain_changed = true;
        }
        if let Some(kind) = disable {
            let current = self.draft.config().translation.engines.clone();
            let next = overglot_settings::chain_disable(&current, kind);
            self.draft
                .edit(|config| config.translation.engines = next.clone());
            if self.translation_panel == kind
                && let Some(first) = next.first()
            {
                self.translation_panel = *first;
            }
            chain_changed = true;
        }
        if let Some(kind) = make_primary {
            let current = self.draft.config().translation.engines.clone();
            let next = overglot_settings::chain_make_primary(&current, kind);
            self.draft.edit(|config| config.translation.engines = next);
            self.translation_panel = kind;
            chain_changed = true;
        }
        for (kind, up) in moves {
            let current = self.draft.config().translation.engines.clone();
            let next = overglot_settings::chain_move(&current, kind, up);
            self.draft.edit(|config| config.translation.engines = next);
            chain_changed = true;
        }
        if chain_changed && self.draft.save(&mut self.controller) {
            let _ = self.send(super::UiCommand::SettingsChanged);
        }
        if let Some(kind) = configure {
            self.translation_panel = kind;
        }
    }

    fn openai_engine_panel(&mut self, ui: &mut egui::Ui) {
        let provider = self.draft.config().translation.openai.clone();
        let mut base_url = provider.base_url.clone();
        let mut model = provider.model.clone();
        let mut stream = provider.stream;
        let mut api_key_required = provider.api_key_required;
        let mut extra_body = provider.extra_body.clone().unwrap_or_default();
        let base_url_error = if self.draft.last_error_field() == Some("translation.openai.base_url")
        {
            self.draft.last_error_message()
        } else {
            None
        };
        let model_error = if self.draft.last_error_field() == Some("translation.openai.model") {
            self.draft.last_error_message()
        } else {
            None
        };
        let extra_body_error =
            if self.draft.last_error_field() == Some("translation.openai.extra_body") {
                self.draft.last_error_message()
            } else {
                None
            };
        let environment = environment_key();
        let resolved = resolve_credential(self.draft.config().translation.openai.api_key.as_ref());
        let stored = resolved.as_ref().map(|resolved| {
            Key::CredentialStored.format(
                self.language,
                &[
                    ("key", &resolved.masked()),
                    (
                        "source",
                        credential_source_label(resolved.source(), self.language),
                    ),
                ],
            )
        });
        let environment = environment.map(|value| mask_secret(value.trim()).to_owned());
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OpenAIEngineTitle.text(self.language),
                Some(Key::OpenAIEngineHelp.text(self.language)),
            );
            ui.horizontal_wrapped(|ui| {
                if theme::secondary_button(ui, "DeepSeek").clicked() {
                    self.draft.edit(|config| {
                        let provider = &mut config.translation.openai;
                        provider.preset = ProviderPreset::DeepSeek;
                        provider.base_url = "https://api.deepseek.com".into();
                        provider.model = "deepseek-flash".into();
                        provider.api_key_required = true;
                        provider.extra_body = None;
                    });
                }
                if theme::secondary_button(ui, Key::OpenAiPresetGenericButton.text(self.language))
                    .clicked()
                {
                    self.draft.edit(|config| {
                        config.translation.openai.preset = ProviderPreset::Generic;
                        config.translation.openai.api_key_required = true;
                    });
                }
                if theme::secondary_button(ui, Key::OpenAiPresetLocalButton.text(self.language))
                    .clicked()
                {
                    self.draft.edit(|config| {
                        let provider = &mut config.translation.openai;
                        provider.preset = ProviderPreset::Generic;
                        provider.base_url = "http://127.0.0.1:8015/v1".into();
                        provider.api_key_required = false;
                    });
                }
                theme::status_chip(
                    ui,
                    match provider.preset {
                        ProviderPreset::DeepSeek => Key::OpenAiPresetDeepSeek.text(self.language),
                        ProviderPreset::Generic => Key::OpenAiPresetGeneric.text(self.language),
                    },
                    theme::MUTED,
                );
            });
            ui.add_space(10.0);
            ui.label(RichText::new(Key::BaseUrl.text(self.language)).color(theme::MUTED));
            if ui
                .add(
                    TextEdit::singleline(&mut base_url)
                        .desired_width(f32::INFINITY)
                        .hint_text("https://api.deepseek.com")
                        .font(egui::TextStyle::Monospace),
                )
                .changed()
            {
                let value = base_url.trim().trim_end_matches('/').to_owned();
                let deepseek = value == "https://api.deepseek.com";
                self.draft.edit(move |config| {
                    let provider = &mut config.translation.openai;
                    provider.base_url = value;
                    provider.preset = if deepseek {
                        ProviderPreset::DeepSeek
                    } else {
                        ProviderPreset::Generic
                    };
                });
            }
            if let Some(error) = &base_url_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            ui.add_space(8.0);
            ui.label(RichText::new(Key::Model.text(self.language)).color(theme::MUTED));
            if ui
                .add(
                    TextEdit::singleline(&mut model)
                        .desired_width(300.0)
                        .hint_text("deepseek-flash"),
                )
                .changed()
            {
                let value = model.trim().to_owned();
                self.draft.edit(move |config| {
                    config.translation.openai.model = value;
                });
            }
            if let Some(error) = &model_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .checkbox(&mut stream, Key::StreamResponse.text(self.language))
                    .changed()
                {
                    self.draft.edit(|config| {
                        config.translation.openai.stream = stream;
                    });
                }
                if ui
                    .checkbox(
                        &mut api_key_required,
                        Key::ApiKeyRequired.text(self.language),
                    )
                    .changed()
                {
                    self.draft.edit(|config| {
                        config.translation.openai.api_key_required = api_key_required;
                    });
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new(Key::ExtraBody.text(self.language)).color(theme::MUTED));
            if ui
                .add(
                    TextEdit::singleline(&mut extra_body)
                        .desired_width(f32::INFINITY)
                        .hint_text("{\"top_p\":0.9}")
                        .font(egui::TextStyle::Monospace),
                )
                .changed()
            {
                let value = extra_body.trim().to_owned();
                self.draft.edit(move |config| {
                    config.translation.openai.extra_body = (!value.is_empty()).then_some(value);
                });
            }
            if let Some(error) = &extra_body_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            ui.add_space(12.0);
            theme::section_title(
                ui,
                Key::ApiKeyTitle.text(self.language),
                Some(Key::ApiKeyHelp.text(self.language)),
            );
            if let Some(value) = &environment {
                ui.label(
                    RichText::new(
                        Key::CredentialEnvironment.format(self.language, &[("value", value)]),
                    )
                    .small()
                    .color(theme::SUCCESS),
                );
            } else if let Some(stored) = &stored {
                ui.label(RichText::new(stored).small().color(theme::SUCCESS));
            } else if !provider.api_key_required {
                ui.label(
                    RichText::new(Key::CredentialNotRequired.text(self.language))
                        .small()
                        .color(theme::SUCCESS),
                );
            } else {
                ui.label(
                    RichText::new(Key::CredentialMissing.text(self.language))
                        .small()
                        .color(theme::WARNING),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.api_key_input)
                        .password(true)
                        .hint_text("sk-…")
                        .desired_width(300.0),
                );
                let can_save = !self.api_key_input.trim().is_empty();
                if ui
                    .add_enabled(can_save, Button::new(Key::SaveKey.text(self.language)))
                    .clicked()
                {
                    let key = self.api_key_input.trim().to_owned();
                    self.draft
                        .edit(|config| config.translation.openai.api_key = Some(key.into()));
                    if self.draft.save(&mut self.controller) {
                        self.api_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some(Key::KeySaved.text(self.language).to_owned());
                    }
                }
                if ui.button(Key::RemoveSavedKey.text(self.language)).clicked() {
                    self.draft
                        .edit(|config| config.translation.openai.api_key = None);
                    if self.draft.save(&mut self.controller) {
                        self.api_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some(Key::KeyRemoved.text(self.language).to_owned());
                    }
                }
            });
            theme::help_text(ui, Key::ApiKeyFooter.text(self.language));
        });
    }

    fn gigachat_engine_panel(&mut self, ui: &mut egui::Ui) {
        let provider = self.draft.config().translation.gigachat.clone();
        let mut model = provider.model.clone();
        let model_error = if self.draft.last_error_field() == Some("translation.gigachat.model") {
            self.draft.last_error_message()
        } else {
            None
        };
        let resolved = resolve_gigachat_credential(provider.auth_key.as_ref());
        let stored = resolved.as_ref().map(|resolved| {
            Key::CredentialStored.format(
                self.language,
                &[
                    ("key", &resolved.masked()),
                    (
                        "source",
                        credential_source_label(resolved.source(), self.language),
                    ),
                ],
            )
        });
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::GigaChatTitle.text(self.language),
                Some(Key::GigaChatHelp.text(self.language)),
            );
            ui.add_space(8.0);
            ui.label(RichText::new(Key::BaseUrl.text(self.language)).color(theme::MUTED));
            ui.label(
                RichText::new(overglot_settings::GIGACHAT_BASE_URL)
                    .monospace()
                    .color(theme::TEXT),
            );
            theme::help_text(ui, Key::GigaChatEndpointHelp.text(self.language));
            ui.add_space(8.0);
            ui.label(RichText::new(Key::Model.text(self.language)).color(theme::MUTED));
            let mut model_changed = false;
            egui::ComboBox::from_id_salt("gigachat_model")
                .selected_text(model.clone())
                .width(260.0)
                .show_ui(ui, |ui| {
                    for known in overglot_settings::GIGACHAT_MODELS {
                        model_changed |= ui
                            .selectable_value(&mut model, known.to_owned(), known)
                            .changed();
                    }
                });
            model_changed |= ui
                .add(
                    TextEdit::singleline(&mut model)
                        .desired_width(260.0)
                        .hint_text(overglot_settings::GIGACHAT_DEFAULT_MODEL),
                )
                .changed();
            if model_changed {
                let value = model.trim().to_owned();
                self.draft.edit(move |config| {
                    config.translation.gigachat.model = value;
                });
            }
            if let Some(error) = &model_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            theme::help_text(ui, Key::GigaChatModelHelp.text(self.language));
            ui.add_space(12.0);
            theme::section_title(
                ui,
                Key::GigaChatAuthKey.text(self.language),
                Some(Key::GigaChatAuthKeyHelp.text(self.language)),
            );
            if let Some(stored) = &stored {
                ui.label(RichText::new(stored).small().color(theme::SUCCESS));
            } else {
                ui.label(
                    RichText::new(Key::CredentialMissing.text(self.language))
                        .small()
                        .color(theme::WARNING),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.gigachat_key_input)
                        .password(true)
                        .hint_text("GIGACHAT_AUTH_KEY")
                        .desired_width(300.0),
                );
                let can_save = !self.gigachat_key_input.trim().is_empty();
                if ui
                    .add_enabled(can_save, Button::new(Key::SaveKey.text(self.language)))
                    .clicked()
                {
                    let key = self.gigachat_key_input.trim().to_owned();
                    self.draft
                        .edit(|config| config.translation.gigachat.auth_key = Some(key.into()));
                    if self.draft.save(&mut self.controller) {
                        self.gigachat_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some(Key::KeySaved.text(self.language).to_owned());
                    }
                }
                if ui.button(Key::RemoveSavedKey.text(self.language)).clicked() {
                    self.draft
                        .edit(|config| config.translation.gigachat.auth_key = None);
                    if self.draft.save(&mut self.controller) {
                        self.gigachat_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some(Key::KeyRemoved.text(self.language).to_owned());
                    }
                }
            });
        });
    }

    fn ollama_engine_panel(&mut self, ui: &mut egui::Ui) {
        if let Some(result) = self
            .ollama_probe_events
            .as_ref()
            .map(|events| events.try_recv())
        {
            match result {
                Ok(health) => {
                    self.ollama_probe = Some(match health {
                        crate::runtime::engines::EngineHealth::Reachable => Ok(()),
                        crate::runtime::engines::EngineHealth::Unreachable(reason) => Err(reason),
                        crate::runtime::engines::EngineHealth::Unknown => Ok(()),
                    });
                    self.ollama_probe_events = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(50));
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.ollama_probe = Some(Err("health check stopped".into()));
                    self.ollama_probe_events = None;
                }
            }
        }
        let ollama = self.draft.config().translation.ollama.clone();
        let mut host = ollama.host.clone();
        let mut model = ollama.model.clone();
        let mut stream = ollama.stream;
        let host_error = if self.draft.last_error_field() == Some("translation.ollama.host") {
            self.draft.last_error_message()
        } else {
            None
        };
        let model_error = if self.draft.last_error_field() == Some("translation.ollama.model") {
            self.draft.last_error_message()
        } else {
            None
        };
        let probe = self.ollama_probe.clone();
        let mut probe_now = false;
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OllamaTitle.text(self.language),
                Some(Key::OllamaHelp.text(self.language)),
            );
            ui.label(RichText::new(Key::ServerAddress.text(self.language)).color(theme::MUTED));
            if ui
                .add(
                    TextEdit::singleline(&mut host)
                        .desired_width(f32::INFINITY)
                        .hint_text("http://127.0.0.1:11434")
                        .font(egui::TextStyle::Monospace),
                )
                .changed()
            {
                let value = host.trim().trim_end_matches('/').to_owned();
                self.draft
                    .edit(move |config| config.translation.ollama.host = value);
            }
            if let Some(error) = &host_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            ui.add_space(8.0);
            ui.label(RichText::new(Key::Model.text(self.language)).color(theme::MUTED));
            if ui
                .add(
                    TextEdit::singleline(&mut model)
                        .desired_width(320.0)
                        .hint_text("qwen2.5:3b"),
                )
                .changed()
            {
                let value = model.trim().to_owned();
                self.draft
                    .edit(move |config| config.translation.ollama.model = value);
            }
            if let Some(error) = &model_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            ui.add_space(8.0);
            if ui
                .checkbox(&mut stream, Key::StreamResponse.text(self.language))
                .changed()
            {
                self.draft.edit(|config| {
                    config.translation.ollama.stream = stream;
                });
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if theme::secondary_button(ui, Key::ProbeServer.text(self.language)).clicked() {
                    probe_now = true;
                }
                match &probe {
                    Some(Ok(())) => {
                        theme::status_chip(
                            ui,
                            Key::ServerReachable.text(self.language),
                            theme::SUCCESS,
                        );
                    }
                    Some(Err(error)) => {
                        theme::status_chip(
                            ui,
                            Key::ServerUnreachable.text(self.language),
                            theme::ERROR,
                        );
                        ui.label(RichText::new(error).small().color(theme::ERROR));
                    }
                    None => {
                        theme::status_chip(
                            ui,
                            Key::ServerNotChecked.text(self.language),
                            theme::MUTED,
                        );
                    }
                }
            });
            theme::help_text(ui, Key::OllamaFooter.text(self.language));
        });
        if probe_now {
            let host = self.draft.config().translation.ollama.host.clone();
            self.ollama_probe = None;
            self.ollama_probe_events = Some(crate::runtime::engines::probe_ollama_async(
                host,
                std::time::Duration::from_millis(1500),
            ));
        }
    }

    fn deepl_engine_panel(&mut self, ui: &mut egui::Ui) {
        let deepl = self.draft.config().translation.deepl.clone();
        let stored = deepl.api_key.as_ref().map(|key| mask_secret(key.expose()));
        let key_error = if self.draft.last_error_field() == Some("translation.deepl.api_key") {
            self.draft.last_error_message()
        } else {
            None
        };
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::DeepLTitle.text(self.language),
                Some(Key::DeepLHelp.text(self.language)),
            );
            if let Some(stored) = &stored {
                ui.label(
                    RichText::new(Key::CredentialStored.format(
                        self.language,
                        &[
                            ("key", stored),
                            ("source", Key::CredentialSourceConfig.text(self.language)),
                        ],
                    ))
                    .small()
                    .color(theme::SUCCESS),
                );
            } else {
                ui.label(
                    RichText::new(Key::DeepLKeyMissing.text(self.language))
                        .small()
                        .color(theme::WARNING),
                );
            }
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.deepl_key_input)
                        .password(true)
                        .hint_text("xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx:fx")
                        .desired_width(360.0),
                );
                let can_save = !self.deepl_key_input.trim().is_empty();
                if ui
                    .add_enabled(can_save, Button::new(Key::SaveKey.text(self.language)))
                    .clicked()
                {
                    let key = self.deepl_key_input.trim().to_owned();
                    self.draft
                        .edit(|config| config.translation.deepl.api_key = Some(key.into()));
                    if self.draft.save(&mut self.controller) {
                        self.deepl_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some(Key::DeepLKeySaved.text(self.language).to_owned());
                    }
                }
                if stored.is_some() && ui.button(Key::RemoveSavedKey.text(self.language)).clicked()
                {
                    self.draft
                        .edit(|config| config.translation.deepl.api_key = None);
                    if self.draft.save(&mut self.controller) {
                        self.deepl_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some(Key::DeepLKeyRemoved.text(self.language).to_owned());
                    }
                }
            });
            if let Some(error) = &key_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            theme::help_text(ui, Key::DeepLFooter.text(self.language));
        });
    }

    fn google_engine_panel(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, |ui| {
            theme::section_title(ui, Key::GoogleTitle.text(self.language), None);
            ui.label(RichText::new(Key::GoogleNoKey.text(self.language)).color(theme::TEXT));
            theme::help_text(ui, Key::GoogleHelp.text(self.language));
        });
    }

    fn bergamot_engine_panel(&mut self, ui: &mut egui::Ui) {
        self.sync_bergamot_pair();
        let pair = self.bergamot_pair.clone();
        let target = self
            .draft
            .config()
            .general
            .target_language
            .trim()
            .to_owned();
        let mut source = match self.bergamot_pair.split_once('-').map(|(source, _)| source) {
            Some("ja") => "ja",
            _ => "en",
        }
        .to_owned();
        let label = self.bergamot.state().label(self.language);
        let progress = self.bergamot.state().progress();
        let busy = self.bergamot.is_busy();
        let location = self.bergamot_models.root().display().to_string();
        let rows = plan_rows(&self.bergamot_models, &pair);
        let registered = !rows.is_empty();
        let can_download = !busy && registered;
        let can_remove = !busy
            && rows
                .iter()
                .any(|row| row.status != overglot_bergamot::PackageStatus::Missing);
        let engine_label = self.engine.state().label(self.language);
        let engine_progress = self.engine.state().progress();
        let engine_busy = self.engine.is_busy();
        let engine_downloadable = matches!(
            self.engine.state(),
            EngineUiState::Missing | EngineUiState::Error(_)
        );
        let engine_installed = matches!(self.engine.state(), EngineUiState::Installed { .. });
        let bin_path = overglot_bergamot::engine_path().display().to_string();
        let mut download = false;
        let mut remove = false;
        let mut refresh = false;
        let mut engine_download = false;

        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::BergamotTitle.text(self.language),
                Some(Key::BergamotHelp.text(self.language)),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(Key::BergamotPair.text(self.language)).color(theme::MUTED));
                egui::ComboBox::from_id_salt("bergamot_source")
                    .selected_text(if source == "ja" {
                        Key::TargetLanguageJa.text(self.language)
                    } else {
                        Key::TargetLanguageEn.text(self.language)
                    })
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut source,
                            "ja".into(),
                            Key::TargetLanguageJa.text(self.language),
                        );
                        ui.selectable_value(
                            &mut source,
                            "en".into(),
                            Key::TargetLanguageEn.text(self.language),
                        );
                    });
                ui.label(
                    RichText::new(
                        Key::BergamotTarget.format(self.language, &[("target", &target)]),
                    )
                    .color(theme::MUTED),
                );
            });
            if format!("{source}-{target}") != pair {
                self.bergamot_pair = format!("{source}-{target}");
                self.refresh_bergamot();
            }
            ui.add_space(8.0);
            ui.label(RichText::new(&label).color(if registered {
                theme::TEXT
            } else {
                theme::MUTED
            }));
            if let Some(progress) = progress {
                theme::progress_bar(ui, progress);
            }
            if registered {
                for row in &rows {
                    theme::value_row(
                        ui,
                        &Key::BergamotPackage.format(self.language, &[("pair", &row.pair)]),
                        format!("{} · {}", row.package, row.status_label(self.language)),
                    );
                }
            }
            if !registered {
                ui.label(
                    RichText::new(Key::BergamotUnavailableHelp.text(self.language))
                        .small()
                        .color(theme::WARNING),
                );
            }
            theme::value_block(ui, Key::Location.text(self.language), &location);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        can_download,
                        Button::new(Key::DownloadRestore.text(self.language)),
                    )
                    .clicked()
                {
                    download = true;
                }
                if ui
                    .add_enabled(
                        can_remove,
                        Button::new(Key::RemovePackage.text(self.language)),
                    )
                    .clicked()
                {
                    remove = true;
                }
                if ui.button(Key::CommonRefresh.text(self.language)).clicked() {
                    refresh = true;
                }
            });
            theme::help_text(ui, Key::BergamotPackageHelp.text(self.language));
            ui.add_space(10.0);
            ui.label(RichText::new(&engine_label).color(if engine_installed {
                theme::TEXT
            } else {
                theme::WARNING
            }));
            if let Some(progress) = engine_progress {
                theme::progress_bar(ui, progress);
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        engine_downloadable && !engine_busy,
                        Button::new(Key::DownloadEngine.text(self.language)),
                    )
                    .clicked()
                {
                    engine_download = true;
                }
            });
            theme::value_block(ui, Key::Binary.text(self.language), &bin_path);
            if !engine_installed {
                theme::help_text(ui, Key::BergamotEngineHelp.text(self.language));
            }
        });
        if download {
            self.start_bergamot_download();
        }
        if remove {
            self.remove_bergamot();
        }
        if engine_download {
            self.start_engine_download();
        }
        if refresh {
            self.refresh_bergamot();
            self.refresh_engine();
        }
    }

    pub(super) fn capture_page(&mut self, ui: &mut egui::Ui) {
        if theme::wide_enough_for_columns(ui.available_width()) {
            ui.columns(2, |columns| {
                self.capture_permission_card(&mut columns[0]);
                columns[0].add_space(12.0);
                self.capture_region_card(&mut columns[0]);
                self.capture_rate_card(&mut columns[1]);
                columns[1].add_space(12.0);
                self.capture_models_card(&mut columns[1]);
            });
        } else {
            self.capture_permission_card(ui);
            ui.add_space(12.0);
            self.capture_region_card(ui);
            ui.add_space(12.0);
            self.capture_rate_card(ui);
            ui.add_space(12.0);
            self.capture_models_card(ui);
        }
    }

    fn capture_permission_card(&mut self, ui: &mut egui::Ui) {
        let granted = self.capture_granted.load(Ordering::SeqCst);
        let renewal = self.grant_renewal_pending;
        let (permission_label, permission_help) =
            super::capture_permission_state(self.language, granted, renewal);
        let runtime = self.runtime_status_text();
        let runtime_error = matches!(TrayStatus::from_code(runtime.trim()), TrayStatus::Error(_));
        let mut request = false;
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::CapturePermissionTitle.text(self.language),
                Some(Key::CapturePermissionHelp.text(self.language)),
            );
            theme::status_chip_dot(
                ui,
                permission_label,
                if granted {
                    theme::SUCCESS
                } else {
                    theme::WARNING
                },
            );
            ui.add_space(5.0);
            theme::help_text(ui, permission_help);
            ui.add_space(7.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(self.controls_enabled, |ui| {
                    let button = if runtime_error {
                        theme::secondary_button(ui, Key::SetupReconnect.text(self.language))
                    } else if granted {
                        theme::secondary_button(ui, Key::SetupRequestAgain.text(self.language))
                    } else {
                        theme::primary_button(ui, Key::SetupRequestCapture.text(self.language))
                    };
                    if button.clicked() {
                        request = true;
                    }
                });
                if runtime_error {
                    ui.label(RichText::new(&runtime).small().color(theme::ERROR));
                }
            });
        });
        if request {
            self.request_capture_with_feedback();
        }
    }

    fn capture_region_card(&mut self, ui: &mut egui::Ui) {
        let saved = self.draft.config().region.clone();
        let confirmed = self.draft.config().setup.region_confirmed;
        let previous_output = self.draft.config().capture.output.clone();
        let mut selected_output = previous_output.clone();
        let output_names: Vec<String> = self
            .outputs
            .iter()
            .map(|output| output.name().to_owned())
            .collect();
        let preview_output = self
            .outputs
            .iter()
            .find(|output| Some(output.name()) == selected_output.as_deref())
            .or_else(|| self.outputs.first())
            .cloned();
        let aspect = preview_output
            .as_ref()
            .map(|output| output.logical_width() as f32 / output.logical_height().max(1) as f32)
            .unwrap_or(16.0 / 9.0);
        let pixel_rect = preview_output.as_ref().and_then(|output| {
            saved
                .to_pixel_rect(output.logical_width(), output.logical_height())
                .ok()
        });
        let picker_active = self.picker_active();
        let picker_status = self.picker_status();
        let picker_error = self.picker_message_is_error();
        let mut select = false;
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::CaptureRegionTitle.text(self.language),
                Some(Key::CaptureRegionHelp.text(self.language)),
            );
            if output_names.is_empty() {
                theme::help_text(ui, Key::CaptureNoOutputs.text(self.language));
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(Key::CaptureMonitor.text(self.language)).color(theme::MUTED),
                    );
                    egui::ComboBox::from_id_salt("capture_output")
                        .selected_text(
                            selected_output
                                .as_deref()
                                .unwrap_or(Key::OverviewAuto.text(self.language)),
                        )
                        .width(220.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(
                                &mut selected_output,
                                None,
                                Key::OverviewAuto.text(self.language),
                            );
                            for name in &output_names {
                                ui.selectable_value(&mut selected_output, Some(name.clone()), name);
                            }
                        });
                });
            }
            ui.add_space(8.0);
            theme::monitor_region_preview(
                ui,
                aspect,
                saved.x() as f32,
                saved.y() as f32,
                saved.width() as f32,
                saved.height() as f32,
            );
            theme::help_text(ui, Key::CaptureRegionPreviewHelp.text(self.language));
            ui.add_space(6.0);
            if confirmed {
                theme::status_chip(
                    ui,
                    Key::CaptureRegionConfirmed.text(self.language),
                    theme::SUCCESS,
                );
            } else {
                theme::status_chip(
                    ui,
                    Key::CaptureRegionUnconfirmed.text(self.language),
                    theme::WARNING,
                );
            }
            ui.add_space(4.0);
            theme::value_row(
                ui,
                Key::CaptureRegionFractions.text(self.language),
                format!(
                    "x {:.3}, y {:.3}, {:.3} × {:.3}",
                    saved.x(),
                    saved.y(),
                    saved.width(),
                    saved.height()
                ),
            );
            if let Some(rect) = pixel_rect {
                theme::value_row(
                    ui,
                    Key::CaptureRegionPixels.text(self.language),
                    format!(
                        "x {}, y {}, {} × {}",
                        rect.x(),
                        rect.y(),
                        rect.width(),
                        rect.height()
                    ),
                );
            }
            if !saved.cutouts().is_empty() {
                theme::value_row(
                    ui,
                    Key::CaptureExcludedPieces.text(self.language),
                    saved.cutouts().len().to_string(),
                );
            }
            ui.add_space(6.0);
            let label = if picker_active {
                Key::CaptureSelectingOnScreen.text(self.language)
            } else {
                Key::SetupSelectOnScreen.text(self.language)
            };
            ui.add_enabled_ui(!picker_active, |ui| {
                let button = if confirmed {
                    theme::secondary_button(ui, label)
                } else {
                    theme::primary_button(ui, label)
                };
                if button.clicked() {
                    select = true;
                }
            });
            if let Some(message) = picker_status {
                let color = if picker_error {
                    theme::ERROR
                } else if picker_active {
                    theme::WARNING
                } else {
                    theme::MUTED
                };
                ui.label(RichText::new(message).small().color(color));
            }
            theme::help_text(ui, Key::CapturePickerHelp.text(self.language));
        });

        if selected_output != previous_output {
            let needs_renewal = super::monitor_change_needs_renewal(
                previous_output.as_deref(),
                selected_output.as_deref(),
            );
            self.draft
                .edit(|config| config.capture.output = selected_output.clone());
            if self.draft.save(&mut self.controller) {
                if needs_renewal {
                    self.capture_granted.store(false, Ordering::SeqCst);
                    self.grant_renewal_pending = true;
                    self.status = Some(
                        Key::CaptureMonitorSavedRenewal
                            .text(self.language)
                            .to_owned(),
                    );
                } else {
                    self.status = Some(Key::CaptureMonitorSaved.text(self.language).to_owned());
                }
                let _ = self.send(UiCommand::SettingsChanged);
            }
        }
        if select {
            self.begin_region_selection();
        }
    }

    fn capture_rate_card(&mut self, ui: &mut egui::Ui) {
        self.draft.edit_if_changed(|config| {
            theme::card(ui, |ui| {
                let mut changed = false;
                theme::section_title(ui, Key::CaptureRateTitle.text(self.language), None);
                changed |= theme::slider_row(
                    ui,
                    Key::CaptureFps.text(self.language),
                    &mut config.capture.fps,
                    1..=10,
                    Key::UnitFps.text(self.language),
                );
                changed
            })
        });
        self.inline_error(ui, "capture.");
    }

    fn capture_models_card(&mut self, ui: &mut egui::Ui) {
        let model_label = self.model.state().label(self.language);
        let model_progress = self.model.state().progress();
        let location = self
            .manager
            .as_ref()
            .map(|manager| manager.root().display().to_string());
        let model_error = self.model_error.clone();
        let busy = self.model.is_busy();
        let can_download = self.manager.is_some() && self.model.can_download() && !busy;
        let can_remove = self.model.can_remove() && !busy;
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::OcrModelsTitle.text(self.language),
                Some(Key::OcrModelsHelp.text(self.language)),
            );
            ui.label(RichText::new(model_label).color(theme::TEXT));
            if let Some(progress) = model_progress {
                ui.add_space(4.0);
                theme::progress_bar(ui, progress);
            }
            if let Some(error) = &model_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            if let Some(location) = &location {
                theme::value_block(ui, Key::Location.text(self.language), location);
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(
                        can_download,
                        Button::new(Key::DownloadRestore.text(self.language)),
                    )
                    .clicked()
                {
                    self.start_download();
                }
                if ui
                    .add_enabled(
                        can_remove,
                        Button::new(Key::RemoveModels.text(self.language)),
                    )
                    .clicked()
                {
                    self.remove_models();
                }
                if ui.button(Key::CommonRefresh.text(self.language)).clicked() {
                    self.refresh_models();
                }
            });
        });
    }

    pub(super) fn advanced_page(&mut self, ui: &mut egui::Ui) {
        let mut capture_backend = self.draft.config().capture.backend;
        let mut overlay_backend = self.draft.config().overlay.backend;
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::BackendsTitle.text(self.language),
                Some(Key::BackendsHelp.text(self.language)),
            );
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(Key::CaptureBackend.text(self.language)).color(theme::MUTED),
                );
                egui::ComboBox::from_id_salt("capture_backend")
                    .selected_text(match capture_backend {
                        CaptureBackendKind::Auto => Key::OverviewAuto.text(self.language),
                        CaptureBackendKind::Portal => "portal",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut capture_backend,
                            CaptureBackendKind::Auto,
                            Key::OverviewAuto.text(self.language),
                        );
                        ui.selectable_value(
                            &mut capture_backend,
                            CaptureBackendKind::Portal,
                            "portal",
                        );
                    });
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(Key::OverlayBackend.text(self.language)).color(theme::MUTED),
                );
                egui::ComboBox::from_id_salt("overlay_backend")
                    .selected_text(match overlay_backend {
                        OverlayBackendKind::Auto => Key::OverviewAuto.text(self.language),
                        OverlayBackendKind::LayerShell => "layer-shell",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(
                            &mut overlay_backend,
                            OverlayBackendKind::Auto,
                            Key::OverviewAuto.text(self.language),
                        );
                        ui.selectable_value(
                            &mut overlay_backend,
                            OverlayBackendKind::LayerShell,
                            "layer-shell",
                        );
                    });
            });
            if capture_backend != self.draft.config().capture.backend {
                self.draft
                    .edit(|config| config.capture.backend = capture_backend);
            }
            if overlay_backend != self.draft.config().overlay.backend {
                self.draft
                    .edit(|config| config.overlay.backend = overlay_backend);
            }
            theme::help_text(ui, Key::AdvancedCaptureHelp.text(self.language));
        });

        self.inline_error(ui, "capture.backend");
        self.inline_error(ui, "overlay.backend");

        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            theme::card(ui, |ui| {
                let mut changed = false;
                theme::section_title(ui, Key::PipelineTitle.text(self.language), None);
                theme::help_text(ui, Key::AdvancedPipelineHelp.text(self.language));
                changed |= theme::slider_row(
                    ui,
                    Key::PipelineSettle.text(self.language),
                    &mut config.pipeline.settle_ms,
                    0..=10_000,
                    Key::UnitMs.text(self.language),
                );
                changed |= theme::slider_row(
                    ui,
                    Key::PipelineGrowth.text(self.language),
                    &mut config.pipeline.growth_settle_ms,
                    0..=10_000,
                    Key::UnitMs.text(self.language),
                );
                theme::help_text(ui, Key::PipelineSettleHelp.text(self.language));
                if config.dialogue.text_reveal == TextRevealMode::Instant {
                    theme::help_text(ui, Key::PipelineInstantHelp.text(self.language));
                }
                changed |= theme::slider_row(
                    ui,
                    Key::PipelineSimilarity.text(self.language),
                    &mut config.pipeline.similarity,
                    0.0..=1.0,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::PipelineLinger.text(self.language),
                    &mut config.pipeline.linger_ms,
                    0..=60_000,
                    Key::UnitMs.text(self.language),
                );
                changed |= theme::slider_row(
                    ui,
                    Key::PipelineMinText.text(self.language),
                    &mut config.pipeline.min_text_chars,
                    0..=100,
                    "",
                );
                theme::help_text(ui, Key::PipelineMinTextHelp.text(self.language));
                changed |= theme::slider_row(
                    ui,
                    Key::PipelineMaxPending.text(self.language),
                    &mut config.dialogue.max_pending_lines,
                    1..=64,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::PipelineMaxInFlight.text(self.language),
                    &mut config.translation.max_in_flight,
                    1..=5,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::PipelineTimeout.text(self.language),
                    &mut config.translation.openai.timeout_ms,
                    500..=60_000,
                    Key::UnitMs.text(self.language),
                );
                changed
            })
        });

        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            theme::card(ui, |ui| {
                theme::section_title(
                    ui,
                    Key::OcrFiltersTitle.text(self.language),
                    Some(Key::OcrFiltersHelp.text(self.language)),
                );
                let mut input = std::mem::take(&mut self.filter_patterns_input);
                let changed = ui
                    .add(
                        TextEdit::multiline(&mut input)
                            .desired_rows(4)
                            .desired_width(f32::INFINITY)
                            .hint_text(r"(?i)\b[A-Z]{2}\s?\d{4}\b"),
                    )
                    .changed();
                self.filter_patterns_input = input;
                if changed {
                    let patterns = parse_filter_patterns(&self.filter_patterns_input);
                    if patterns != config.pipeline.filter_patterns {
                        config.pipeline.filter_patterns = patterns;
                    }
                }
                theme::help_text(ui, Key::OcrFiltersFieldHelp.text(self.language));
                theme::help_text(ui, Key::OcrFiltersExample.text(self.language));
                changed
            })
        });
        self.inline_error(ui, "pipeline.filter_patterns");

        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            theme::card(ui, |ui| {
                let mut changed = false;
                theme::section_title(
                    ui,
                    Key::IdleTitle.text(self.language),
                    Some(Key::IdleGlobalHelp.text(self.language)),
                );
                changed |= theme::slider_row(
                    ui,
                    Key::IdleEnter.text(self.language),
                    &mut config.pipeline.idle_enter_threshold,
                    0.0..=1.0,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::IdleUnlock.text(self.language),
                    &mut config.pipeline.idle_unlock_threshold,
                    0.0..=1.0,
                    "",
                );
                theme::help_text(ui, Key::IdleUnlockHelp.text(self.language));
                changed |= theme::slider_row(
                    ui,
                    Key::IdleTextSimilarity.text(self.language),
                    &mut config.pipeline.idle_text_similarity,
                    0.0..=1.0,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::IdlePasses.text(self.language),
                    &mut config.pipeline.idle_passes,
                    1..=10,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::IdleMinTime.text(self.language),
                    &mut config.pipeline.idle_min_ms,
                    0..=60_000,
                    Key::UnitMs.text(self.language),
                );
                changed |= theme::slider_row(
                    ui,
                    Key::IdleSample.text(self.language),
                    &mut config.pipeline.idle_sample_ms,
                    200..=10_000,
                    Key::UnitMs.text(self.language),
                );
                changed |= theme::slider_row(
                    ui,
                    Key::IdleDeepSample.text(self.language),
                    &mut config.pipeline.idle_deep_sample_ms,
                    500..=30_000,
                    Key::UnitMs.text(self.language),
                );
                changed |= theme::slider_row(
                    ui,
                    Key::IdleBurst.text(self.language),
                    &mut config.pipeline.idle_burst_samples,
                    1..=64,
                    "",
                );
                theme::help_text(ui, Key::IdleHelp.text(self.language));
                changed
            })
        });

        self.inline_error(ui, "pipeline.");
        self.inline_error(ui, "dialogue.");
        self.inline_error(ui, "translation.");

        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            theme::card(ui, |ui| {
                let mut changed = false;
                theme::section_title(
                    ui,
                    Key::AdvancedOcrTitle.text(self.language),
                    Some(Key::AdvancedOcrHelp.text(self.language)),
                );
                theme::value_row(
                    ui,
                    Key::OcrEngine.text(self.language),
                    match config.ocr.engine {
                        OcrEngineKind::PpocrV6 => "PP-OCRv6",
                    },
                );
                changed |= theme::slider_row(
                    ui,
                    Key::OcrConfidence.text(self.language),
                    &mut config.ocr.confidence,
                    0.0..=1.0,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::OcrMinChars.text(self.language),
                    &mut config.ocr.min_chars,
                    1..=100,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::OcrThreads.text(self.language),
                    &mut config.ocr.threads,
                    1..=16,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    Key::OcrDetLimit.text(self.language),
                    &mut config.ocr.det_limit_side_len,
                    480..=1280,
                    "",
                );
                theme::help_text(ui, Key::OcrDetLimitHelp.text(self.language));
                changed
            })
        });
        self.inline_error(ui, "ocr.");

        ui.add_space(12.0);
        let path = self.controller.path().display().to_string();
        let warnings = self.controller.warnings().to_vec();
        let runtime = self.runtime_status_text();
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::DiagnosticsTitle.text(self.language),
                Some(Key::AdvancedDiagnosticsHelp.text(self.language)),
            );
            theme::value_block(ui, Key::ConfigFile.text(self.language), path);
            if theme::ghost_button(ui, Key::OpenConfigFolder.text(self.language)).clicked()
                && let Some(dir) = self.controller.path().parent()
            {
                let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
            }
            if !warnings.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(Key::CommonWarnings.text(self.language))
                        .strong()
                        .color(theme::WARNING),
                );
                for warning in warnings {
                    ui.label(RichText::new(warning).small().color(theme::WARNING));
                }
            }
            if matches!(TrayStatus::from_code(runtime.trim()), TrayStatus::Error(_)) {
                ui.add_space(8.0);
                ui.label(RichText::new(runtime).small().color(theme::ERROR));
            }
        });
    }

    pub(super) fn profiles_page(&mut self, ui: &mut egui::Ui) {
        let active_slug = self.controller.active_profile_slug().to_owned();
        let active_name = self.controller.active_profile_name().to_owned();
        let setup = self.controller.config().setup.clone();
        let summaries = self.controller.profile_summaries();
        let ready = setup.region_confirmed && setup.languages_confirmed;

        let mut start_rename = false;
        let mut save_rename = false;
        let mut cancel_rename = false;
        let mut delete = false;
        let mut select: Option<String> = None;
        let mut create = false;
        let mut duplicate = false;

        theme::card(ui, |ui| {
            ui.horizontal_top(|ui| {
                theme::profile_marker(ui, true, self.language);
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&active_name)
                                .size(22.0)
                                .strong()
                                .color(theme::TEXT),
                        );
                        theme::status_chip(
                            ui,
                            Key::CommonActive.text(self.language),
                            theme::ACCENT,
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(&active_slug)
                                .small()
                                .monospace()
                                .color(theme::FAINT),
                        );
                        theme::status_chip(
                            ui,
                            if ready {
                                Key::ProfilesReady.text(self.language)
                            } else {
                                Key::ProfilesNotConfirmed.text(self.language)
                            },
                            if ready {
                                theme::SUCCESS
                            } else {
                                theme::WARNING
                            },
                        );
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    if active_slug != DEFAULT_PROFILE_SLUG
                        && theme::danger_button(ui, Key::ProfilesDeleteProfile.text(self.language))
                            .clicked()
                    {
                        delete = true;
                    }
                    if theme::secondary_button(ui, Key::ProfilesRenameAction.text(self.language))
                        .clicked()
                    {
                        start_rename = true;
                    }
                });
            });
            if self.profile_rename_editing {
                ui.add_space(8.0);
                ui.separator();
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        TextEdit::singleline(&mut self.profile_rename_input)
                            .desired_width(280.0)
                            .hint_text(Key::ProfilesRenameHintInline.text(self.language)),
                    );
                    if theme::primary_button(ui, Key::ProfilesSaveRename.text(self.language))
                        .clicked()
                    {
                        save_rename = true;
                    }
                    if theme::secondary_button(ui, Key::ProfilesCancelRename.text(self.language))
                        .clicked()
                    {
                        cancel_rename = true;
                    }
                });
            }
            ui.add_space(5.0);
            theme::help_text(ui, Key::ProfilesActiveHelp.text(self.language));
        });

        if start_rename {
            self.profile_rename_editing = true;
            self.profile_rename_input = active_name.clone();
        }
        if cancel_rename {
            self.profile_rename_editing = false;
        }
        if save_rename && self.rename_active_profile_from_ui() {
            self.profile_rename_editing = false;
        }
        if delete {
            self.profile_delete = Some(active_slug.clone());
        }

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(Key::ProfilesAllTitle.text(self.language))
                        .size(16.0)
                        .strong()
                        .color(theme::TEXT),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let count = summaries.len().to_string();
                    ui.label(
                        RichText::new(
                            Key::ProfilesCount.format(self.language, &[("count", &count)]),
                        )
                        .small()
                        .color(theme::FAINT),
                    );
                });
            });
            theme::help_text(ui, Key::ProfilesSwitchHelp.text(self.language));
            ui.add_space(4.0);
            for summary in &summaries {
                let selected = summary.active;
                let row_width = ui.available_width();
                let row = Frame::new()
                    .fill(if selected {
                        theme::ACCENT_SOFT
                    } else {
                        theme::SURFACE_ALT
                    })
                    .stroke(Stroke::new(
                        1.0,
                        if selected {
                            theme::ACCENT.gamma_multiply(0.4)
                        } else {
                            theme::BORDER
                        },
                    ))
                    .corner_radius(CornerRadius::same(8))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_min_width((row_width - 20.0).max(0.0));
                        ui.horizontal(|ui| {
                            theme::profile_marker(ui, summary.active, self.language);
                            ui.vertical(|ui| {
                                ui.spacing_mut().item_spacing.y = 1.0;
                                ui.label(RichText::new(&summary.name).strong().color(theme::TEXT));
                                ui.label(
                                    RichText::new(&summary.slug)
                                        .small()
                                        .monospace()
                                        .color(theme::FAINT),
                                );
                            });
                            if !summary.valid {
                                theme::status_chip(
                                    ui,
                                    Key::ProfilesFileError.text(self.language),
                                    theme::ERROR,
                                );
                            } else if !summary.setup_complete {
                                theme::status_chip(
                                    ui,
                                    Key::ProfilesSetupIncompleteChip.text(self.language),
                                    theme::WARNING,
                                );
                            }
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if summary.active {
                                    theme::status_chip(
                                        ui,
                                        Key::ProfilesCurrentChip.text(self.language),
                                        theme::ACCENT,
                                    );
                                } else if summary.valid
                                    && theme::secondary_button(
                                        ui,
                                        Key::ProfilesSelect.text(self.language),
                                    )
                                    .clicked()
                                {
                                    select = Some(summary.slug.clone());
                                }
                            });
                        });
                    });
                let response = ui.interact(
                    row.response.rect,
                    ui.scope_id().with(("profile_row", &summary.slug)),
                    Sense::click(),
                );
                if response.clicked() && !summary.active && summary.valid {
                    select = Some(summary.slug.clone());
                }
                ui.add_space(6.0);
            }
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::ProfilesNewTitle.text(self.language),
                Some(Key::ProfilesNewHelp.text(self.language)),
            );
            theme::help_text(ui, Key::ProfilesCreateHint.text(self.language));
            ui.add(
                TextEdit::singleline(&mut self.profile_name_input)
                    .desired_width(320.0)
                    .hint_text(Key::ProfilesNewHint.text(self.language)),
            );
            ui.horizontal_wrapped(|ui| {
                if theme::primary_button(ui, Key::ProfilesCreate.text(self.language)).clicked() {
                    create = true;
                }
                if theme::secondary_button(ui, Key::ProfilesDuplicate.text(self.language)).clicked()
                {
                    duplicate = true;
                }
            });
            theme::help_text(ui, Key::ProfilesDuplicateHint.text(self.language));
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::ProfilesIdleTitle.text(self.language),
                Some(Key::ProfilesGlobalHelp.text(self.language)),
            );
            self.draft.edit_if_changed(|config| {
                theme::toggle_row(
                    ui,
                    Key::ProfilesIdleToggle.text(self.language),
                    Some(Key::ProfilesIdleHelp.text(self.language)),
                    &mut config.dialogue.static_content_idle,
                )
            });
        });
        self.inline_error(ui, "dialogue.static_content_idle");

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                Key::ProfilesContrastTitle.text(self.language),
                Some(Key::ProfilesGlobalHelp.text(self.language)),
            );
            self.draft.edit_if_changed(|config| {
                theme::toggle_row(
                    ui,
                    Key::ProfilesContrastToggle.text(self.language),
                    Some(Key::ProfilesContrastHelp.text(self.language)),
                    &mut config.ocr.enhance_contrast,
                )
            });
        });
        self.inline_error(ui, "ocr.enhance_contrast");

        if let Some(slug) = select {
            self.select_profile_from_ui(&slug);
        }
        if create {
            self.create_profile_from_ui();
        }
        if duplicate {
            self.duplicate_active_profile_from_ui();
        }

        if let Some(slug) = self.profile_delete.clone() {
            let name = summaries
                .iter()
                .find(|summary| summary.slug == slug)
                .map(|summary| summary.name.clone())
                .unwrap_or_else(|| slug.clone());
            let language = self.language;
            let mut confirm = false;
            let mut cancel = false;
            egui::Modal::new(egui::Id::unique("delete_profile"))
                .frame(theme::card_frame())
                .show(ui.ctx(), |ui| {
                    ui.set_min_width(380.0);
                    theme::section_title(
                        ui,
                        Key::ProfilesDeleteTitle.text(language),
                        Some(Key::ProfilesDeleteHelp.text(language)),
                    );
                    ui.label(
                        RichText::new(
                            Key::ProfilesDeleteConfirm.format(language, &[("name", &name)]),
                        )
                        .color(theme::TEXT),
                    );
                    ui.add_space(12.0);
                    ui.horizontal(|ui| {
                        if theme::danger_button(ui, Key::CommonDelete.text(language)).clicked() {
                            confirm = true;
                        }
                        if theme::secondary_button(ui, Key::CommonCancel.text(language)).clicked() {
                            cancel = true;
                        }
                    });
                });
            if confirm {
                self.profile_delete = None;
                self.delete_profile_from_ui(&slug);
            } else if cancel {
                self.profile_delete = None;
            }
        }

        if let Some(error) = &self.profile_error {
            ui.add_space(8.0);
            theme::banner(ui, error, theme::ERROR);
            if self.controller.active_profile_slug() != self.draft.profile_slug()
                && theme::secondary_button(ui, Key::ProfilesReloadSettings.text(self.language))
                    .clicked()
            {
                self.reload_after_external_profile_change();
            }
        }
        if let Some(notice) = &self.profile_notice {
            ui.add_space(8.0);
            theme::banner(ui, notice, theme::SUCCESS);
        }
    }

    fn save_draft_before_profile_action(&mut self) -> bool {
        if !self.draft.is_dirty() {
            return true;
        }
        if self.draft.save(&mut self.controller) {
            let _ = self.send(UiCommand::SettingsChanged);
            true
        } else {
            self.profile_error = Some(Key::ProfilesSaveBeforeSwitch.text(self.language).to_owned());
            false
        }
    }

    fn after_profile_change(&mut self, message: &str) {
        self.draft = SettingsDraft::new(self.controller.config());
        self.language = overglot_i18n::resolve(self.draft.config().ui.language);
        self.filter_patterns_input =
            filter_patterns_text(&self.draft.config().pipeline.filter_patterns);
        self.target_language_custom = false;
        self.profile_rename_editing = false;
        self.profile_rename_input = self.controller.active_profile_name().to_owned();
        self.profile_name_input.clear();
        self.profile_delete = None;
        self.profile_error = None;
        self.profile_notice = Some(message.to_owned());
        self.status = Some(message.to_owned());
        let _ = self.send(UiCommand::SettingsChanged);
    }

    pub(super) fn select_profile_from_ui(&mut self, slug: &str) {
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.select_profile(slug) {
            Ok(()) => {
                let name = self.controller.active_profile_name().to_owned();
                self.after_profile_change(
                    &Key::ProfileSelected.format(self.language, &[("name", &name)]),
                );
            }
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn create_profile_from_ui(&mut self) {
        let name = self.profile_name_input.trim().to_owned();
        if name.is_empty() {
            self.profile_error = Some(Key::ProfileNameRequired.text(self.language).to_owned());
            return;
        }
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.create_profile(&name) {
            Ok(_) => self.after_profile_change(
                &Key::ProfileCreated.format(self.language, &[("name", &name)]),
            ),
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn duplicate_active_profile_from_ui(&mut self) {
        let name = self.profile_name_input.trim().to_owned();
        if name.is_empty() {
            self.profile_error = Some(Key::ProfileNameRequired.text(self.language).to_owned());
            return;
        }
        let source = self.controller.active_profile_slug().to_owned();
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.duplicate_profile(&source, &name) {
            Ok(_) => self.after_profile_change(
                &Key::ProfileCreated.format(self.language, &[("name", &name)]),
            ),
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn rename_active_profile_from_ui(&mut self) -> bool {
        let slug = self.controller.active_profile_slug().to_owned();
        let name = self.profile_rename_input.trim().to_owned();
        if name.is_empty() {
            self.profile_error = Some(Key::ProfileNameRequired.text(self.language).to_owned());
            return false;
        }
        if !self.save_draft_before_profile_action() {
            return false;
        }
        match self.controller.rename_profile(&slug, &name) {
            Ok(()) => {
                self.after_profile_change(
                    &Key::ProfileRenamed.format(self.language, &[("name", &name)]),
                );
                true
            }
            Err(error) => {
                self.profile_error = Some(error.to_string());
                false
            }
        }
    }

    fn delete_profile_from_ui(&mut self, slug: &str) {
        if slug == DEFAULT_PROFILE_SLUG {
            self.profile_error = Some(
                Key::ProfileDefaultCannotDelete
                    .text(self.language)
                    .to_owned(),
            );
            return;
        }
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.delete_profile(slug) {
            Ok(()) => self.after_profile_change(Key::ProfileDeletedDefault.text(self.language)),
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn reload_after_external_profile_change(&mut self) {
        self.controller.reload();
        self.draft = SettingsDraft::new(self.controller.config());
        self.language = overglot_i18n::resolve(self.draft.config().ui.language);
        self.filter_patterns_input =
            filter_patterns_text(&self.draft.config().pipeline.filter_patterns);
        self.target_language_custom = false;
        self.profile_rename_editing = false;
        self.profile_rename_input = self.controller.active_profile_name().to_owned();
        self.profile_delete = None;
        self.profile_error = None;
        self.profile_notice = Some(Key::SettingsReloaded.text(self.language).to_owned());
        let _ = self.send(UiCommand::SettingsChanged);
    }

    pub(super) fn setup_page(&mut self, ui: &mut egui::Ui) {
        let facts = self.setup_facts();
        let remaining = facts.remaining();
        let total = SetupItem::ALL.len();
        let done = total - remaining.len();
        theme::card(ui, |ui| {
            let values = [("done", done.to_string()), ("total", total.to_string())];
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(Key::SetupDoneCount.format(
                        self.language,
                        &[("done", &values[0].1), ("total", &values[1].1)],
                    ))
                    .size(18.0)
                    .strong()
                    .color(theme::TEXT),
                );
                if remaining.is_empty() {
                    theme::status_chip(ui, Key::SetupReady.text(self.language), theme::SUCCESS);
                }
            });
            ui.add_space(4.0);
            theme::progress_bar(ui, done as f32 / total as f32);
            theme::help_text(ui, Key::SetupRunsAutomatically.text(self.language));
            theme::help_text(ui, Key::SetupIntro.text(self.language));
        });
        theme::help_text(ui, Key::SetupScope.text(self.language));

        ui.add_space(12.0);
        for (index, item) in SetupItem::ALL.into_iter().enumerate() {
            let complete = !remaining.contains(&item);
            let next = remaining.first() == Some(&item);
            let width = ui.available_width();
            Frame::new()
                .fill(if next {
                    theme::ACCENT_SOFT
                } else {
                    theme::SURFACE
                })
                .stroke(Stroke::new(
                    1.0,
                    if next {
                        theme::ACCENT.gamma_multiply(0.45)
                    } else {
                        theme::BORDER
                    },
                ))
                .corner_radius(CornerRadius::same(12))
                .inner_margin(Margin::same(16))
                .show(ui, |ui| {
                    ui.set_min_width((width - 32.0).max(0.0));
                    ui.horizontal_top(|ui| {
                        setup_step_mark(ui, index + 1, complete, next);
                        ui.add_space(2.0);
                        ui.vertical(|ui| {
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(setup_label(item, self.language))
                                        .strong()
                                        .color(theme::TEXT),
                                );
                                if complete {
                                    theme::status_chip(
                                        ui,
                                        Key::SetupCompleted.text(self.language),
                                        theme::SUCCESS,
                                    );
                                } else if next {
                                    theme::status_chip(
                                        ui,
                                        Key::SetupNext.text(self.language),
                                        theme::ACCENT,
                                    );
                                }
                            });
                            theme::help_text(ui, setup_help(item, self.language));
                            ui.add_space(6.0);
                            self.setup_action(ui, item, complete);
                            if item == SetupItem::Region
                                && let Some(message) = self.picker_status()
                            {
                                let color = if self.picker_message_is_error() {
                                    theme::ERROR
                                } else if self.picker_active() {
                                    theme::WARNING
                                } else {
                                    theme::MUTED
                                };
                                ui.label(RichText::new(message).small().color(color));
                            }
                            if item == SetupItem::Models
                                && let Some(progress) = self.model.state().progress()
                            {
                                ui.add_space(4.0);
                                theme::progress_bar(ui, progress);
                            }
                        });
                    });
                });
            ui.add_space(8.0);
        }
    }

    fn setup_action(&mut self, ui: &mut egui::Ui, item: SetupItem, complete: bool) {
        match item {
            SetupItem::CapturePermission => {
                let runtime = self.runtime_status_text();
                let error = matches!(TrayStatus::from_code(runtime.trim()), TrayStatus::Error(_));
                let label = if error {
                    Key::SetupReconnect.text(self.language)
                } else if complete {
                    Key::SetupRequestAgain.text(self.language)
                } else if self.grant_renewal_pending {
                    Key::SetupGrantAgain.text(self.language)
                } else {
                    Key::SetupRequestCapture.text(self.language)
                };
                let mut clicked = false;
                ui.add_enabled_ui(self.controls_enabled, |ui| {
                    let button = if complete {
                        theme::secondary_button(ui, label)
                    } else {
                        theme::primary_button(ui, label)
                    };
                    clicked = button.clicked();
                });
                if clicked {
                    self.request_capture_with_feedback();
                }
            }
            SetupItem::Region => {
                let active = self.picker_active();
                let label = if active {
                    Key::SetupSelecting.text(self.language)
                } else {
                    Key::SetupSelectOnScreen.text(self.language)
                };
                let mut clicked = false;
                ui.add_enabled_ui(!active, |ui| {
                    let button = if complete {
                        theme::secondary_button(ui, label)
                    } else {
                        theme::primary_button(ui, label)
                    };
                    clicked = button.clicked();
                });
                if clicked {
                    self.begin_region_selection();
                }
            }
            SetupItem::Languages => {
                ui.horizontal_wrapped(|ui| {
                    if theme::primary_button(ui, Key::SetupConfirmLanguages.text(self.language))
                        .clicked()
                    {
                        self.confirm_languages();
                    }
                    if theme::secondary_button(ui, Key::SetupOpenTranslation.text(self.language))
                        .clicked()
                    {
                        self.page = SettingsPage::Translation;
                        self.status = None;
                    }
                });
            }
            SetupItem::Credential => {
                if theme::primary_button(ui, Key::SetupOpenTranslation.text(self.language))
                    .clicked()
                {
                    self.page = SettingsPage::Translation;
                    self.status = None;
                }
            }
            SetupItem::Models => {
                let busy = self.model.is_busy();
                let can_download = self.manager.is_some() && self.model.can_download() && !busy;
                ui.horizontal_wrapped(|ui| {
                    if ui
                        .add_enabled(
                            can_download,
                            Button::new(Key::SetupDownloadModels.text(self.language)),
                        )
                        .clicked()
                    {
                        self.start_download();
                    }
                    if complete {
                        theme::status_chip(ui, Key::SetupReady.text(self.language), theme::SUCCESS);
                    }
                });
            }
        }
    }
}

fn setup_step_mark(ui: &mut egui::Ui, index: usize, complete: bool, next: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    let color = if complete {
        theme::SUCCESS
    } else if next {
        theme::ACCENT
    } else {
        theme::BORDER_STRONG
    };
    painter.circle_filled(
        center,
        11.0,
        color.gamma_multiply(if complete { 0.25 } else { 0.16 }),
    );
    painter.circle_stroke(center, 11.0, Stroke::new(1.2, color));
    if complete {
        theme::paint_icon(
            painter,
            egui::Rect::from_center_size(center, Vec2::splat(14.0)),
            theme::Icon::Check,
            theme::SUCCESS,
        );
    } else {
        painter.text(
            center,
            Align2::CENTER_CENTER,
            index.to_string(),
            FontId::proportional(12.0),
            if next { theme::ACCENT } else { theme::MUTED },
        );
    }
}

fn engine_index_badge(ui: &mut egui::Ui, index: usize, selected: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(24.0), Sense::hover());
    let painter = ui.painter();
    painter.circle_filled(
        rect.center(),
        11.0,
        if selected {
            theme::ACCENT
        } else {
            theme::SURFACE
        },
    );
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        (index + 1).to_string(),
        FontId::proportional(11.5),
        if selected {
            theme::ACCENT_INK
        } else {
            theme::MUTED
        },
    );
}

pub(super) fn setup_label(item: SetupItem, language: overglot_i18n::Language) -> &'static str {
    match item {
        SetupItem::CapturePermission => Key::SetupCapturePermission.text(language),
        SetupItem::Region => Key::SetupRegion.text(language),
        SetupItem::Languages => Key::SetupLanguages.text(language),
        SetupItem::Credential => Key::SetupCredential.text(language),
        SetupItem::Models => Key::SetupModels.text(language),
    }
}

fn setup_help(item: SetupItem, language: overglot_i18n::Language) -> &'static str {
    match item {
        SetupItem::CapturePermission => Key::SetupCapturePermissionHelp.text(language),
        SetupItem::Region => Key::SetupRegionHelp.text(language),
        SetupItem::Languages => Key::SetupLanguagesHelp.text(language),
        SetupItem::Credential => Key::SetupCredentialHelp.text(language),
        SetupItem::Models => Key::SetupModelsHelp.text(language),
    }
}

fn style_label(style: TranslationStyle, language: Language) -> &'static str {
    match style {
        TranslationStyle::Neutral => Key::StyleNeutral.text(language),
        TranslationStyle::Gangster => Key::StyleGangster.text(language),
        TranslationStyle::Fantasy => Key::StyleFantasy.text(language),
        TranslationStyle::SciFi => Key::StyleSciFi.text(language),
        TranslationStyle::Horror => Key::StyleHorror.text(language),
        TranslationStyle::Military => Key::StyleMilitary.text(language),
        TranslationStyle::Historical => Key::StyleHistorical.text(language),
        TranslationStyle::Anime => Key::StyleAnime.text(language),
        TranslationStyle::Comedy => Key::StyleComedy.text(language),
        TranslationStyle::Noir => Key::StyleNoir.text(language),
        TranslationStyle::Western => Key::StyleWestern.text(language),
        TranslationStyle::PostApocalyptic => Key::StylePostApocalyptic.text(language),
        TranslationStyle::Superhero => Key::StyleSuperhero.text(language),
        TranslationStyle::Steampunk => Key::StyleSteampunk.text(language),
    }
}

fn style_description(style: TranslationStyle, language: Language) -> &'static str {
    match style {
        TranslationStyle::Neutral => Key::StyleNeutralHelp.text(language),
        TranslationStyle::Gangster => Key::StyleGangsterHelp.text(language),
        TranslationStyle::Fantasy => Key::StyleFantasyHelp.text(language),
        TranslationStyle::SciFi => Key::StyleSciFiHelp.text(language),
        TranslationStyle::Horror => Key::StyleHorrorHelp.text(language),
        TranslationStyle::Military => Key::StyleMilitaryHelp.text(language),
        TranslationStyle::Historical => Key::StyleHistoricalHelp.text(language),
        TranslationStyle::Anime => Key::StyleAnimeHelp.text(language),
        TranslationStyle::Comedy => Key::StyleComedyHelp.text(language),
        TranslationStyle::Noir => Key::StyleNoirHelp.text(language),
        TranslationStyle::Western => Key::StyleWesternHelp.text(language),
        TranslationStyle::PostApocalyptic => Key::StylePostApocalypticHelp.text(language),
        TranslationStyle::Superhero => Key::StyleSuperheroHelp.text(language),
        TranslationStyle::Steampunk => Key::StyleSteampunkHelp.text(language),
    }
}

fn credential_source_label(source: CredentialSource, language: Language) -> &'static str {
    match source {
        CredentialSource::Environment => Key::CredentialSourceEnvironment.text(language),
        CredentialSource::Config => Key::CredentialSourceConfig.text(language),
    }
}

fn credential_summary(config: &overglot_settings::Config, language: Language) -> String {
    if environment_key().is_some() {
        return Key::CredentialFromEnvironment.text(language).to_owned();
    }
    match resolve_credential(config.translation.openai.api_key.as_ref()) {
        Some(credential) => Key::CredentialStored.format(
            language,
            &[
                ("key", &credential.masked()),
                (
                    "source",
                    credential_source_label(credential.source(), language),
                ),
            ],
        ),
        None if !config.translation.openai.api_key_required => {
            Key::CredentialNotRequiredShort.text(language).to_owned()
        }
        None => Key::CredentialNotSetShort.text(language).to_owned(),
    }
}

fn gigachat_credential_summary(config: &overglot_settings::Config, language: Language) -> String {
    match resolve_gigachat_credential(config.translation.gigachat.auth_key.as_ref()) {
        Some(credential) => Key::CredentialStored.format(
            language,
            &[
                ("key", &credential.masked()),
                (
                    "source",
                    credential_source_label(credential.source(), language),
                ),
            ],
        ),
        None => Key::CredentialNotSetShort.text(language).to_owned(),
    }
}

#[cfg(test)]
mod style_tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_style_has_a_non_empty_label_and_description() {
        for language in [Language::Russian, Language::English] {
            for style in TranslationStyle::ALL {
                assert!(!style_label(style, language).trim().is_empty(), "{style}");
                assert!(
                    !style_description(style, language).trim().is_empty(),
                    "{style}"
                );
            }
        }
    }

    #[test]
    fn style_labels_are_unique() {
        for language in [Language::Russian, Language::English] {
            let labels: HashSet<&str> = TranslationStyle::ALL
                .into_iter()
                .map(|style| style_label(style, language))
                .collect();
            assert_eq!(labels.len(), TranslationStyle::ALL.len());
        }
    }

    #[test]
    fn target_language_labels_cover_the_common_codes() {
        for code in TARGET_LANGUAGES {
            for language in [Language::Russian, Language::English] {
                assert!(
                    target_language_label(code, language).is_some(),
                    "missing label for {code}"
                );
            }
        }
        assert_eq!(
            target_language_label("ru", Language::Russian),
            Some("Русский")
        );
        assert_eq!(
            target_language_label("ru", Language::English),
            Some("Russian")
        );
        assert_eq!(target_language_label("pt", Language::Russian), None);
    }

    #[test]
    fn target_language_picker_text_reflects_known_custom_and_empty_values() {
        assert_eq!(
            target_language_selected_text("ru", false, Language::Russian),
            "Русский (ru)"
        );
        assert_eq!(
            target_language_selected_text("ru", false, Language::English),
            "Russian (ru)"
        );
        assert_eq!(
            target_language_selected_text("pt", false, Language::Russian),
            "pt"
        );
        assert_eq!(
            target_language_selected_text("ru", true, Language::Russian),
            "ru"
        );
        assert_eq!(
            target_language_selected_text("", true, Language::Russian),
            "Другой код…"
        );
        assert_eq!(
            target_language_selected_text("", true, Language::English),
            "Other code…"
        );
    }

    #[test]
    fn target_language_codes_and_labels_are_unique_and_non_empty() {
        let codes: HashSet<&str> = TARGET_LANGUAGES.iter().copied().collect();
        assert_eq!(codes.len(), TARGET_LANGUAGES.len());
        for language in [Language::Russian, Language::English] {
            let labels: HashSet<&str> = TARGET_LANGUAGES
                .iter()
                .filter_map(|code| target_language_label(code, language))
                .collect();
            assert_eq!(labels.len(), TARGET_LANGUAGES.len());
        }
    }
}
