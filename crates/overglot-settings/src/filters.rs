//! User-defined regular-expression filters for recognized text.
//!
//! The setting is stored as raw expression strings so the settings draft can
//! hold an invalid list until the user fixes it. Loading sanitizes the list and
//! save-time validation rejects invalid entries; the pipeline compiles the
//! accepted expressions with the same limits.

use regex::{Regex, RegexBuilder};

use crate::config::ConfigError;

/// Maximum number of custom filter expressions in one profile.
pub const MAX_PATTERNS: usize = 64;
/// Maximum length of one custom filter expression, in characters.
pub const MAX_PATTERN_CHARS: usize = 512;
/// Bound on the compiled automaton size for one expression.
const COMPILED_SIZE_LIMIT: usize = 1 << 20;

/// Compiles one expression with the filter's bounded size limits.
pub fn compile(pattern: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(pattern)
        .size_limit(COMPILED_SIZE_LIMIT)
        .dfa_size_limit(COMPILED_SIZE_LIMIT)
        .build()
}

/// Cleans a list loaded from TOML.
///
/// Leading and trailing whitespace is removed, blank entries are dropped,
/// entries beyond the count or length limits are dropped, and expressions that
/// do not compile are dropped. Every dropped entry produces a warning that
/// names the field and the reason.
pub fn sanitize(
    input: Vec<String>,
    field: &'static str,
    warnings: &mut Vec<String>,
) -> Vec<String> {
    let mut patterns: Vec<String> = input
        .into_iter()
        .map(|pattern| pattern.trim().to_owned())
        .filter(|pattern| !pattern.is_empty())
        .collect();

    if patterns.len() > MAX_PATTERNS {
        warnings.push(format!(
            "{field}: more than {MAX_PATTERNS} expressions; keeping the first {MAX_PATTERNS}"
        ));
        patterns.truncate(MAX_PATTERNS);
    }

    patterns.retain(|pattern| {
        if pattern.chars().count() > MAX_PATTERN_CHARS {
            warnings.push(format!(
                "{field}: expression `{}` exceeds {MAX_PATTERN_CHARS} characters; dropped",
                preview(pattern)
            ));
            return false;
        }
        if let Err(error) = compile(pattern) {
            warnings.push(format!(
                "{field}: expression `{}` is invalid ({error}); dropped",
                preview(pattern)
            ));
            return false;
        }
        true
    });
    patterns
}

/// Validates a programmatic or edited list before it is persisted.
pub fn validate(patterns: &[String], field: &'static str) -> Result<(), ConfigError> {
    if patterns.len() > MAX_PATTERNS {
        return Err(invalid(
            field,
            format!(
                "contains {} expressions; at most {MAX_PATTERNS} are supported",
                patterns.len()
            ),
        ));
    }
    for (index, pattern) in patterns.iter().enumerate() {
        let trimmed = pattern.trim();
        if trimmed.is_empty() {
            return Err(invalid(field, format!("expression {} is empty", index + 1)));
        }
        if trimmed.chars().count() > MAX_PATTERN_CHARS {
            return Err(invalid(
                field,
                format!(
                    "expression {} exceeds {MAX_PATTERN_CHARS} characters",
                    index + 1
                ),
            ));
        }
        if let Err(error) = compile(trimmed) {
            return Err(invalid(
                field,
                format!("expression {} is invalid: {error}", index + 1),
            ));
        }
    }
    Ok(())
}

fn invalid(field: &'static str, message: String) -> ConfigError {
    ConfigError::InvalidValue { field, message }
}

fn preview(pattern: &str) -> String {
    const LIMIT: usize = 64;
    let mut preview: String = pattern.chars().take(LIMIT).collect();
    if pattern.chars().count() > LIMIT {
        preview.push('…');
    }
    preview
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_trims_and_drops_blank_entries() {
        let mut warnings = Vec::new();
        let patterns = sanitize(
            vec![
                "  (?i)LC\\s?\\d{4}  ".into(),
                String::new(),
                "   ".into(),
                "\\bHUD\\b".into(),
            ],
            "pipeline.filter_patterns",
            &mut warnings,
        );

        assert_eq!(patterns, vec!["(?i)LC\\s?\\d{4}", "\\bHUD\\b"]);
        assert!(warnings.is_empty());
    }

    #[test]
    fn sanitize_drops_invalid_expressions_and_keeps_valid_ones() {
        let mut warnings = Vec::new();
        let patterns = sanitize(
            vec!["(unclosed".into(), "\\bOK\\b".into()],
            "pipeline.filter_patterns",
            &mut warnings,
        );

        assert_eq!(patterns, vec!["\\bOK\\b"]);
        assert_eq!(warnings.len(), 1);
        assert!(warnings[0].contains("is invalid"), "{warnings:?}");
    }

    #[test]
    fn sanitize_drops_oversized_expressions() {
        let mut warnings = Vec::new();
        let oversized = "a".repeat(MAX_PATTERN_CHARS + 1);
        let patterns = sanitize(
            vec![oversized, "\\d+".into()],
            "pipeline.filter_patterns",
            &mut warnings,
        );

        assert_eq!(patterns, vec!["\\d+"]);
        assert!(warnings[0].contains("exceeds"), "{warnings:?}");
    }

    #[test]
    fn sanitize_keeps_the_first_maximum_number_of_expressions() {
        let mut warnings = Vec::new();
        let input: Vec<String> = (0..MAX_PATTERNS + 2)
            .map(|index| format!("word{index}"))
            .collect();
        let patterns = sanitize(input, "pipeline.filter_patterns", &mut warnings);

        assert_eq!(patterns.len(), MAX_PATTERNS);
        assert_eq!(patterns[0], "word0");
        assert_eq!(patterns[MAX_PATTERNS - 1], "word63");
        assert!(warnings[0].contains("more than"), "{warnings:?}");
    }

    #[test]
    fn validate_rejects_invalid_oversized_and_excess_lists() {
        let invalid = validate(&["(unclosed".into()], "pipeline.filter_patterns");
        assert!(matches!(
            invalid,
            Err(ConfigError::InvalidValue { field, .. }) if field == "pipeline.filter_patterns"
        ));

        let oversized = "a".repeat(MAX_PATTERN_CHARS + 1);
        assert!(validate(&[oversized], "pipeline.filter_patterns").is_err());

        let too_many: Vec<String> = (0..MAX_PATTERNS + 1)
            .map(|index| format!("w{index}"))
            .collect();
        assert!(validate(&too_many, "pipeline.filter_patterns").is_err());
    }

    #[test]
    fn validate_accepts_the_documented_plate_example() {
        let pattern = r"(?i)\b[A-Z]{2}\s?\d{4}\b";
        validate(&[pattern.into()], "pipeline.filter_patterns").unwrap();

        let regex = compile(pattern).unwrap();
        assert!(regex.is_match("GET IN THE CAR LC 5241"));
        assert!(regex.find("GET IN THE CAR LC 5241").is_some());
    }

    #[test]
    fn compile_respects_inline_case_flags() {
        let regex = compile("(?i)lc").unwrap();
        assert!(regex.is_match("LC"));
        assert!(!compile("lc").unwrap().is_match("LC"));
    }
}
