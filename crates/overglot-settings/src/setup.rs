use crate::Config;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupItem {
    CapturePermission,
    Region,
    Languages,
    Credential,
    Models,
}

impl SetupItem {
    pub const ALL: [Self; 5] = [
        Self::CapturePermission,
        Self::Region,
        Self::Languages,
        Self::Credential,
        Self::Models,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::CapturePermission => "Capture permission",
            Self::Region => "Subtitle region",
            Self::Languages => "Language pair",
            Self::Credential => "Translation credential",
            Self::Models => "OCR models",
        }
    }

    pub fn help(self) -> &'static str {
        match self {
            Self::CapturePermission => "Grant monitor capture once in the system dialog.",
            Self::Region => "Select the subtitle area on the game screen and confirm it.",
            Self::Languages => "Choose the source mode and target language.",
            Self::Credential => "Set DEEPSEEK_API_KEY or enter a key in settings.",
            Self::Models => "Download and verify the PP-OCRv6 models.",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SetupFacts {
    pub capture_granted: bool,
    pub region_confirmed: bool,
    pub languages_confirmed: bool,
    pub credential_present: bool,
    pub models_ready: bool,
}

impl SetupFacts {
    pub fn from_config(
        config: &Config,
        capture_granted: bool,
        credential_present: bool,
        models_ready: bool,
    ) -> Self {
        Self {
            capture_granted,
            region_confirmed: config.setup.region_confirmed,
            languages_confirmed: config.setup.languages_confirmed,
            credential_present,
            models_ready,
        }
    }

    /// Items that still block the pipeline, in the order the UI should show.
    pub fn remaining(&self) -> Vec<SetupItem> {
        let mut remaining = Vec::new();
        if !self.capture_granted {
            remaining.push(SetupItem::CapturePermission);
        }
        if !self.region_confirmed {
            remaining.push(SetupItem::Region);
        }
        if !self.languages_confirmed {
            remaining.push(SetupItem::Languages);
        }
        if !self.credential_present {
            remaining.push(SetupItem::Credential);
        }
        if !self.models_ready {
            remaining.push(SetupItem::Models);
        }
        remaining
    }

    pub fn is_complete(&self) -> bool {
        self.capture_granted
            && self.region_confirmed
            && self.languages_confirmed
            && self.credential_present
            && self.models_ready
    }
}

#[cfg(test)]
mod tests {
    use overglot_core::SecretString;

    use super::*;

    fn complete_facts() -> SetupFacts {
        SetupFacts {
            capture_granted: true,
            region_confirmed: true,
            languages_confirmed: true,
            credential_present: true,
            models_ready: true,
        }
    }

    #[test]
    fn complete_setup_allows_the_pipeline() {
        let facts = complete_facts();
        assert!(facts.is_complete());
        assert!(facts.remaining().is_empty());
    }

    #[test]
    fn each_missing_item_blocks_the_pipeline() {
        for item in [
            SetupItem::CapturePermission,
            SetupItem::Region,
            SetupItem::Languages,
            SetupItem::Credential,
            SetupItem::Models,
        ] {
            let mut facts = complete_facts();
            match item {
                SetupItem::CapturePermission => facts.capture_granted = false,
                SetupItem::Region => facts.region_confirmed = false,
                SetupItem::Languages => facts.languages_confirmed = false,
                SetupItem::Credential => facts.credential_present = false,
                SetupItem::Models => facts.models_ready = false,
            }
            assert!(!facts.is_complete(), "{item:?}");
            assert_eq!(facts.remaining(), vec![item]);
        }
    }

    #[test]
    fn incomplete_setup_lists_items_in_order() {
        let facts = SetupFacts::from_config(&Config::default(), false, false, false);
        assert_eq!(
            facts.remaining(),
            vec![
                SetupItem::CapturePermission,
                SetupItem::Region,
                SetupItem::Languages,
                SetupItem::Credential,
                SetupItem::Models,
            ]
        );
    }

    #[test]
    fn config_flags_drive_region_and_language_items() {
        let mut config = Config::default();
        config.setup.region_confirmed = true;
        config.setup.languages_confirmed = true;
        config.translation.openai.api_key = Some(SecretString::new("sk-test"));
        let facts = SetupFacts::from_config(&config, true, true, true);
        assert!(facts.is_complete());
    }

    #[test]
    fn a_monitor_change_requires_a_new_grant_before_setup_is_complete() {
        let mut facts = complete_facts();
        facts.capture_granted = false;
        assert_eq!(facts.remaining(), vec![SetupItem::CapturePermission]);
        assert!(!facts.is_complete());

        facts.capture_granted = true;
        assert!(facts.remaining().is_empty());
        assert!(facts.is_complete());
    }

    #[test]
    fn region_confirmation_does_not_require_capture() {
        let mut config = Config::default();
        config.setup.region_confirmed = true;
        let facts = SetupFacts::from_config(&config, false, false, false);
        assert!(!facts.remaining().contains(&SetupItem::Region));
        assert!(facts.remaining().contains(&SetupItem::CapturePermission));
    }
}
