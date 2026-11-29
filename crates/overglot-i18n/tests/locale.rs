use overglot_i18n::{Language, UiLanguage, resolve_from};

fn env<'a>(values: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |name| {
        values
            .iter()
            .find_map(|(key, value)| (*key == name).then(|| (*value).to_owned()))
    }
}

#[test]
fn russian_locale_resolves_to_russian() {
    let values = [("LANG", "ru_RU.UTF-8")];
    assert_eq!(
        resolve_from(UiLanguage::System, env(&values)),
        Language::Russian
    );
}

#[test]
fn english_locale_resolves_to_english() {
    let values = [("LANG", "en_US.UTF-8")];
    assert_eq!(
        resolve_from(UiLanguage::System, env(&values)),
        Language::English
    );
}

#[test]
fn hyphenated_locale_resolves() {
    assert_eq!(
        resolve_from(UiLanguage::System, env(&[("LANG", "ru-RU")])),
        Language::Russian
    );
    assert_eq!(
        resolve_from(UiLanguage::System, env(&[("LANG", "en-GB")])),
        Language::English
    );
}

#[test]
fn lc_all_has_priority_over_lc_messages_and_lang() {
    let values = [
        ("LC_ALL", "en_US.UTF-8"),
        ("LC_MESSAGES", "ru_RU.UTF-8"),
        ("LANG", "ru_RU.UTF-8"),
    ];
    assert_eq!(
        resolve_from(UiLanguage::System, env(&values)),
        Language::English
    );
}

#[test]
fn lc_messages_has_priority_over_lang() {
    let values = [("LC_MESSAGES", "ru_RU.UTF-8"), ("LANG", "en_US.UTF-8")];
    assert_eq!(
        resolve_from(UiLanguage::System, env(&values)),
        Language::Russian
    );
}

#[test]
fn empty_locale_variables_are_skipped() {
    let values = [("LC_ALL", ""), ("LC_MESSAGES", ""), ("LANG", "en_US.UTF-8")];
    assert_eq!(
        resolve_from(UiLanguage::System, env(&values)),
        Language::English
    );
}

#[test]
fn unsupported_and_posix_locales_fall_back_to_russian() {
    for locale in ["fr_FR.UTF-8", "C", "POSIX", "de_DE.UTF-8"] {
        assert_eq!(
            resolve_from(UiLanguage::System, env(&[("LANG", locale)])),
            Language::Russian,
            "{locale}"
        );
    }
}

#[test]
fn unset_locale_falls_back_to_russian() {
    assert_eq!(
        resolve_from(UiLanguage::System, env(&[])),
        Language::Russian
    );
}

#[test]
fn explicit_languages_ignore_the_environment() {
    assert_eq!(
        resolve_from(UiLanguage::English, env(&[("LANG", "ru_RU.UTF-8")])),
        Language::English
    );
    assert_eq!(
        resolve_from(UiLanguage::Russian, env(&[("LANG", "en_US.UTF-8")])),
        Language::Russian
    );
}

#[test]
fn ui_language_uses_explicit_serde_tokens() {
    for (language, token) in [
        (UiLanguage::System, "\"system\""),
        (UiLanguage::Russian, "\"ru\""),
        (UiLanguage::English, "\"en\""),
    ] {
        assert_eq!(serde_json::to_string(&language).unwrap(), token);
        assert_eq!(serde_json::from_str::<UiLanguage>(token).unwrap(), language);
    }
}

#[test]
fn unknown_ui_language_token_is_rejected() {
    assert!(serde_json::from_str::<UiLanguage>("\"de\"").is_err());
}
