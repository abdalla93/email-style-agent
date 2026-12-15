//! Shared input validation and Placeholder helpers for suggestion workflows.

pub(crate) const MAX_RECIPIENT_CHARS: usize = 120;

/// Return placeholder token spans (`<...>` or `[...]`) in appearance order.
pub(crate) fn placeholder_spans(text: &str) -> Vec<(usize, usize)> {
    let bytes = text.as_bytes();
    let mut spans = Vec::new();
    let mut index = 0usize;
    while index < bytes.len() {
        let expected_close = match bytes[index] {
            b'<' => b'>',
            b'[' => b']',
            _ => {
                index += 1;
                continue;
            }
        };
        let Some(relative) = bytes[index + 1..]
            .iter()
            .position(|byte| *byte == expected_close)
        else {
            break;
        };
        let end = index + 1 + relative;
        let inner = &text[index + 1..end];
        let valid = !inner.is_empty()
            && inner
                .chars()
                .all(|ch| ch.is_ascii_uppercase() || ch.is_ascii_digit() || ch == '_')
            && inner
                .chars()
                .next()
                .map(|ch| ch.is_ascii_uppercase())
                .unwrap_or(false);
        if valid {
            spans.push((index, end + 1));
            index = end + 1;
        } else {
            index += 1;
        }
    }
    spans
}

pub(crate) fn is_placeholder_only(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    let spans = placeholder_spans(trimmed);
    if spans.is_empty() {
        return false;
    }
    let mut rest = String::new();
    let mut cursor = 0usize;
    for (start, end) in spans {
        rest.push_str(&trimmed[cursor..start]);
        cursor = end;
    }
    rest.push_str(&trimmed[cursor..]);
    rest.trim().is_empty()
}

pub(crate) fn contains_placeholder(value: &str) -> bool {
    !placeholder_spans(value).is_empty()
}

pub(crate) fn clean_single_line(value: &str, max_chars: usize) -> String {
    let collapsed = value
        .replace(['\r', '\n', '\t'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if collapsed.chars().count() <= max_chars {
        collapsed
    } else {
        collapsed.chars().take(max_chars).collect()
    }
}

pub(crate) fn validate_language(language: &str) -> Result<String, (String, String)> {
    let trimmed = language.trim().to_lowercase();
    if matches!(trimmed.as_str(), "en" | "ar" | "mixed") {
        Ok(trimmed)
    } else {
        Err((
            "language".to_string(),
            "Choose a language: English (en), Arabic (ar), or Mixed.".to_string(),
        ))
    }
}

pub(crate) fn validate_recipient(
    recipient: &str,
    required: bool,
) -> Result<String, (String, String)> {
    let trimmed = recipient.trim().to_string();
    if trimmed.is_empty() {
        if required {
            return Err((
                "recipient".to_string(),
                "Enter the recipient relationship or Recipient Alias.".to_string(),
            ));
        }
        return Ok(trimmed);
    }
    if trimmed.chars().count() > MAX_RECIPIENT_CHARS || trimmed.chars().any(|ch| ch.is_control()) {
        return Err((
            "recipient".to_string(),
            format!(
                "Recipient/relationship must be at most {MAX_RECIPIENT_CHARS} characters with no control characters."
            ),
        ));
    }
    Ok(trimmed)
}
