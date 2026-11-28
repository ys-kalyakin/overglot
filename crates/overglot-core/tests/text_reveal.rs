use overglot_core::TextRevealMode;

#[test]
fn text_reveal_mode_defaults_to_typewriter_and_roundtrips_lowercase() {
    assert_eq!(TextRevealMode::default(), TextRevealMode::Typewriter);

    for (mode, encoded) in [
        (TextRevealMode::Typewriter, "\"typewriter\""),
        (TextRevealMode::Instant, "\"instant\""),
    ] {
        let json = serde_json::to_string(&mode).unwrap();
        assert_eq!(json, encoded);
        let parsed: TextRevealMode = serde_json::from_str(encoded).unwrap();
        assert_eq!(parsed, mode);
    }
}

#[test]
fn text_reveal_mode_selects_effective_waits() {
    assert_eq!(TextRevealMode::Typewriter.effective_settle_ms(500), 500);
    assert_eq!(
        TextRevealMode::Typewriter.effective_growth_settle_ms(1000),
        1000
    );
    assert_eq!(TextRevealMode::Instant.effective_settle_ms(500), 0);
    assert_eq!(TextRevealMode::Instant.effective_growth_settle_ms(1000), 0);
    assert_eq!(TextRevealMode::Typewriter.effective_settle_ms(0), 0);
}
