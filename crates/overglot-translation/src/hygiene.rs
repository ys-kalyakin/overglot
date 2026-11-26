use overglot_core::TranslationError;

/// Strips provider wrappers, labels, code fences, quotes, and trailing
/// explanations. Empty output becomes `EmptyOutput`.
pub fn clean_output(raw: &str) -> Result<String, TranslationError> {
    let mut text = extract_fence(raw).unwrap_or_else(|| raw.trim().to_owned());
    for _ in 0..4 {
        let before = text.clone();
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
