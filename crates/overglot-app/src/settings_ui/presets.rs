//! Overlay appearance presets and resets.

use overglot_core::{OverlayStyle, Rgba};
use overglot_i18n::{Key, Language};
use overglot_settings::Config;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlayPreset {
    Default,
    Cinema,
    Compact,
    HighContrast,
}

impl OverlayPreset {
    pub(crate) const ALL: [Self; 4] = [
        Self::Default,
        Self::Cinema,
        Self::Compact,
        Self::HighContrast,
    ];

    pub(crate) fn label(self, language: Language) -> &'static str {
        match self {
            Self::Default => Key::OverlayPresetDefault.text(language),
            Self::Cinema => Key::OverlayPresetCinema.text(language),
            Self::Compact => Key::OverlayPresetCompact.text(language),
            Self::HighContrast => Key::OverlayPresetHighContrast.text(language),
        }
    }

    pub(crate) fn style(self) -> OverlayStyle {
        let mut style = OverlayStyle::default();
        match self {
            Self::Default => {}
            Self::Cinema => {
                style.font_size = 36.0;
                style.max_width_px = 1100;
                style.history_slots = 2;
                style.slot_lines = 3;
                style.previous_alpha = 0.55;
                style.padding = 16.0;
                style.corner_radius = 12.0;
                style.background = Rgba([0, 0, 0, 200]);
            }
            Self::Compact => {
                style.font_size = 20.0;
                style.max_width_px = 720;
                style.history_slots = 1;
                style.slot_lines = 2;
                style.previous_alpha = 0.45;
                style.padding = 8.0;
                style.corner_radius = 6.0;
                style.background = Rgba([0, 0, 0, 180]);
            }
            Self::HighContrast => {
                style.font_size = 32.0;
                style.max_width_px = 1000;
                style.history_slots = 2;
                style.slot_lines = 2;
                style.previous_alpha = 0.6;
                style.padding = 14.0;
                style.corner_radius = 4.0;
                style.background = Rgba([0, 0, 0, 245]);
            }
        }
        style
    }

    pub(crate) fn apply(self, style: &mut OverlayStyle) {
        let preset = self.style();
        style.font_size = preset.font_size;
        style.max_width_px = preset.max_width_px;
        style.history_slots = preset.history_slots;
        style.slot_lines = preset.slot_lines;
        style.previous_alpha = preset.previous_alpha;
        style.placeholder = preset.placeholder;
        style.padding = preset.padding;
        style.corner_radius = preset.corner_radius;
        style.text_color = preset.text_color;
        style.background = preset.background;
    }

    pub(crate) fn matches(self, style: &OverlayStyle) -> bool {
        let preset = self.style();
        style.font_size == preset.font_size
            && style.max_width_px == preset.max_width_px
            && style.history_slots == preset.history_slots
            && style.slot_lines == preset.slot_lines
            && style.previous_alpha == preset.previous_alpha
            && style.placeholder == preset.placeholder
            && style.padding == preset.padding
            && style.corner_radius == preset.corner_radius
            && style.text_color == preset.text_color
            && style.background == preset.background
    }
}

pub(crate) fn current(style: &OverlayStyle) -> Option<OverlayPreset> {
    OverlayPreset::ALL
        .into_iter()
        .find(|preset| preset.matches(style))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlayGroup {
    Position,
    Text,
    Panel,
    History,
    Pending,
}

pub(crate) fn reset_group(config: &mut Config, group: OverlayGroup) {
    if group == OverlayGroup::Position {
        config.overlay.position = overglot_core::OverlayPosition::default();
        return;
    }
    let style = &mut config.overlay.style;
    let default = OverlayStyle::default();
    match group {
        OverlayGroup::Position => unreachable!(),
        OverlayGroup::Text => {
            style.font_size = default.font_size;
            style.font_family = default.font_family;
            style.text_align = default.text_align;
            style.text_color = default.text_color;
        }
        OverlayGroup::Panel => {
            style.max_width_px = default.max_width_px;
            style.padding = default.padding;
            style.corner_radius = default.corner_radius;
            style.background = default.background;
        }
        OverlayGroup::History => {
            style.history_slots = default.history_slots;
            style.slot_lines = default.slot_lines;
            style.previous_alpha = default.previous_alpha;
        }
        OverlayGroup::Pending => {
            style.placeholder = default.placeholder;
        }
    }
}

pub(crate) fn reset_overlay_section(config: &mut Config) {
    config.overlay.style = OverlayStyle::default();
    config.overlay.position = overglot_core::OverlayPosition::default();
    config.dialogue.advance_mode = overglot_core::AdvanceMode::Auto;
    config.dialogue.min_visible_ms = 1000;
}

pub(crate) fn reset_behavior(config: &mut Config) {
    config.dialogue.advance_mode = overglot_core::AdvanceMode::Auto;
    config.dialogue.min_visible_ms = 1000;
}

#[cfg(test)]
mod tests {
    use overglot_core::{PlaceholderMode, TextAlign};

    use super::*;

    #[test]
    fn every_preset_validates_and_stays_in_range() {
        for preset in OverlayPreset::ALL {
            let style = preset.style();
            style
                .validate()
                .unwrap_or_else(|error| panic!("{preset:?}: {error}"));
            assert!((1..=4).contains(&style.slot_lines), "{preset:?}");
            assert!(style.history_slots <= 4, "{preset:?}");
            assert!(style.max_width_px >= 100, "{preset:?}");
            assert!((0.0..=1.0).contains(&style.previous_alpha), "{preset:?}");
        }
    }

    #[test]
    fn preset_labels_are_localized() {
        assert_eq!(
            OverlayPreset::Default.label(Language::Russian),
            "По умолчанию"
        );
        assert_eq!(OverlayPreset::Default.label(Language::English), "Default");
        assert_eq!(
            OverlayPreset::HighContrast.label(Language::English),
            "High contrast"
        );
    }

    #[test]
    fn default_preset_matches_the_default_style() {
        assert_eq!(
            current(&OverlayStyle::default()),
            Some(OverlayPreset::Default)
        );
    }

    #[test]
    fn applying_a_preset_preserves_the_position() {
        let mut config = Config::default();
        config.overlay.position = overglot_core::OverlayPosition {
            placement: overglot_core::OverlayPlacement::Above,
            gap_px: 77,
            manual: None,
        };
        OverlayPreset::Cinema.apply(&mut config.overlay.style);
        assert_eq!(
            config.overlay.position.placement,
            overglot_core::OverlayPlacement::Above
        );
        assert_eq!(config.overlay.position.gap_px, 77);
        assert_eq!(config.overlay.style.font_size, 36.0);
        assert_eq!(current(&config.overlay.style), Some(OverlayPreset::Cinema));
    }

    #[test]
    fn manual_edit_switches_to_custom() {
        let mut style = OverlayStyle::default();
        OverlayPreset::Cinema.apply(&mut style);
        style.font_size = 25.0;
        assert_eq!(current(&style), None);
    }

    #[test]
    fn presets_preserve_and_ignore_the_selected_font_family() {
        let mut style = OverlayStyle {
            font_family: Some("Noto Sans".into()),
            ..OverlayStyle::default()
        };
        OverlayPreset::Cinema.apply(&mut style);
        assert_eq!(style.font_family.as_deref(), Some("Noto Sans"));
        assert_eq!(current(&style), Some(OverlayPreset::Cinema));
    }

    #[test]
    fn presets_preserve_and_ignore_text_alignment() {
        let mut style = OverlayStyle {
            text_align: TextAlign::Center,
            ..OverlayStyle::default()
        };
        OverlayPreset::Cinema.apply(&mut style);
        assert_eq!(style.text_align, TextAlign::Center);
        assert_eq!(current(&style), Some(OverlayPreset::Cinema));
    }

    #[test]
    fn text_group_reset_clears_the_font_family() {
        let mut config = Config::default();
        config.overlay.style.font_family = Some("Noto Sans".into());
        reset_group(&mut config, OverlayGroup::Text);
        assert_eq!(config.overlay.style.font_family, None);
    }

    #[test]
    fn text_group_reset_restores_left_alignment() {
        let mut config = Config::default();
        config.overlay.style.text_align = TextAlign::Right;
        reset_group(&mut config, OverlayGroup::Text);
        assert_eq!(config.overlay.style.text_align, TextAlign::Left);
    }

    #[test]
    fn section_reset_clears_the_font_family() {
        let mut config = Config::default();
        config.overlay.style.font_family = Some("Noto Sans".into());
        reset_overlay_section(&mut config);
        assert_eq!(config.overlay.style.font_family, None);
    }

    #[test]
    fn group_reset_only_touches_the_group() {
        let mut config = Config::default();
        config.overlay.style.font_size = 40.0;
        config.overlay.style.max_width_px = 1500;
        config.overlay.style.history_slots = 0;
        config.overlay.style.placeholder = PlaceholderMode::Dots;
        reset_group(&mut config, OverlayGroup::History);
        assert_eq!(config.overlay.style.history_slots, 2);
        assert_eq!(config.overlay.style.font_size, 40.0);
        assert_eq!(config.overlay.style.max_width_px, 1500);
        assert_eq!(config.overlay.style.placeholder, PlaceholderMode::Dots);
    }

    #[test]
    fn position_group_reset_clears_the_manual_position() {
        let mut config = Config::default();
        config.overlay.position = overglot_core::OverlayPosition {
            placement: overglot_core::OverlayPlacement::Manual,
            gap_px: 77,
            manual: Some(overglot_core::ManualPosition { x: 10, y: 20 }),
        };
        reset_group(&mut config, OverlayGroup::Position);
        assert_eq!(
            config.overlay.position,
            overglot_core::OverlayPosition::default()
        );
    }

    #[test]
    fn section_reset_restores_style_and_behavior() {
        let mut config = Config::default();
        config.overlay.style.font_size = 44.0;
        config.dialogue.advance_mode = overglot_core::AdvanceMode::Manual;
        config.dialogue.min_visible_ms = 9000;
        reset_overlay_section(&mut config);
        assert_eq!(config.overlay.style, OverlayStyle::default());
        assert_eq!(
            config.overlay.position,
            overglot_core::OverlayPosition::default()
        );
        assert_eq!(
            config.dialogue.advance_mode,
            overglot_core::AdvanceMode::Auto
        );
        assert_eq!(config.dialogue.min_visible_ms, 1000);
    }
}
