use overglot_core::TranslationError;

/// Strips provider wrappers, labels, code fences, quotes, and trailing
/// explanations. Empty output becomes `EmptyOutput`.
pub fn clean_output(raw: &str) -> Result<String, TranslationError> {
    let mut text = extract_fence(raw).unwrap_or_else(|| raw.trim().to_owned());
    text = decode_html_entities(&text);
    for _ in 0..4 {
        let before = text.clone();
        text = strip_subtitle_tags(&text);
        text = strip_label(&text);
        text = strip_quotes(&text);
        if text == before {
            break;
        }
    }

    let mut text = text.split("\n\n").next().unwrap_or("").trim().to_owned();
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

/// Named HTML character references that appear in dialogue text. Numeric
/// references are handled separately.
const HTML_ENTITIES: &[(&str, char)] = &[
    ("amp", '&'),
    ("apos", '\''),
    ("gt", '>'),
    ("hellip", '…'),
    ("laquo", '«'),
    ("ldquo", '“'),
    ("lsquo", '‘'),
    ("lt", '<'),
    ("mdash", '—'),
    ("nbsp", '\u{a0}'),
    ("ndash", '–'),
    ("quot", '"'),
    ("raquo", '»'),
    ("rdquo", '”'),
    ("rsquo", '’'),
];

/// Replaces HTML character references with the characters they represent.
/// Unknown or malformed references are left untouched. Decoding repeats to a
/// fixed point so a double-escaped answer matches a cache hit over the text
/// once it has already been cleaned.
pub fn decode_html_entities(text: &str) -> String {
    let mut current = text.to_owned();
    for _ in 0..3 {
        let decoded = decode_once(&current);
        if decoded == current {
            break;
        }
        current = decoded;
    }
    current
}

fn decode_once(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        match decode_reference(after) {
            Some((decoded, consumed)) => {
                out.push(decoded);
                rest = &after[consumed..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_reference(after: &str) -> Option<(char, usize)> {
    let end = after.find(';').filter(|end| *end <= 32)?;
    let name = &after[..end];
    let decoded = if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
        if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return None;
        }
        u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)?
    } else if let Some(decimal) = name.strip_prefix('#') {
        if decimal.is_empty() || !decimal.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        decimal.parse::<u32>().ok().and_then(char::from_u32)?
    } else {
        HTML_ENTITIES
            .iter()
            .find(|(entity, _)| entity.eq_ignore_ascii_case(name))
            .map(|(_, character)| *character)?
    };
    Some((decoded, end + 1))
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
    let text = hide_partial_suffix(text, "</subtitle>");
    decode_html_entities(hide_incomplete_reference(text))
        .trim_end()
        .to_owned()
}

fn hide_incomplete_reference(text: &str) -> &str {
    let Some(amp) = text.rfind('&') else {
        return text;
    };
    let tail = &text[amp + 1..];
    if tail.len() > 32 || tail.contains(';') {
        return text;
    }
    let incomplete = if tail.is_empty() {
        true
    } else if let Some(digits) = tail.strip_prefix('#') {
        let digits = digits.strip_prefix(['x', 'X']).unwrap_or(digits);
        digits.chars().all(|c| c.is_ascii_hexdigit())
    } else {
        tail.chars().all(|c| c.is_ascii_alphabetic())
            && HTML_ENTITIES
                .iter()
                .any(|(name, _)| name.starts_with(&tail.to_ascii_lowercase()))
    };
    if incomplete { &text[..amp] } else { text }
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
    for tag in ["subtitle", "translation"] {
        let open = format!("<{tag}>");
        let close = format!("</{tag}>");
        if let Some(rest) = text.strip_prefix(&open) {
            text = rest.trim_start();
        }
        if let Some(rest) = text.strip_suffix(&close) {
            text = rest.trim_end();
        }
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
    use super::{clean_output, decode_html_entities, visible_partial_translation};

    #[test]
    fn a_subtitle_wrapper_is_stripped_from_the_translation() {
        assert_eq!(
            clean_output("<subtitle>Эй, чё ты тут делаешь? Убирайся!</subtitle>").unwrap(),
            "Эй, чё ты тут делаешь? Убирайся!"
        );
    }

    #[test]
    fn a_translation_wrapper_is_stripped() {
        assert_eq!(
            clean_output("<translation>Будь осторожен внизу.</translation>").unwrap(),
            "Будь осторожен внизу."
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
        assert_eq!(visible_partial_translation("R&D"), "R&D");
        assert_eq!(visible_partial_translation("Fish & Chips"), "Fish & Chips");
    }

    #[test]
    fn html_references_are_decoded_in_final_output() {
        assert_eq!(
            clean_output("Нажми &lt;Enter&gt;").unwrap(),
            "Нажми <Enter>"
        );
        assert_eq!(
            clean_output("Том &amp; Джерри сказал &quot;привет&quot;").unwrap(),
            "Том & Джерри сказал \"привет\""
        );
        assert_eq!(
            clean_output("Стоп&hellip; &laquo;уходи&raquo;").unwrap(),
            "Стоп… «уходи»"
        );
        assert_eq!(clean_output("It&#39;s here").unwrap(), "It's here");
        assert_eq!(clean_output("It&#x27;s here").unwrap(), "It's here");
    }

    #[test]
    fn unknown_and_malformed_html_references_are_preserved() {
        assert_eq!(
            decode_html_entities("&foo; & &unknown;"),
            "&foo; & &unknown;"
        );
        assert_eq!(clean_output("AT&T and R&D").unwrap(), "AT&T and R&D");
    }

    #[test]
    fn nested_html_references_reach_a_fixed_point() {
        assert_eq!(decode_html_entities("&amp;lt;"), "<");
        assert_eq!(decode_html_entities("&amp;amp;"), "&");
    }

    #[test]
    fn an_escaped_subtitle_wrapper_is_still_stripped() {
        assert_eq!(
            clean_output("&lt;subtitle&gt;Привет.&lt;/subtitle&gt;").unwrap(),
            "Привет."
        );
    }

    #[test]
    fn a_note_like_subtitle_line_is_preserved() {
        assert_eq!(
            clean_output("Note: the door is locked").unwrap(),
            "Note: the door is locked"
        );
    }

    #[test]
    fn a_multi_line_dialogue_keeps_its_last_note_like_line() {
        let raw = "Я проверю дверь.\nNote: the door is locked";
        assert_eq!(clean_output(raw).unwrap(), raw);
    }

    #[test]
    fn a_blank_line_separated_explanation_is_still_stripped() {
        assert_eq!(
            clean_output("Дверь заперта.\n\nNote: the door is locked").unwrap(),
            "Дверь заперта."
        );
    }

    #[test]
    fn partial_streams_decode_complete_references() {
        assert_eq!(visible_partial_translation("Стоп &gt;"), "Стоп >");
        assert_eq!(visible_partial_translation("Том &amp;"), "Том &");
    }

    #[test]
    fn partial_streams_hide_an_incomplete_trailing_reference() {
        assert_eq!(visible_partial_translation("Стоп &"), "Стоп");
        assert_eq!(visible_partial_translation("Стоп &g"), "Стоп");
        assert_eq!(visible_partial_translation("Стоп &#3"), "Стоп");
        assert_eq!(visible_partial_translation("Стоп &#x2"), "Стоп");
        assert_eq!(visible_partial_translation("Стоп &gt"), "Стоп");
    }
}
