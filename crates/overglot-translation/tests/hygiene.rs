use overglot_core::TranslationError;
use overglot_translation::hygiene::clean_output;

#[test]
fn strips_code_fences_and_optional_language_tags() {
    assert_eq!(clean_output("```\nПривет\n```").unwrap(), "Привет");
    assert_eq!(clean_output("```russian\nПривет\n```").unwrap(), "Привет");
    assert_eq!(clean_output("~~~\nПривет\n~~~").unwrap(), "Привет");
}

#[test]
fn strips_labels_and_quotes() {
    assert_eq!(clean_output("Translation: \"Привет\"").unwrap(), "Привет");
    assert_eq!(clean_output("Перевод: «Привет»").unwrap(), "Привет");
    assert_eq!(clean_output("RU: 'Привет'").unwrap(), "Привет");
    assert_eq!(clean_output("`Привет`").unwrap(), "Привет");
}

#[test]
fn strips_explanations_but_preserves_intentional_lines() {
    assert_eq!(
        clean_output("Привет\n\nNote: this is a greeting.").unwrap(),
        "Привет"
    );
    assert_eq!(
        clean_output("Привет\nExplanation: a common greeting").unwrap(),
        "Привет"
    );
    assert_eq!(clean_output("Привет\nМир").unwrap(), "Привет\nМир");
}

#[test]
fn empty_or_blank_output_is_a_failure() {
    assert_eq!(
        clean_output("   ").unwrap_err(),
        TranslationError::EmptyOutput
    );
    assert_eq!(
        clean_output("\n\n").unwrap_err(),
        TranslationError::EmptyOutput
    );
    assert_eq!(
        clean_output("Translation:  ").unwrap_err(),
        TranslationError::EmptyOutput
    );
}

#[test]
fn wrapped_translation_with_explanation_is_cleaned() {
    assert_eq!(
        clean_output("```\nTranslation: \"Привет\"\n```\n\nNote: a greeting").unwrap(),
        "Привет"
    );
}
