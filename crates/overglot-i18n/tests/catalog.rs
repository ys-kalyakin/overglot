use overglot_i18n::{Key, Language};

#[test]
fn every_key_has_text_in_both_languages() {
    for key in Key::ALL {
        for language in [Language::Russian, Language::English] {
            let text = key.text(language);
            assert!(!text.trim().is_empty(), "{key:?} is empty in {language:?}");
        }
    }
}

#[test]
fn parameterized_templates_keep_the_same_placeholders() {
    for key in Key::ALL {
        let russian = placeholders(key.text(Language::Russian));
        let english = placeholders(key.text(Language::English));
        assert_eq!(russian, english, "{key:?}");
    }
}

#[test]
fn picker_help_mentions_shift_drag() {
    assert!(
        Key::PickerInstructionBanner
            .text(Language::Russian)
            .contains("Shift+протяжка")
    );
    assert!(
        Key::PickerInstructionBanner
            .text(Language::English)
            .contains("Shift+drag")
    );
    assert!(
        Key::CapturePickerHelp
            .text(Language::Russian)
            .contains("Shift+протяжка")
    );
    assert!(
        Key::CapturePickerHelp
            .text(Language::English)
            .contains("Shift+drag")
    );
}

#[test]
fn switching_the_language_changes_known_text() {
    assert_eq!(Key::NavOverview.text(Language::Russian), "Обзор");
    assert_eq!(Key::NavOverview.text(Language::English), "Overview");
}

fn placeholders(text: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('{') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('}') else {
            break;
        };
        let name = &after[..end];
        if !name.is_empty() {
            found.push(name.to_owned());
        }
        rest = &after[end + 1..];
    }
    found.sort();
    found
}
