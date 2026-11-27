//! Scanners for the pieces of a line: whitespace, comments, strings,
//! expressions, variables and keywords.

use crate::rules::Rules;

pub(crate) fn skip_ws(text: &[u8], mut i: usize) -> usize {
    while matches!(text.get(i), Some(b' ' | b'\t')) {
        i += 1;
    }
    i
}

pub(crate) fn trim_end(text: &[u8], mut end: usize, start: usize) -> usize {
    while end > start && matches!(text[end - 1], b' ' | b'\t' | b'\r') {
        end -= 1;
    }
    end
}

pub(crate) fn utf8_len(first: u8) -> usize {
    match first {
        0xC0..=0xDF => 2,
        0xE0..=0xEF => 3,
        0xF0..=0xF7 => 4,
        _ => 1,
    }
}

pub(crate) fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

pub(crate) fn keyword_at(keywords: &[String], text: &[u8], i: usize) -> Option<usize> {
    let rest = text.get(i..)?;
    keywords.iter().find_map(|k| {
        let ends = rest.get(k.len()).is_none_or(|&b| !is_ident(b));
        (rest.starts_with(k.as_bytes()) && ends).then_some(i + k.len())
    })
}

/// A Klipper-style command name: `SET_FAN_SPEED`, not `G1` or `X10`.
pub(crate) fn extended_name(text: &[u8], i: usize) -> Option<usize> {
    let first = *text.get(i)?;
    if !(first.is_ascii_alphabetic() || first == b'_') {
        return None;
    }
    let mut end = i + 1;
    while text.get(end).is_some_and(|&b| is_ident(b)) {
        end += 1;
    }
    let second_is_digit = text.get(i + 1).is_some_and(u8::is_ascii_digit);
    (end - i >= 2 && !second_is_digit).then_some(end)
}

/// Comment at `i`: (style index, end, unterminated).
pub(crate) fn comment_at(
    rules: &Rules,
    text: &[u8],
    i: usize,
    extended: bool,
) -> Option<(u8, usize, bool)> {
    let rest = &text[i..];
    rules.comments.iter().enumerate().find_map(|(index, rule)| {
        if (rule.extended_only && !extended) || !rest.starts_with(&rule.start) {
            return None;
        }
        let index = index as u8;
        let Some(delimiter) = &rule.end else {
            return Some((index, text.len(), false));
        };
        let mut depth = 1usize;
        let mut j = i + rule.start.len();
        while j < text.len() {
            if text[j..].starts_with(delimiter) {
                depth -= 1;
                j += delimiter.len();
                if depth == 0 {
                    return Some((index, j, false));
                }
            } else if rule.nested && text[j..].starts_with(&rule.start) {
                depth += 1;
                j += rule.start.len();
            } else {
                j += 1;
            }
        }
        Some((index, text.len(), true))
    })
}

/// End of a quoted string starting at `i`, and whether it is closed.
pub(crate) fn string_end(rules: &Rules, text: &[u8], i: usize) -> Option<(usize, bool)> {
    let s = rules.strings.as_ref()?;
    if text.get(i) != Some(&s.quote) {
        return None;
    }
    let mut j = i + 1;
    while j < text.len() {
        let b = text[j];
        if s.backslash && b == b'\\' {
            j += 2;
        } else if b == s.quote {
            if s.doubled_quote && text.get(j + 1) == Some(&s.quote) {
                j += 2;
            } else {
                return Some((j + 1, true));
            }
        } else {
            j += 1;
        }
    }
    Some((text.len(), false))
}

/// End of a bracketed expression starting at `i` (nested brackets count).
pub(crate) fn expression_end(rules: &Rules, text: &[u8], i: usize) -> Option<(usize, bool)> {
    let (open, close) = rules.expression.as_ref()?;
    if !text[i..].starts_with(open) {
        return None;
    }
    let mut depth = 0usize;
    let mut j = i;
    while j < text.len() {
        if let Some((end, _)) = string_end(rules, text, j) {
            j = end;
        } else if text[j..].starts_with(open) {
            depth += 1;
            j += open.len();
        } else if text[j..].starts_with(close) {
            depth -= 1;
            j += close.len();
            if depth == 0 {
                return Some((j, true));
            }
        } else {
            j += 1;
        }
    }
    Some((text.len(), false))
}

/// `#1`, `#<name>`, `##2`.
pub(crate) fn variable_end(rules: &Rules, text: &[u8], i: usize) -> Option<usize> {
    let prefix = rules.variable_prefix?;
    if text.get(i) != Some(&prefix) {
        return None;
    }
    let mut j = i + 1;
    while text.get(j) == Some(&prefix) {
        j += 1;
    }
    if text.get(j) == Some(&b'<') {
        let close = text[j..].iter().position(|&b| b == b'>');
        return Some(close.map_or(text.len(), |p| j + p + 1));
    }
    while text.get(j).is_some_and(u8::is_ascii_digit) {
        j += 1;
    }
    Some(j)
}
