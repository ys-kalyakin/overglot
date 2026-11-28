use overglot_core::TranslationError;

/// Strips provider wrappers, labels, code fences, quotes, and trailing
/// explanations. Empty output becomes `EmptyOutput`.
pub fn clean_output(raw: &str) -> Result<String, TranslationError> {
    let mut text = extract_fence(raw).unwrap_or_else(|| raw.trim().to_owned());
    for _ in 0..4 {
        let before = text.clone();
        text = strip_subtitle_tags(&text);
        text = strip_label(&text);
        text = strip_quotes(&text);
        if text == before {
            break;
        }
    }

    let paragraph = text.split("\n\n").next().unwrap_or("").trim();
    let mut lines: Vec<&str> = paragraph.lines().collect();
    while let Some(last) = lines.last() {
        let lower = last.trim().to_ascii_lowercase();
        if lower.starts_with("note:")
            || lower.starts_with("explanation:")
            || lower.starts_with("this means")
            || lower.starts_with("here is")
            || lower.starts_with("i hope")
        {
            lines.pop();
        } else {
            break;
        }
    }
    let mut text = lines.join("\n").trim().to_owned();
    text = strip_quotes(&text);
    text = text.trim().to_owned();
    if text.is_empty() {
        Err(TranslationError::EmptyOutput)
    } else {
        Ok(text)
    }
}

fn extract_fence(text: &str) -> Option<String> {
    for marker in ["```", "~~~"] {
        let Some(start) = text.find(marker) else {
            continue;
        };
        let after = &text[start + marker.len()..];
        let Some(end) = after.find(marker) else {
            continue;
        };
        let inner = &after[..end];
        let inner = if let Some((first, rest)) = inner.split_once('\n') {
            if !first.trim().is_empty() && !first.contains(char::is_whitespace) && first.len() < 20
            {
                rest
            } else {
                inner
            }
        } else {
            inner
        };
        return Some(inner.trim().to_owned());
    }
    None
}

const LABELS: &[&str] = &[
    "translation",
    "translated text",
    "russian",
    "ru",
    "answer",
    "output",
    "перевод",
];

/// Text that is safe to show while a translation is still streaming. Hides an
/// echoed `<subtitle>` wrapper and a partially streamed tag at either edge so
/// the panel never flashes prompt markup. The raw stream stays untouched; the
/// final text still goes through [`clean_output`].
pub fn visible_partial_translation(raw: &str) -> String {
    let trimmed = raw.trim_start();
    if "<subtitle>".starts_with(trimmed) {
        return String::new();
    }
    let text = trimmed
        .strip_prefix("<subtitle>")
        .unwrap_or(trimmed)
        .trim_start();
    hide_partial_suffix(text, "</subtitle>")
        .trim_end()
        .to_owned()
}

fn hide_partial_suffix<'a>(text: &'a str, tag: &str) -> &'a str {
    if let Some(rest) = text.strip_suffix(tag) {
        return rest;
    }
    for len in (1..tag.len()).rev() {
        if text.ends_with(&tag[..len]) {
            return &text[..text.len() - len];
        }
    }
    text
}

/// Some models echo the `<subtitle>` delimiter from the prompt around their
/// answer. Only the outer wrapper is removed; tags inside the text stay.
fn strip_subtitle_tags(text: &str) -> String {
    let mut text = text.trim();
    if let Some(rest) = text.strip_prefix("<subtitle>") {
        text = rest.trim_start();
    }
    if let Some(rest) = text.strip_suffix("</subtitle>") {
        text = rest.trim_end();
    }
    text.to_owned()
}

fn strip_label(text: &str) -> String {
    let trimmed = text.trim();
    let split = trimmed.split_once(':').or_else(|| trimmed.split_once('：'));
    if let Some((prefix, rest)) = split {
        let label = prefix.trim().trim_matches('*').trim().to_lowercase();
        if LABELS.contains(&label.as_str()) {
            return rest.trim().to_owned();
        }
    }
    text.to_owned()
}

fn strip_quotes(text: &str) -> String {
    let trimmed = text.trim();
    for (open, close) in [
        ('"', '"'),
        ('\'', '\''),
        ('`', '`'),
        ('«', '»'),
        ('“', '”'),
        ('‘', '’'),
    ] {
        if trimmed.starts_with(open)
            && trimmed.ends_with(close)
            && trimmed.len() > open.len_utf8() + close.len_utf8()
        {
            return trimmed[open.len_utf8()..trimmed.len() - close.len_utf8()]
                .trim()
                .to_owned();
        }
    }
    trimmed.to_owned()
}

#[cfg(test)]
mod tests {
    use super::{clean_output, visible_partial_translation};

    #[test]
    fn a_subtitle_wrapper_is_stripped_from_the_translation() {
        assert_eq!(
            clean_output("<subtitle>Эй, чё ты тут делаешь? Убирайся!</subtitle>").unwrap(),
            "Эй, чё ты тут делаешь? Убирайся!"
        );
    }

    #[test]
    fn stray_subtitle_tags_around_the_translation_are_stripped() {
        assert_eq!(
            clean_output("<subtitle>\nТони, босс хочет тебя видеть.\n</subtitle>\n").unwrap(),
            "Тони, босс хочет тебя видеть."
        );
    }

    #[test]
    fn a_quoted_subtitle_wrapper_is_stripped() {
        assert_eq!(
            clean_output("\"<subtitle>Привет.</subtitle>\"").unwrap(),
            "Привет."
        );
    }

    #[test]
    fn a_partial_subtitle_opening_tag_is_not_shown() {
        assert_eq!(visible_partial_translation("<sub"), "");
        assert_eq!(visible_partial_translation("<subtitle"), "");
        assert_eq!(visible_partial_translation("<subtitle>"), "");
    }

    #[test]
    fn a_full_streamed_subtitle_wrapper_is_not_shown() {
        assert_eq!(visible_partial_translation("<subtitle>При"), "При");
        assert_eq!(
            visible_partial_translation("<subtitle>Привет.</subtitle>"),
            "Привет."
        );
    }

    #[test]
    fn a_partial_trailing_subtitle_tag_is_hidden() {
        assert_eq!(visible_partial_translation("Привет.</sub"), "Привет.");
        assert_eq!(visible_partial_translation("Привет.</subtitle>"), "Привет.");
    }

    #[test]
    fn plain_streamed_text_is_unchanged() {
        assert_eq!(visible_partial_translation("Привет."), "Привет.");
    }
}
