//! Overview, Translation, Capture, Advanced, and Setup pages.

use std::sync::atomic::Ordering;

use eframe::egui::{self, Align, Button, Layout, RichText, Sense, TextEdit, Vec2};
use overglot_core::{
    EngineKind, SourceLanguage, TextRevealMode, TranslationStyle, environment_key,
};
use overglot_settings::{
    CaptureBackendKind, DEFAULT_PROFILE_SLUG, OcrEngineKind, OverlayBackendKind, ProviderPreset,
    SettingsDraft, SetupItem, mask_secret, resolve_credential,
};

use super::{
    SettingsApp, SettingsPage, UiCommand, filter_patterns_text, parse_filter_patterns, theme,
};
use crate::bergamot_ui::{EngineUiState, plan_rows};

const TARGET_LANGUAGES: &[(&str, &str)] = &[
    ("ru", "Русский"),
    ("en", "Английский"),
    ("ja", "Японский"),
    ("de", "Немецкий"),
    ("fr", "Французский"),
    ("es", "Испанский"),
    ("zh", "Китайский"),
    ("ko", "Корейский"),
    ("uk", "Украинский"),
];

fn target_language_label(code: &str) -> Option<&'static str> {
    TARGET_LANGUAGES
        .iter()
        .find_map(|(option, label)| (*option == code).then_some(*label))
}

fn target_language_selected_text(code: &str, custom: bool) -> String {
    match (target_language_label(code), custom) {
        (Some(label), false) => format!("{label} ({code})"),
        _ if code.trim().is_empty() => "Другой код…".to_owned(),
        _ => code.to_owned(),
    }
}

impl SettingsApp {
    pub(super) fn overview_page(&mut self, ui: &mut egui::Ui) {
        let status = self.status_badge();
        let facts = self.setup_facts();
        let remaining = facts.remaining();
        let total = SetupItem::ALL.len();
        let done = total - remaining.len();

        theme::card(ui, |ui| {
            if let Some((status, color)) = &status {
                ui.horizontal(|ui| {
                    theme::status_chip(ui, status, *color);
                });
            }
            ui.add_space(10.0);
            if remaining.is_empty() {
                ui.horizontal(|ui| {
                    theme::status_chip(ui, "Настройка завершена", theme::SUCCESS);
                    ui.label(
                        RichText::new("Перевод запускается автоматически.")
                            .small()
                            .color(theme::MUTED),
                    );
                });
            } else {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Настройка: {done} из {total}"))
                            .strong()
                            .color(theme::TEXT),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if theme::primary_button(ui, "Продолжить настройку").clicked()
                        {
                            self.page = SettingsPage::Setup;
                        }
                    });
                });
                theme::progress_bar(ui, done as f32 / total as f32);
                ui.add_space(4.0);
                let next: Vec<&str> = remaining.iter().map(|item| setup_label(*item)).collect();
                theme::help_text(ui, &format!("Осталось: {}", next.join(", ")));
            }
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(ui, "Быстрые действия", None);
            ui.horizontal_wrapped(|ui| {
                let paused = self.paused.load(Ordering::SeqCst);
                let controls = self.controls_enabled;
                ui.add_enabled_ui(controls, |ui| {
                    if theme::secondary_button(
                        ui,
                        if paused {
                            "Продолжить"
                        } else {
                            "Пауза"
                        },
                    )
                    .clicked()
                    {
                        let _ = self.send(if paused {
                            super::UiCommand::Resume
                        } else {
                            super::UiCommand::Pause
                        });
                    }
                    if theme::secondary_button(ui, "Переподключить захват").clicked()
                    {
                        self.request_capture_with_feedback();
                    }
                });
                if theme::secondary_button(ui, "Выбрать область").clicked() {
                    self.begin_region_selection();
                }
            });
        });

        ui.add_space(12.0);
        let config = self.draft.config();
        let monitor = config
            .capture
            .output
            .as_deref()
            .unwrap_or("Авто")
            .to_owned();
        let region = format!(
            "x {:.2}, y {:.2}, {:.2}x{:.2}",
            config.region.x(),
            config.region.y(),
            config.region.width(),
            config.region.height()
        );
        let languages = format!(
            "{} в {}",
            config.general.source_language.as_str(),
            config.general.target_language
        );
        let models = self.model.state().label().to_owned();
        let credential = credential_summary(config);
        theme::card(ui, |ui| {
            theme::section_title(ui, "Текущая конфигурация", None);
            theme::value_row(ui, "Профиль", self.controller.active_profile_name());
            theme::value_row(ui, "Игровой монитор", monitor);
            theme::value_row(ui, "Область субтитров", region);
            theme::value_row(ui, "Языки", languages);
            theme::value_row(ui, "OCR-модели", models);
            theme::value_row(ui, "DeepSeek", credential);
        });

        if !self.controller.warnings().is_empty() {
            ui.add_space(12.0);
            theme::card(ui, |ui| {
                theme::section_title(ui, "Предупреждения конфигурации", None);
                for warning in self.controller.warnings() {
                    ui.label(RichText::new(warning).small().color(theme::WARNING));
                }
            });
        }
    }

    pub(super) fn translation_page(&mut self, ui: &mut egui::Ui) {
        let mut source = self.draft.config().general.source_language;
        let mut target = self.draft.config().general.target_language.clone();
        let target_error = if self.draft.last_error_field() == Some("target_language") {
            self.draft.last_error_message()
        } else {
            None
        };
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Языки",
                Some(
                    "Исходный язык можно определить автоматически. Языки и информация об игре сохраняются в активном профиле.",
                ),
            );
            if theme::segmented(
                ui,
                &mut source,
                &[
                    (SourceLanguage::Auto, "Авто"),
                    (SourceLanguage::Ja, "Японский"),
                    (SourceLanguage::En, "Английский"),
                ],
            ) {
                self.draft
                    .edit(|config| config.general.source_language = source);
            }
            ui.add_space(10.0);
            let current_target = target.clone();
            let known_label = target_language_label(&target);
            let mut target_custom = self.target_language_custom;
            let custom_mode = target_custom || known_label.is_none();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Целевой язык").color(theme::MUTED));
                let selected_text = target_language_selected_text(&target, custom_mode);
                egui::ComboBox::from_id_salt("target_language")
                    .selected_text(selected_text)
                    .width(240.0)
                    .show_ui(ui, |ui| {
                        for (code, label) in TARGET_LANGUAGES {
                            let selected = !custom_mode && target == *code;
                            if ui
                                .selectable_label(selected, format!("{label} ({code})"))
                                .clicked()
                            {
                                target = (*code).to_owned();
                                target_custom = false;
                            }
                        }
                        ui.separator();
                        if ui.selectable_label(custom_mode, "Другой код…").clicked() {
                            target_custom = true;
                        }
                    });
            });
            if custom_mode {
                ui.add(
                    TextEdit::singleline(&mut target)
                        .desired_width(260.0)
                        .hint_text("код языка, например pt"),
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
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if theme::secondary_button(ui, "Подтвердить языковую пару").clicked()
                {
                    self.confirm_languages();
                }
                if !self.draft.config().setup.languages_confirmed {
                    theme::status_chip(ui, "Не подтверждено", theme::WARNING);
                } else {
                    theme::status_chip(ui, "Подтверждено", theme::SUCCESS);
                }
            });
            ui.add_space(10.0);
            self.draft.edit_if_changed(|config| {
                let mut changed = false;
                changed |= theme::slider_row(
                    ui,
                    "Предыдущих строк контекста",
                    &mut config.translation.openai.context_lines,
                    0..=10,
                    "",
                );
                changed |= theme::slider_row(
                    ui,
                    "Минимум символов контекста",
                    &mut config.translation.openai.min_context_chars,
                    0..=1000,
                    "",
                );
                changed
            });
        });

        ui.add_space(12.0);
        let current_style = self.draft.config().general.translation_style;
        let mut style = current_style;
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Стиль перевода",
                Some(
                    "Меняет только тон и лексику перевода, а не смысл, имена или язык. Сохраняется в активном профиле.",
                ),
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new("Стиль").color(theme::MUTED));
                egui::ComboBox::from_id_salt("translation_style")
                    .selected_text(style_label(style))
                    .width(280.0)
                    .show_ui(ui, |ui| {
                        for option in TranslationStyle::ALL {
                            ui.selectable_value(&mut style, option, style_label(option));
                        }
                    });
            });
            theme::help_text(ui, style_description(style));
            theme::help_text(
                ui,
                "Стиль применяется к следующим переводам без перезапуска. Смена стиля не очищает кэш. «Нейтральный» — обычная литературная локализация.",
            );
        });
        if style != current_style {
            self.draft
                .edit(|config| config.general.translation_style = style);
        }

        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            let mut changed = false;
            theme::section_title(
                ui,
                "Информация об игре",
                Some(
                    "Имена персонажей, термины и глоссарий. Передаётся в каждом запросе и сохраняется в активном профиле.",
                ),
            );
            changed |= ui
                .add(
                    TextEdit::multiline(&mut config.general.game_notes)
                        .desired_rows(4)
                        .desired_width(f32::INFINITY)
                        .hint_text("Имена, термины, особенности перевода…"),
                )
                .changed();
            changed
        });

        ui.add_space(12.0);
        self.engine_chain_card(ui);
        self.inline_error(ui, "translation.engines");

        ui.add_space(12.0);
        self.engine_panel_selector(ui);
        match self.translation_panel {
            EngineKind::OpenAi => self.openai_engine_panel(ui),
            EngineKind::Ollama => self.ollama_engine_panel(ui),
            EngineKind::Deepl => self.deepl_engine_panel(ui),
            EngineKind::Google => self.google_engine_panel(ui),
            EngineKind::Bergamot => self.bergamot_engine_panel(ui),
        }
    }

    /// The fallback-chain editor: which engines are enabled, their order, and
    /// which is primary. The default configuration holds one engine.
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
                "Движки перевода",
                Some(
                    "Первый движок — основной. Если строка не переводится основным, она повторяется на следующем движке в этом порядке.",
                ),
            );
            for (index, kind) in chain.iter().enumerate() {
                ui.horizontal_wrapped(|ui| {
                    if index == 0 {
                        theme::status_chip(ui, "Основной", theme::ACCENT);
                    } else {
                        theme::status_chip(ui, &format!("Запасной {}", index), theme::MUTED);
                    }
                    ui.label(
                        RichText::new(kind.display_name())
                            .strong()
                            .color(theme::TEXT),
                    );
                    ui.add_enabled_ui(index > 0, |ui| {
                        if theme::ghost_button(ui, "Выше")
                            .on_hover_text("Переместить движок выше")
                            .clicked()
                        {
                            moves.push((*kind, true));
                        }
                    });
                    ui.add_enabled_ui(index + 1 < chain.len(), |ui| {
                        if theme::ghost_button(ui, "Ниже")
                            .on_hover_text("Переместить движок ниже")
                            .clicked()
                        {
                            moves.push((*kind, false));
                        }
                    });
                    if index > 0 && theme::secondary_button(ui, "Сделать основным").clicked()
                    {
                        make_primary = Some(*kind);
                    }
                    if theme::secondary_button(ui, "Настроить").clicked() {
                        configure = Some(*kind);
                    }
                    let can_disable = chain.len() > 1;
                    if ui
                        .add_enabled(can_disable, Button::new("Отключить"))
                        .clicked()
                    {
                        disable = Some(*kind);
                    }
                });
            }
            ui.add_space(8.0);
            let available: Vec<EngineKind> = EngineKind::ALL
                .into_iter()
                .filter(|kind| !chain.contains(kind))
                .collect();
            if !available.is_empty() {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Включить:").color(theme::MUTED));
                    for kind in available {
                        if theme::secondary_button(ui, kind.display_name()).clicked() {
                            enable = Some(kind);
                        }
                    }
                });
            } else {
                theme::help_text(ui, "Все движки уже включены.");
            }
            theme::help_text(
                ui,
                "Все попытки для одной строки укладываются в общий таймаут перевода. Чем длиннее цепочка, тем больший таймаут ей нужен (см. «Дополнительно»).",
            );
        });

        if let Some(kind) = enable {
            let chain = overglot_settings::chain_enable(&chain, kind);
            self.draft.edit(|config| config.translation.engines = chain);
            self.translation_panel = kind;
            self.sync_bergamot_pair();
        }
        if let Some(kind) = disable {
            let chain = overglot_settings::chain_disable(&chain, kind);
            self.draft
                .edit(|config| config.translation.engines = chain.clone());
            if self.translation_panel == kind
                && let Some(first) = chain.first()
            {
                self.translation_panel = *first;
            }
        }
        if let Some(kind) = make_primary {
            let chain = overglot_settings::chain_make_primary(&chain, kind);
            self.draft.edit(|config| config.translation.engines = chain);
            self.translation_panel = kind;
        }
        for (kind, up) in moves {
            let chain = overglot_settings::chain_move(&chain, kind, up);
            self.draft.edit(|config| config.translation.engines = chain);
        }
        if let Some(kind) = configure {
            self.translation_panel = kind;
        }
    }

    /// Switches which engine's settings panel is shown.
    fn engine_panel_selector(&mut self, ui: &mut egui::Ui) {
        let chain = self.draft.config().translation.engines.clone();
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Настройки:").color(theme::MUTED));
            for kind in chain {
                let selected = self.translation_panel == kind;
                let label = if selected {
                    RichText::new(kind.display_name())
                        .strong()
                        .color(theme::TEXT)
                } else {
                    RichText::new(kind.display_name()).color(theme::MUTED)
                };
                if ui
                    .add(
                        Button::new(label)
                            .fill(if selected {
                                theme::SURFACE
                            } else {
                                egui::Color32::TRANSPARENT
                            })
                            .stroke(egui::Stroke::new(
                                1.0,
                                if selected {
                                    theme::ACCENT
                                } else {
                                    theme::BORDER
                                },
                            ))
                            .corner_radius(egui::CornerRadius::same(6)),
                    )
                    .clicked()
                {
                    self.translation_panel = kind;
                }
            }
        });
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
            format!(
                "Сохранённый ключ: {} ({})",
                resolved.masked(),
                resolved.source().label()
            )
        });
        let environment = environment.map(|value| mask_secret(value.trim()).to_owned());
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "OpenAI-совместимый движок",
                Some("Любой сервер с OpenAI-совместимым /chat/completions."),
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
                if theme::secondary_button(ui, "Generic").clicked() {
                    self.draft.edit(|config| {
                        config.translation.openai.preset = ProviderPreset::Generic;
                        config.translation.openai.api_key_required = true;
                    });
                }
                if theme::secondary_button(ui, "Local").clicked() {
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
                        ProviderPreset::DeepSeek => "DeepSeek preset",
                        ProviderPreset::Generic => "Generic endpoint",
                    },
                    theme::MUTED,
                );
            });
            ui.add_space(10.0);
            ui.label(RichText::new("Base URL").color(theme::MUTED));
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
            ui.label(RichText::new("Модель").color(theme::MUTED));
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
                if ui.checkbox(&mut stream, "Стриминг ответа").changed() {
                    self.draft.edit(|config| {
                        config.translation.openai.stream = stream;
                    });
                }
                if ui
                    .checkbox(&mut api_key_required, "Требуется API-ключ")
                    .changed()
                {
                    self.draft.edit(|config| {
                        config.translation.openai.api_key_required = api_key_required;
                    });
                }
            });
            ui.add_space(8.0);
            ui.label(RichText::new("Дополнительные поля (JSON)").color(theme::MUTED));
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
                "Ключ API",
                Some(
                    "Ключ хранится только в конфиге с правами владельца и никогда не показывается целиком.",
                ),
            );
            if let Some(value) = &environment {
                ui.label(
                    RichText::new(format!("Переменная окружения: {value} (имеет приоритет)"))
                        .small()
                        .color(theme::SUCCESS),
                );
            } else if let Some(stored) = &stored {
                ui.label(RichText::new(stored).small().color(theme::SUCCESS));
            } else if !provider.api_key_required {
                ui.label(
                    RichText::new("Ключ не требуется для этого endpoint.")
                        .small()
                        .color(theme::SUCCESS),
                );
            } else {
                ui.label(RichText::new("Ключ не задан").small().color(theme::WARNING));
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
                    .add_enabled(can_save, Button::new("Сохранить ключ"))
                    .clicked()
                {
                    let key = self.api_key_input.trim().to_owned();
                    self.draft
                        .edit(|config| config.translation.openai.api_key = Some(key.into()));
                    if self.draft.save(&mut self.controller) {
                        self.api_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some("Ключ сохранён".into());
                    }
                }
                if ui.button("Удалить сохранённый ключ").clicked() {
                    self.draft
                        .edit(|config| config.translation.openai.api_key = None);
                    if self.draft.save(&mut self.controller) {
                        self.api_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some("Сохранённый ключ удалён".into());
                    }
                }
            });
            theme::help_text(
                ui,
                "Полный ключ никогда не отображается, не пишется в лог и не попадает в диагностику.",
            );
        });
    }

    fn ollama_engine_panel(&mut self, ui: &mut egui::Ui) {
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
                "Локальный Ollama",
                Some(
                    "Ollama использует те же подсказки, что и OpenAI-движок: контекст, заметки, стиль и защита от подмены инструкций.",
                ),
            );
            ui.label(RichText::new("Адрес сервера").color(theme::MUTED));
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
            ui.label(RichText::new("Модель").color(theme::MUTED));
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
            if ui.checkbox(&mut stream, "Стриминг ответа").changed() {
                self.draft.edit(|config| {
                    config.translation.ollama.stream = stream;
                });
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                if theme::secondary_button(ui, "Проверить сервер").clicked() {
                    probe_now = true;
                }
                match &probe {
                    Some(Ok(())) => {
                        theme::status_chip(ui, "Сервер доступен", theme::SUCCESS);
                    }
                    Some(Err(error)) => {
                        theme::status_chip(ui, "Сервер недоступен", theme::ERROR);
                        ui.label(RichText::new(error).small().color(theme::ERROR));
                    }
                    None => {
                        theme::status_chip(ui, "Не проверен", theme::MUTED);
                    }
                }
            });
            theme::help_text(
                ui,
                "Ollama не требует ключа. Недоступный сервер — обычная ошибка движка: строка переходит к следующему движку цепочки.",
            );
        });
        if probe_now {
            let host = self.draft.config().translation.ollama.host.clone();
            self.ollama_probe = Some(
                match super::super::runtime::engines::probe_ollama_host(
                    &host,
                    std::time::Duration::from_millis(1500),
                ) {
                    super::super::runtime::engines::EngineHealth::Reachable => Ok(()),
                    super::super::runtime::engines::EngineHealth::Unreachable(reason) => {
                        Err(reason)
                    }
                    super::super::runtime::engines::EngineHealth::Unknown => Ok(()),
                },
            );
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
                "DeepL",
                Some(
                    "DeepL переводит распознанный текст как есть: без контекста, заметок и стиля. Ключ с суффиксом :fx использует бесплатный сервер.",
                ),
            );
            if let Some(stored) = &stored {
                ui.label(
                    RichText::new(format!("Сохранённый ключ: {stored}"))
                        .small()
                        .color(theme::SUCCESS),
                );
            } else {
                ui.label(
                    RichText::new("Ключ не задан — движок отключён")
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
                    .add_enabled(can_save, Button::new("Сохранить ключ"))
                    .clicked()
                {
                    let key = self.deepl_key_input.trim().to_owned();
                    self.draft
                        .edit(|config| config.translation.deepl.api_key = Some(key.into()));
                    if self.draft.save(&mut self.controller) {
                        self.deepl_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some("Ключ DeepL сохранён".into());
                    }
                }
                if stored.is_some() && ui.button("Удалить ключ").clicked() {
                    self.draft
                        .edit(|config| config.translation.deepl.api_key = None);
                    if self.draft.save(&mut self.controller) {
                        self.deepl_key_input.clear();
                        let _ = self.send(super::UiCommand::SettingsChanged);
                        self.status = Some("Ключ DeepL удалён".into());
                    }
                }
            });
            if let Some(error) = &key_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            theme::help_text(
                ui,
                "Без ключа движок сообщает об ошибке, а строка переходит к следующему движку. Ключ хранится как секрет и редактируется в логах и диагностике.",
            );
        });
    }

    fn google_engine_panel(&mut self, ui: &mut egui::Ui) {
        theme::card(ui, |ui| {
            theme::section_title(ui, "Google Translate", None);
            ui.label(
                RichText::new("Ключ не требуется — движок работает сразу.").color(theme::TEXT),
            );
            theme::help_text(
                ui,
                "Google переводит распознанный текст как есть: без контекста, заметок и стиля. Это публичный веб-сервис: он может ограничивать частоту запросов, и такая ошибка считается обычным сбоем движка с переходом к следующему.",
            );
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
        let label = self.bergamot.state().label();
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
        let engine_label = self.engine.state().label();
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
                "Bergamot (офлайн)",
                Some(
                    "Локальный перевод без сети. Модели скачиваются пакетами для языковой пары; во время перевода текст не покидает компьютер.",
                ),
            );
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("Пара").color(theme::MUTED));
                egui::ComboBox::from_id_salt("bergamot_source")
                    .selected_text(if source == "ja" {
                        "Японский"
                    } else {
                        "Английский"
                    })
                    .width(180.0)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut source, "ja".into(), "Японский");
                        ui.selectable_value(&mut source, "en".into(), "Английский");
                    });
                ui.label(RichText::new(format!("Цель: {target}")).color(theme::MUTED));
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
                        &format!("Пакет {}", row.pair),
                        format!("{} · {}", row.package, row.status_label()),
                    );
                }
            }
            if !registered {
                ui.label(
                    RichText::new(
                        "Для этой пары пока не опубликован пакет модели. Bergamot недоступен; оставьте запасной движок в цепочке.",
                    )
                    .small()
                    .color(theme::WARNING),
                );
            }
            theme::value_row(ui, "Расположение", &location);
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(can_download, Button::new("Скачать / восстановить"))
                    .clicked()
                {
                    download = true;
                }
                if ui
                    .add_enabled(can_remove, Button::new("Удалить пакет"))
                    .clicked()
                {
                    remove = true;
                }
                if ui.button("Обновить").clicked() {
                    refresh = true;
                }
            });
            theme::help_text(
                ui,
                "Пакет проверяется по контрольной сумме; повреждённый файл заменяется при «Скачать / восстановить». Готовность применяется без перезапуска.",
            );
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
                        Button::new("Скачать движок"),
                    )
                    .clicked()
                {
                    engine_download = true;
                }
            });
            theme::value_row(ui, "Бинарник", &bin_path);
            if !engine_installed {
                theme::help_text(
                    ui,
                    "Бинарник скачивается по кнопке и проверяется по SHA-256; в дистрибутив он не входит. Можно также задать OVERGLOT_BERGAMOT_ENGINE.",
                );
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
        let granted = self.capture_granted.load(Ordering::SeqCst);
        let renewal = self.grant_renewal_pending;
        let (permission_label, permission_help) = super::capture_permission_state(granted, renewal);
        let runtime = self.runtime_status_text();
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Разрешение на захват",
                Some("KDE показывает системный диалог один раз; токен восстановления сохраняется."),
            );
            if granted {
                theme::status_chip(ui, permission_label, theme::SUCCESS);
            } else {
                theme::status_chip(ui, permission_label, theme::WARNING);
            }
            theme::help_text(ui, permission_help);
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(self.controls_enabled, |ui| {
                    if theme::secondary_button(
                        ui,
                        if runtime.starts_with("Error") {
                            "Переподключить захват"
                        } else {
                            "Запросить захват"
                        },
                    )
                    .clicked()
                    {
                        self.request_capture_with_feedback();
                    }
                });
                if runtime.starts_with("Error") {
                    ui.label(RichText::new(runtime).small().color(theme::ERROR));
                }
            });
        });

        ui.add_space(12.0);
        let saved = self.draft.config().region;
        let confirmed = self.draft.config().setup.region_confirmed;
        let previous_output = self.draft.config().capture.output.clone();
        let mut selected_output = self.draft.config().capture.output.clone();
        let output_names: Vec<String> = self
            .outputs
            .iter()
            .map(|output| output.name().to_owned())
            .collect();
        let picker_active = self.picker_active();
        let picker_status = self.picker_status();
        let picker_error = self.picker_message_is_error();
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Область субтитров",
                Some(
                    "Область хранится в долях монитора и переживает смену разрешения. Сохраняется в активном профиле.",
                ),
            );
            theme::value_row(
                ui,
                "Сохранённая область",
                format!(
                    "x {:.3}, y {:.3}, {:.3}x{:.3}",
                    saved.x(),
                    saved.y(),
                    saved.width(),
                    saved.height()
                ),
            );
            if confirmed {
                theme::status_chip(ui, "Область подтверждена", theme::SUCCESS);
            } else {
                theme::status_chip(ui, "Область не подтверждена", theme::WARNING);
            }
            ui.add_space(8.0);
            if !output_names.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Игровой монитор").color(theme::MUTED));
                    egui::ComboBox::from_id_salt("capture_output")
                        .selected_text(selected_output.as_deref().unwrap_or("Авто"))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut selected_output, None, "Авто");
                            for name in &output_names {
                                ui.selectable_value(&mut selected_output, Some(name.clone()), name);
                            }
                        });
                });
                if selected_output != self.draft.config().capture.output {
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
                            self.status =
                                Some("Игровой монитор сохранён; нужно новое разрешение".into());
                        } else {
                            self.status = Some("Игровой монитор сохранён".into());
                        }
                        let _ = self.send(super::UiCommand::SettingsChanged);
                    }
                }
            }
            ui.add_space(6.0);
            let label = if picker_active {
                "Идёт выбор на экране…"
            } else {
                "Выбрать на экране…"
            };
            if ui.add_enabled(!picker_active, Button::new(label)).clicked() {
                self.begin_region_selection();
            }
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
            theme::help_text(
                ui,
                "Enter или двойной клик подтверждает; Esc или правый клик отменяет. Захват для выбора не обязателен.",
            );
        });

        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            let mut changed = false;
            theme::section_title(ui, "Частота захвата", None);
            changed |=
                theme::slider_row(ui, "Кадров в секунду", &mut config.capture.fps, 1..=10, "");
            changed
        });

        self.inline_error(ui, "capture.");
        ui.add_space(12.0);
        let model_label = self.model.state().label().to_owned();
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
                "OCR-модели",
                Some("PP-OCRv6 распознаёт японский и английский текст локально."),
            );
            ui.label(RichText::new(model_label).color(theme::TEXT));
            if let Some(progress) = model_progress {
                theme::progress_bar(ui, progress);
            }
            if let Some(error) = &model_error {
                ui.label(RichText::new(error).small().color(theme::ERROR));
            }
            if let Some(location) = &location {
                theme::value_row(ui, "Расположение", location);
            }
            ui.horizontal_wrapped(|ui| {
                if ui
                    .add_enabled(can_download, Button::new("Скачать / восстановить"))
                    .clicked()
                {
                    self.start_download();
                }
                if ui
                    .add_enabled(can_remove, Button::new("Удалить модели"))
                    .clicked()
                {
                    self.remove_models();
                }
                if ui.button("Обновить").clicked() {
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
                "Бэкенды",
                Some("Оставьте «auto», если нет причины выбирать вручную."),
            );
            ui.horizontal(|ui| {
                ui.label(RichText::new("Захват").color(theme::MUTED));
                egui::ComboBox::from_id_salt("capture_backend")
                    .selected_text(match capture_backend {
                        CaptureBackendKind::Auto => "auto",
                        CaptureBackendKind::Portal => "portal",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut capture_backend, CaptureBackendKind::Auto, "auto");
                        ui.selectable_value(
                            &mut capture_backend,
                            CaptureBackendKind::Portal,
                            "portal",
                        );
                    });
            });
            ui.horizontal(|ui| {
                ui.label(RichText::new("Оверлей").color(theme::MUTED));
                egui::ComboBox::from_id_salt("overlay_backend")
                    .selected_text(match overlay_backend {
                        OverlayBackendKind::Auto => "auto",
                        OverlayBackendKind::LayerShell => "layer-shell",
                    })
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut overlay_backend, OverlayBackendKind::Auto, "auto");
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
        });

        self.inline_error(ui, "capture.backend");
        self.inline_error(ui, "overlay.backend");
        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            let mut changed = false;
            theme::section_title(ui, "Пайплайн", None);
            changed |= theme::slider_row(
                ui,
                "Задержка стабилизации для печатающегося текста, мс",
                &mut config.pipeline.settle_ms,
                0..=10_000,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Задержка при дописывании, мс",
                &mut config.pipeline.growth_settle_ms,
                0..=10_000,
                "",
            );
            theme::help_text(
                ui,
                "Действуют для профилей с режимом «Печатается». 0 — подтверждать на ближайшем тике.",
            );
            if config.dialogue.text_reveal == TextRevealMode::Instant {
                theme::help_text(
                    ui,
                    "В активном профиле выбран режим «Сразу» — эти задержки к нему не применяются.",
                );
            }
            changed |= theme::slider_row(
                ui,
                "Схожесть строк",
                &mut config.pipeline.similarity,
                0.0..=1.0,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Linger, мс",
                &mut config.pipeline.linger_ms,
                0..=60_000,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Минимум символов распознанного текста",
                &mut config.pipeline.min_text_chars,
                0..=100,
                "",
            );
            theme::help_text(
                ui,
                "Большие значения фильтруют шум OCR, но могут скрыть короткие реплики.",
            );
            changed |= theme::slider_row(
                ui,
                "Максимум ожидающих строк",
                &mut config.dialogue.max_pending_lines,
                1..=64,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Одновременных запросов",
                &mut config.translation.max_in_flight,
                1..=5,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Таймаут перевода, мс",
                &mut config.translation.openai.timeout_ms,
                500..=60_000,
                "",
            );
            changed
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Фильтры OCR",
                Some(
                    "Регулярные выражения удаляют мусор из распознанного текста до перевода. Настройка сохраняется в активном профиле.",
                ),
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
                if patterns != self.draft.config().pipeline.filter_patterns {
                    self.draft
                        .edit(|config| config.pipeline.filter_patterns = patterns);
                }
            }
            theme::help_text(
                ui,
                "По одному выражению на строку. Синтаксис Rust regex; регистр учитывается, если не указать (?i). Совпавшие фрагменты вырезаются, остальной текст переводится. Пустые строки игнорируются; до 64 выражений по 512 символов.",
            );
            theme::help_text(
                ui,
                r"Пример: (?i)\b[A-Z]{2}\s?\d{4}\b удаляет номера вида LC 5241. Слишком широкое выражение может удалить часть реплики.",
            );
        });
        self.inline_error(ui, "pipeline.filter_patterns");

        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            let mut changed = false;
            theme::section_title(
                ui,
                "Простой при статичном содержимом",
                Some("Глобальные пороги режима, который включается в профиле."),
            );
            changed |= theme::slider_row(
                ui,
                "Порог входа в простой",
                &mut config.pipeline.idle_enter_threshold,
                0.0..=1.0,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Порог выхода из простоя",
                &mut config.pipeline.idle_unlock_threshold,
                0.0..=1.0,
                "",
            );
            theme::help_text(
                ui,
                "Выход срабатывает, только когда изменение превысило порог выхода и прошло минимальное время простоя. Значения между порогами не меняют состояние.",
            );
            changed |= theme::slider_row(
                ui,
                "Сходство текста для простоя",
                &mut config.pipeline.idle_text_similarity,
                0.0..=1.0,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Проходов OCR подряд",
                &mut config.pipeline.idle_passes,
                1..=10,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Минимальное время простоя",
                &mut config.pipeline.idle_min_ms,
                0..=60_000,
                " мс",
            );
            changed |= theme::slider_row(
                ui,
                "Интервал выборки в простое",
                &mut config.pipeline.idle_sample_ms,
                200..=10_000,
                " мс",
            );
            changed |= theme::slider_row(
                ui,
                "Интервал глубокой выборки",
                &mut config.pipeline.idle_deep_sample_ms,
                500..=30_000,
                " мс",
            );
            changed |= theme::slider_row(
                ui,
                "Длина быстрой серии",
                &mut config.pipeline.idle_burst_samples,
                1..=64,
                "",
            );
            theme::help_text(
                ui,
                "Более высокий порог выхода и большее минимальное время делают выход из простоя сложнее; интервалы определяют, как быстро выборка замедляется и восстанавливается. После долгой паузы включается короткая серия на активном интервале, чтобы не пропустить начало новой реплики.",
            );
            changed
        });

        self.inline_error(ui, "pipeline.");
        self.inline_error(ui, "dialogue.");
        self.inline_error(ui, "translation.");
        ui.add_space(12.0);
        self.draft.edit_if_changed(|config| {
            let mut changed = false;
            theme::section_title(ui, "OCR", None);
            theme::value_row(
                ui,
                "Движок",
                match config.ocr.engine {
                    OcrEngineKind::PpocrV6 => "PP-OCRv6",
                },
            );
            changed |= theme::slider_row(
                ui,
                "Порог уверенности",
                &mut config.ocr.confidence,
                0.0..=1.0,
                "",
            );
            changed |= theme::slider_row(
                ui,
                "Минимум символов в OCR",
                &mut config.ocr.min_chars,
                1..=100,
                "",
            );
            changed |= theme::slider_row(ui, "Потоки OCR", &mut config.ocr.threads, 1..=16, "");
            changed
        });

        self.inline_error(ui, "ocr.");
        ui.add_space(12.0);
        let path = self.controller.path().display().to_string();
        let warnings = self.controller.warnings().to_vec();
        let runtime = self.runtime_status_text();
        theme::card(ui, |ui| {
            theme::section_title(ui, "Диагностика", None);
            theme::value_row(ui, "Файл конфигурации", path);
            if theme::ghost_button(ui, "Открыть папку конфигурации").clicked()
                && let Some(dir) = self.controller.path().parent()
            {
                let _ = std::process::Command::new("xdg-open").arg(dir).spawn();
            }
            if !warnings.is_empty() {
                ui.add_space(8.0);
                ui.label(
                    RichText::new("Предупреждения")
                        .strong()
                        .color(theme::WARNING),
                );
                for warning in warnings {
                    ui.label(RichText::new(warning).small().color(theme::WARNING));
                }
            }
            if runtime.starts_with("Error") {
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

        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Активный профиль",
                Some("Регион, языки и информация об игре применяются к выбранной игре."),
            );
            theme::value_row(ui, "Название", &active_name);
            theme::value_row(ui, "Идентификатор", &active_slug);
            let setup_label = if setup.region_confirmed && setup.languages_confirmed {
                "Готов"
            } else {
                "Регион или языки не подтверждены"
            };
            theme::value_row(ui, "Настройка", setup_label);
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Простой при статичном содержимом",
                Some("Настройка сохраняется в активном профиле."),
            );
            self.draft.edit_if_changed(|config| {
                let mut idle = config.dialogue.static_content_idle;
                if ui
                    .checkbox(&mut idle, "Пауза распознавания при статичных субтитрах")
                    .changed()
                {
                    config.dialogue.static_content_idle = idle;
                    true
                } else {
                    false
                }
            });
            theme::help_text(
                ui,
                "Пока текст в субтитрах остаётся прежним, распознавание и перевод приостанавливаются, а панель показывает последний перевод: статичные меню и катсцены перестают нагружать процессор.",
            );
        });
        self.inline_error(ui, "dialogue.static_content_idle");

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Все профили",
                Some("Новый профиль начинает с глобальных значений и требует подтверждения."),
            );
            for summary in &summaries {
                ui.horizontal(|ui| {
                    theme::profile_marker(ui, summary.active);
                    ui.label(RichText::new(&summary.name).strong().color(theme::TEXT));
                    ui.label(
                        RichText::new(format!("({})", summary.slug))
                            .small()
                            .color(theme::MUTED),
                    );
                    if !summary.valid {
                        ui.label(RichText::new("ошибка файла").small().color(theme::ERROR));
                    } else if !summary.setup_complete {
                        ui.label(
                            RichText::new("настройка не завершена")
                                .small()
                                .color(theme::WARNING),
                        );
                    }
                    if !summary.active
                        && summary.valid
                        && theme::secondary_button(ui, "Выбрать").clicked()
                    {
                        self.select_profile_from_ui(&summary.slug);
                    }
                });
            }
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Переименовать активный профиль",
                Some("Идентификатор профиля не меняется."),
            );
            ui.add(
                TextEdit::singleline(&mut self.profile_rename_input)
                    .desired_width(320.0)
                    .hint_text("Название профиля"),
            );
            if theme::secondary_button(ui, "Переименовать").clicked() {
                self.rename_active_profile_from_ui();
            }
        });

        ui.add_space(12.0);
        theme::card(ui, |ui| {
            theme::section_title(
                ui,
                "Новый профиль",
                Some("Создать пустой профиль или копию активного."),
            );
            ui.add(
                TextEdit::singleline(&mut self.profile_name_input)
                    .desired_width(320.0)
                    .hint_text("Название игры"),
            );
            ui.horizontal(|ui| {
                if theme::primary_button(ui, "Создать").clicked() {
                    self.create_profile_from_ui();
                }
                if theme::secondary_button(ui, "Дублировать активный").clicked()
                {
                    self.duplicate_active_profile_from_ui();
                }
            });
        });

        if active_slug != DEFAULT_PROFILE_SLUG {
            ui.add_space(12.0);
            if theme::secondary_button(ui, "Удалить активный профиль…").clicked()
            {
                self.profile_delete = Some(active_slug.clone());
            }
        }
        if let Some(slug) = self.profile_delete.clone() {
            let name = summaries
                .iter()
                .find(|summary| summary.slug == slug)
                .map(|summary| summary.name.clone())
                .unwrap_or_else(|| slug.clone());
            theme::card(ui, |ui| {
                theme::section_title(
                    ui,
                    "Удалить профиль?",
                    Some("Это действие нельзя отменить."),
                );
                ui.horizontal(|ui| {
                    if theme::primary_button(ui, "Удалить").clicked() {
                        self.delete_profile_from_ui(&slug);
                    }
                    if theme::secondary_button(ui, "Отмена").clicked() {
                        self.profile_delete = None;
                    }
                });
                theme::help_text(ui, &format!("Профиль «{name}» будет удалён."));
            });
        }

        if let Some(error) = &self.profile_error {
            ui.add_space(8.0);
            theme::banner(ui, error, theme::ERROR);
            if self.controller.active_profile_slug() != self.draft.profile_slug()
                && theme::secondary_button(ui, "Перезагрузить настройки").clicked()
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
            self.profile_error = Some(
                "Исправьте настройки перед сменой профиля. Если профиль изменился извне, перезагрузите окно."
                    .into(),
            );
            false
        }
    }

    fn after_profile_change(&mut self, message: &str) {
        self.draft = SettingsDraft::new(self.controller.config());
        self.filter_patterns_input =
            filter_patterns_text(&self.draft.config().pipeline.filter_patterns);
        self.target_language_custom = false;
        self.profile_rename_input = self.controller.active_profile_name().to_owned();
        self.profile_name_input.clear();
        self.profile_delete = None;
        self.profile_error = None;
        self.profile_notice = Some(message.to_owned());
        self.status = Some(message.to_owned());
        let _ = self.send(UiCommand::SettingsChanged);
    }

    fn select_profile_from_ui(&mut self, slug: &str) {
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.select_profile(slug) {
            Ok(()) => {
                let name = self.controller.active_profile_name().to_owned();
                self.after_profile_change(&format!("Профиль выбран: {name}"));
            }
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn create_profile_from_ui(&mut self) {
        let name = self.profile_name_input.trim().to_owned();
        if name.is_empty() {
            self.profile_error = Some("Введите название профиля".into());
            return;
        }
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.create_profile(&name) {
            Ok(_) => self.after_profile_change(&format!("Профиль создан: {name}")),
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn duplicate_active_profile_from_ui(&mut self) {
        let name = self.profile_name_input.trim().to_owned();
        if name.is_empty() {
            self.profile_error = Some("Введите название профиля".into());
            return;
        }
        let source = self.controller.active_profile_slug().to_owned();
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.duplicate_profile(&source, &name) {
            Ok(_) => self.after_profile_change(&format!("Профиль создан: {name}")),
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn rename_active_profile_from_ui(&mut self) {
        let slug = self.controller.active_profile_slug().to_owned();
        let name = self.profile_rename_input.trim().to_owned();
        if name.is_empty() {
            self.profile_error = Some("Введите название профиля".into());
            return;
        }
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.rename_profile(&slug, &name) {
            Ok(()) => self.after_profile_change(&format!("Профиль переименован: {name}")),
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn delete_profile_from_ui(&mut self, slug: &str) {
        if slug == DEFAULT_PROFILE_SLUG {
            self.profile_error = Some("Профиль default нельзя удалить".into());
            return;
        }
        if !self.save_draft_before_profile_action() {
            return;
        }
        match self.controller.delete_profile(slug) {
            Ok(()) => self.after_profile_change("Профиль удалён; активен default"),
            Err(error) => self.profile_error = Some(error.to_string()),
        }
    }

    fn reload_after_external_profile_change(&mut self) {
        self.controller.reload();
        self.draft = SettingsDraft::new(self.controller.config());
        self.filter_patterns_input =
            filter_patterns_text(&self.draft.config().pipeline.filter_patterns);
        self.target_language_custom = false;
        self.profile_rename_input = self.controller.active_profile_name().to_owned();
        self.profile_delete = None;
        self.profile_error = None;
        self.profile_notice = Some("Настройки перезагружены".into());
        let _ = self.send(UiCommand::SettingsChanged);
    }

    pub(super) fn setup_page(&mut self, ui: &mut egui::Ui) {
        let facts = self.setup_facts();
        let remaining = facts.remaining();
        let total = SetupItem::ALL.len();
        let done = total - remaining.len();
        theme::card(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(format!("Выполнено {done} из {total}"))
                        .strong()
                        .color(theme::TEXT),
                );
                if remaining.is_empty() {
                    theme::status_chip(ui, "Готово", theme::SUCCESS);
                }
            });
            theme::progress_bar(ui, done as f32 / total as f32);
            theme::help_text(
                ui,
                "Перевод запустится автоматически, когда все шаги будут выполнены.",
            );
        });

        theme::help_text(
            ui,
            "Регион и языковая пара сохраняются в активном профиле; ключ и OCR-модели общие для всех профилей.",
        );

        ui.add_space(12.0);
        for item in SetupItem::ALL {
            let complete = !remaining.contains(&item);
            theme::card(ui, |ui| {
                ui.horizontal_top(|ui| {
                    setup_status_mark(ui, complete);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(setup_label(item)).strong().color(theme::TEXT));
                        theme::help_text(ui, setup_help(item));
                        ui.add_space(6.0);
                        self.setup_action(ui, item, complete);
                    });
                });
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
                    theme::progress_bar(ui, progress);
                }
            });
            ui.add_space(8.0);
        }
    }

    fn setup_action(&mut self, ui: &mut egui::Ui, item: SetupItem, complete: bool) {
        match item {
            SetupItem::CapturePermission => {
                let runtime = self.runtime_status_text();
                let label = if runtime.starts_with("Error") {
                    "Переподключить"
                } else if complete {
                    "Запросить снова"
                } else if self.grant_renewal_pending {
                    "Выдать доступ заново"
                } else {
                    "Запросить захват"
                };
                if ui
                    .add_enabled(self.controls_enabled, Button::new(label))
                    .clicked()
                {
                    self.request_capture_with_feedback();
                }
            }
            SetupItem::Region => {
                let active = self.picker_active();
                let label = if active {
                    "Идёт выбор…"
                } else {
                    "Выбрать на экране…"
                };
                if ui.add_enabled(!active, Button::new(label)).clicked() {
                    self.begin_region_selection();
                }
            }
            SetupItem::Languages => {
                if ui.button("Подтвердить языки").clicked() {
                    self.confirm_languages();
                }
                if ui.button("Открыть перевод").clicked() {
                    self.page = SettingsPage::Translation;
                }
            }
            SetupItem::Credential => {
                if ui.button("Открыть перевод").clicked() {
                    self.page = SettingsPage::Translation;
                }
            }
            SetupItem::Models => {
                let busy = self.model.is_busy();
                let can_download = self.manager.is_some() && self.model.can_download() && !busy;
                if ui
                    .add_enabled(can_download, Button::new("Скачать модели"))
                    .clicked()
                {
                    self.start_download();
                }
                if complete {
                    theme::status_chip(ui, "Готово", theme::SUCCESS);
                }
            }
        }
    }
}

fn setup_status_mark(ui: &mut egui::Ui, complete: bool) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
    let painter = ui.painter();
    let center = rect.center();
    if complete {
        painter.circle_filled(center, 10.0, theme::SUCCESS);
        painter.line_segment(
            [center + Vec2::new(-4.0, 0.0), center + Vec2::new(-1.0, 3.0)],
            egui::Stroke::new(2.0, theme::ACCENT_INK),
        );
        painter.line_segment(
            [center + Vec2::new(-1.0, 3.0), center + Vec2::new(5.0, -4.0)],
            egui::Stroke::new(2.0, theme::ACCENT_INK),
        );
    } else {
        painter.circle_stroke(center, 9.0, egui::Stroke::new(1.5, theme::BORDER));
    }
}

fn setup_label(item: SetupItem) -> &'static str {
    match item {
        SetupItem::CapturePermission => "Разрешение на захват",
        SetupItem::Region => "Область субтитров",
        SetupItem::Languages => "Языковая пара",
        SetupItem::Credential => "Провайдер перевода",
        SetupItem::Models => "OCR-модели",
    }
}

fn setup_help(item: SetupItem) -> &'static str {
    match item {
        SetupItem::CapturePermission => {
            "Один раз разрешите захват монитора в системном диалоге KDE."
        }
        SetupItem::Region => "Выделите область субтитров на игровом экране и подтвердите.",
        SetupItem::Languages => "Выберите исходный язык и язык перевода.",
        SetupItem::Credential => {
            "Укажите endpoint и ключ на странице «Перевод». Локальному серверу ключ не нужен."
        }
        SetupItem::Models => "Скачайте и проверьте модели PP-OCRv6.",
    }
}

fn style_label(style: TranslationStyle) -> &'static str {
    match style {
        TranslationStyle::Neutral => "Нейтральный",
        TranslationStyle::Gangster => "Гангстерский",
        TranslationStyle::Fantasy => "Фэнтези",
        TranslationStyle::SciFi => "Sci-fi / киберпанк",
        TranslationStyle::Horror => "Хоррор",
        TranslationStyle::Military => "Военный",
        TranslationStyle::Historical => "Исторический",
        TranslationStyle::Anime => "Аниме / JRPG",
        TranslationStyle::Comedy => "Комедийный",
        TranslationStyle::Noir => "Нуар / детектив",
        TranslationStyle::Western => "Вестерн",
        TranslationStyle::PostApocalyptic => "Постапокалипсис",
        TranslationStyle::Superhero => "Супергеройский",
        TranslationStyle::Steampunk => "Стимпанк",
    }
}

fn style_description(style: TranslationStyle) -> &'static str {
    match style {
        TranslationStyle::Neutral => {
            "Естественная литературная локализация без жанровой окраски. Подходит для любой игры."
        }
        TranslationStyle::Gangster => {
            "Уличный сленг, фамильярность и напряжение криминальной драмы."
        }
        TranslationStyle::Fantasy => "Возвышенная, архаичная речь и эпический ритм.",
        TranslationStyle::SciFi => {
            "Техничная лексика, неологизмы и сдержанные эмоции; в киберпанке — уличный техно-сленг."
        }
        TranslationStyle::Horror => "Тревожный, мрачный тон, короткие фразы и недосказанность.",
        TranslationStyle::Military => "Сухие команды, аббревиатуры и тактическая терминология.",
        TranslationStyle::Historical => {
            "Формальные обращения и лексика ушедшей эпохи без современного сленга."
        }
        TranslationStyle::Anime => "Эмоциональная, энергичная подача и естественные обращения.",
        TranslationStyle::Comedy => "Ирония и панчлайны без выдуманных шуток.",
        TranslationStyle::Noir => "Циничная атмосфера, жёсткие короткие фразы.",
        TranslationStyle::Western => "Просторенная, сдержанная речь Дикого Запада.",
        TranslationStyle::PostApocalyptic => {
            "Грубоватый, усталый тон выживания и лексика пустошей."
        }
        TranslationStyle::Superhero => "Динамичная, уверенная комиксовая подача.",
        TranslationStyle::Steampunk => "Витиеватая вежливость и индустриальная лексика.",
    }
}

fn credential_summary(config: &overglot_settings::Config) -> String {
    if environment_key().is_some() {
        return "ключ из окружения".into();
    }
    match resolve_credential(config.translation.openai.api_key.as_ref()) {
        Some(credential) => format!("{} ({})", credential.masked(), credential.source().label()),
        None if !config.translation.openai.api_key_required => "не требуется".into(),
        None => "не задан".into(),
    }
}

#[cfg(test)]
mod style_tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn every_style_has_a_non_empty_label_and_description() {
        for style in TranslationStyle::ALL {
            assert!(!style_label(style).trim().is_empty(), "{style}");
            assert!(!style_description(style).trim().is_empty(), "{style}");
        }
    }

    #[test]
    fn style_labels_are_unique() {
        let labels: HashSet<&str> = TranslationStyle::ALL.into_iter().map(style_label).collect();
        assert_eq!(labels.len(), TranslationStyle::ALL.len());
    }

    #[test]
    fn target_language_labels_cover_the_common_codes() {
        for code in ["ru", "en", "ja", "de", "fr", "es", "zh", "ko", "uk"] {
            assert!(
                target_language_label(code).is_some(),
                "missing label for {code}"
            );
        }
        assert_eq!(target_language_label("ru"), Some("Русский"));
        assert_eq!(target_language_label("pt"), None);
    }

    #[test]
    fn target_language_picker_text_reflects_known_custom_and_empty_values() {
        assert_eq!(target_language_selected_text("ru", false), "Русский (ru)");
        assert_eq!(target_language_selected_text("pt", false), "pt");
        assert_eq!(target_language_selected_text("ru", true), "ru");
        assert_eq!(target_language_selected_text("", true), "Другой код…");
    }

    #[test]
    fn target_language_codes_and_labels_are_unique_and_non_empty() {
        let codes: HashSet<&str> = TARGET_LANGUAGES.iter().map(|(code, _)| *code).collect();
        let labels: HashSet<&str> = TARGET_LANGUAGES.iter().map(|(_, label)| *label).collect();
        assert_eq!(codes.len(), TARGET_LANGUAGES.len());
        assert_eq!(labels.len(), TARGET_LANGUAGES.len());
        for (code, label) in TARGET_LANGUAGES {
            assert!(!code.trim().is_empty());
            assert!(!label.trim().is_empty());
        }
    }
}
