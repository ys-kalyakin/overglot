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
        clean_output("Привет\n\nExplanation: a common greeting").unwrap(),
        "Привет"
    );
    assert_eq!(clean_output("Привет\nМир").unwrap(), "Привет\nМир");
    assert_eq!(
        clean_output("Привет\nExplanation: a common greeting").unwrap(),
        "Привет\nExplanation: a common greeting"
    );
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

#[test]
fn decodes_html_character_references() {
    assert_eq!(
        clean_output("Нажми &lt;Enter&gt;").unwrap(),
        "Нажми <Enter>"
    );
    assert_eq!(
        clean_output("Том &amp; Джерри сказал &quot;привет&quot;").unwrap(),
        "Том & Джерри сказал \"привет\""
    );
    assert_eq!(
        clean_output("It&#39;s here и It&#x27;s там").unwrap(),
        "It's here и It's там"
    );
    assert_eq!(
        clean_output("Стоп&hellip; &laquo;уходи&raquo;").unwrap(),
        "Стоп… «уходи»"
    );
}

#[test]
fn an_escaped_subtitle_wrapper_is_still_stripped() {
    assert_eq!(
        clean_output("&lt;subtitle&gt;Привет.&lt;/subtitle&gt;").unwrap(),
        "Привет."
    );
}

#[test]
fn unknown_html_references_are_preserved() {
    assert_eq!(
        clean_output("AT&T use &foo; here").unwrap(),
        "AT&T use &foo; here"
    );
}
