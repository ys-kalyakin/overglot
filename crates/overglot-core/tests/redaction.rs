use std::io::Write;

use overglot_core::{RedactingWriter, RedactionRegistry, SecretString};

#[test]
fn secret_string_redacts_debug_and_display() {
    let secret = SecretString::new("sk-super-secret");
    assert_eq!(format!("{secret:?}"), "[REDACTED]");
    assert_eq!(format!("{secret}"), "[REDACTED]");
    assert_eq!(secret.expose(), "sk-super-secret");
}

#[test]
fn registry_replaces_registered_secrets() {
    let registry = RedactionRegistry::new();
    registry.add("sk-test-123");
    registry.add("another-secret");

    let output = registry.redact("key=sk-test-123 other=another-secret safe=value");
    assert!(!output.contains("sk-test-123"));
    assert!(!output.contains("another-secret"));
    assert!(output.contains("[REDACTED]"));
    assert!(output.contains("safe=value"));
}

#[test]
fn empty_secrets_are_ignored() {
    let registry = RedactionRegistry::new();
    registry.add("");
    registry.add("   ");
    assert_eq!(registry.redact("nothing to hide"), "nothing to hide");
}

#[test]
fn writer_redacts_complete_and_partial_lines() {
    let registry = RedactionRegistry::new();
    registry.add("sk-test-123");

    let mut output = Vec::new();
    {
        let mut writer = RedactingWriter::new(&mut output, registry);
        writer.write_all(b"api_key=sk-test-123\n").unwrap();
        writer.write_all(b"second sk-test").unwrap();
        writer.write_all(b"-123 line").unwrap();
        writer.flush().unwrap();
    }

    let text = String::from_utf8(output).unwrap();
    assert!(!text.contains("sk-test-123"), "leaked: {text}");
    assert!(text.contains("[REDACTED]"));
    assert_eq!(text.matches("[REDACTED]").count(), 2);
}

#[test]
fn a_deepl_style_key_redacts_like_any_other_secret() {
    let registry = RedactionRegistry::new();
    let key = SecretString::new("a1b2c3d4-e5f6-g7h8:fx");
    registry.add_secret(&key);

    let output = registry.redact("deepl auth failed for a1b2c3d4-e5f6-g7h8:fx; retrying");
    assert!(!output.contains("a1b2c3d4"), "leaked: {output}");
    assert!(output.contains("[REDACTED]"));

    // The Debug form of the stored key never reveals the value either.
    assert!(format!("{key:?}").contains("[REDACTED]"));
    assert!(format!("{key}").contains("[REDACTED]"));
}
