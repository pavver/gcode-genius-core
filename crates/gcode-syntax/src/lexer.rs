//! Splits one line into tokens by the dialect's rules.

use crate::number::{read_number, starts_number};
use crate::rules::Rules;
use crate::scan::{
    comment_at, expression_end, extended_name, keyword_at, skip_ws, string_end, trim_end, utf8_len,
    variable_end,
};
use crate::{Flags, Token, TokenKind};
use gcode_db::syntax::{InsideWords, Position};

struct Out<'a> {
    tokens: &'a mut Vec<Token>,
    values: &'a mut Vec<f64>,
}

impl Out<'_> {
    fn push(&mut self, start: usize, end: usize, kind: TokenKind, letter: u8, flags: Flags) {
        self.tokens.push(Token {
            start: start as u32,
            len: end.saturating_sub(start) as u32,
            kind,
            letter,
            flags,
        });
    }

    fn push_value(
        &mut self,
        start: usize,
        end: usize,
        kind: TokenKind,
        letter: u8,
        flags: Flags,
        value: f64,
    ) {
        self.push(start, end, kind, letter, flags | Flags::HAS_VALUE);
        self.values.push(value);
    }
}

/// Appends the tokens of `line` (without its line break) to `tokens` and `values`.
pub fn lex_line(rules: &Rules, line: &str, tokens: &mut Vec<Token>, values: &mut Vec<f64>) {
    let text = line.as_bytes();
    let mut out = Out { tokens, values };
    let mut i = skip_ws(text, 0);
    if text.get(i) == Some(&b'$') {
        out.push(
            i,
            trim_end(text, text.len(), i),
            TokenKind::System,
            0,
            Flags::default(),
        );
        return;
    }
    if let Some(c) = rules.block_delete
        && text.get(i) == Some(&c)
    {
        out.push(i, i + 1, TokenKind::BlockDelete, 0, Flags::default());
        i = skip_ws(text, i + 1);
    }
    if let Some(c) = rules.program_delimiter
        && text.get(i) == Some(&c)
    {
        out.push(i, i + 1, TokenKind::ProgramDelimiter, 0, Flags::default());
        i += 1;
    }
    if let Some(end) = keyword_at(&rules.line_keywords, text, i) {
        out.push(i, end, TokenKind::Keyword, 0, Flags::default());
        lex_rest_as_expression(rules, text, end, &mut out);
        return;
    }
    if rules.extended_commands
        && let Some(end) = extended_name(text, i)
    {
        lex_extended(rules, text, i, end, &mut out);
        return;
    }
    lex_words(rules, text, i, &mut out);
}

fn lex_words(rules: &Rules, text: &[u8], mut i: usize, out: &mut Out<'_>) {
    let mut first = true;
    while i < text.len() {
        let b = text[i];
        if matches!(b, b' ' | b'\t' | b'\r') {
            i += 1;
            continue;
        }
        if let Some((style, end, open)) = comment_at(rules, text, i, false) {
            let flags = if open {
                Flags::UNTERMINATED
            } else {
                Flags::default()
            };
            out.push(i, end, TokenKind::Comment, style, flags);
            i = end;
            continue;
        }
        if rules.checksum == Some(b) {
            let mut end = i + 1;
            while text.get(end).is_some_and(u8::is_ascii_digit) {
                end += 1;
            }
            let kind = if end > i + 1 {
                TokenKind::Checksum
            } else {
                TokenKind::Unknown
            };
            out.push(i, end, kind, 0, Flags::default());
            i = end;
            continue;
        }
        if let Some((end, closed)) = string_end(rules, text, i) {
            let flags = if closed {
                Flags::default()
            } else {
                Flags::UNTERMINATED
            };
            out.push(i, end, TokenKind::String, 0, flags);
            i = end;
            continue;
        }
        if let Some((end, closed)) = expression_end(rules, text, i) {
            let flags = if closed {
                Flags::default()
            } else {
                Flags::UNTERMINATED
            };
            out.push(i, end, TokenKind::Expression, 0, flags);
            i = end;
            continue;
        }
        if let Some(end) = variable_end(rules, text, i) {
            out.push(i, end, TokenKind::Variable, 0, Flags::default());
            i = end;
            continue;
        }
        if b == b'=' {
            out.push(i, i + 1, TokenKind::Operator, 0, Flags::default());
            i += 1;
            continue;
        }
        if let Some(next) = lex_word(rules, text, i, first, out) {
            i = next;
            first = false;
            continue;
        }
        if starts_number(&rules.numbers, text, i) {
            let number = read_number(&rules.numbers, text, i);
            if number.flags.contains(Flags::NO_DIGITS) && number.end <= i + 1 {
                out.push(i, i + 1, TokenKind::Unknown, 0, Flags::default());
                i += 1;
            } else {
                out.push_value(
                    i,
                    number.end,
                    TokenKind::Number,
                    0,
                    number.flags,
                    number.value,
                );
                i = number.end;
            }
            continue;
        }
        let end = (i + utf8_len(b)).min(text.len());
        out.push(i, end, TokenKind::Unknown, 0, Flags::default());
        i = end;
    }
}

/// A letter and its value. Returns the position after the word, or `None` when
/// `i` is not a letter. May consume the rest of the line (text arguments).
fn lex_word(rules: &Rules, text: &[u8], i: usize, first: bool, out: &mut Out<'_>) -> Option<usize> {
    let b = text[i];
    let escaped =
        rules.lowercase_escape == Some(b) && text.get(i + 1).is_some_and(u8::is_ascii_alphabetic);
    let (letter, after_letter) = if escaped {
        (text[i + 1].to_ascii_lowercase(), i + 2)
    } else if b.is_ascii_alphabetic() {
        (b, i + 1)
    } else {
        return None;
    };
    let upper = letter.to_ascii_uppercase();
    let command = matches!(upper, b'G' | b'M' | b'T');
    let insensitive = if command {
        rules.commands_case_insensitive
    } else {
        rules.parameters_case_insensitive
    };
    let mut flags = Flags::default();
    if letter.is_ascii_lowercase() {
        flags.insert(Flags::LOWERCASE);
        if !escaped && !insensitive {
            let mut end = i + 1;
            while text.get(end).is_some_and(u8::is_ascii_alphabetic) {
                end += 1;
            }
            out.push(
                i,
                end,
                TokenKind::Unknown,
                letter,
                flags | Flags::CASE_REJECTED,
            );
            return Some(end);
        }
    }
    let stored = if escaped { letter } else { upper };
    let value_at = if rules.inside_words == InsideWords::Forbidden {
        after_letter
    } else {
        skip_ws(text, after_letter)
    };
    if value_at > after_letter {
        flags.insert(Flags::SPACE_INSIDE);
    }

    let is_line_number = rules
        .line_number
        .is_some_and(|(l, position)| l == upper && (first || position == Position::Anywhere));
    let kind = if is_line_number {
        TokenKind::LineNumber
    } else {
        TokenKind::Word
    };

    if let Some((end, closed)) = string_end(rules, text, value_at) {
        flags.insert(Flags::STRING_VALUE);
        if !closed {
            flags.insert(Flags::UNTERMINATED);
        }
        out.push(i, end, TokenKind::Word, stored, flags);
        return Some(end);
    }
    if let Some((end, closed)) = expression_end(rules, text, value_at) {
        flags.insert(Flags::EXPRESSION_VALUE);
        if !closed {
            flags.insert(Flags::UNTERMINATED);
        }
        out.push(i, end, TokenKind::Word, stored, flags);
        return Some(end);
    }
    if let Some(end) = variable_end(rules, text, value_at) {
        out.push(
            i,
            end,
            TokenKind::Word,
            stored,
            flags | Flags::EXPRESSION_VALUE,
        );
        return Some(end);
    }
    if rules.program_letter == Some(upper) && text.get(value_at) == Some(&b'<') {
        // o<name>: a named program or block.
        let close = text[value_at..].iter().position(|&b| b == b'>');
        let end = close.map_or(text.len(), |p| value_at + p + 1);
        out.push(i, end, TokenKind::Word, stored, flags | Flags::STRING_VALUE);
        return Some(o_keyword(rules, text, end, out));
    }
    if !starts_number(&rules.numbers, text, value_at) {
        // A letter without a value: a flag such as `G28 X`.
        flags.0 &= !Flags::SPACE_INSIDE.0;
        out.push(i, after_letter, kind_without_value(kind), stored, flags);
        return Some(after_letter);
    }
    let number = read_number(&rules.numbers, text, value_at);
    out.push_value(
        i,
        number.end,
        kind,
        stored,
        flags | number.flags,
        number.value,
    );
    let end = number.end;
    if kind == TokenKind::Word && command && rules.is_text_command(upper, number.value) {
        return Some(lex_text(rules, text, end, out));
    }
    if rules.program_letter == Some(upper) {
        return Some(o_keyword(rules, text, end, out));
    }
    Some(end)
}

fn kind_without_value(kind: TokenKind) -> TokenKind {
    match kind {
        TokenKind::LineNumber => TokenKind::Word,
        other => other,
    }
}

fn o_keyword(rules: &Rules, text: &[u8], end: usize, out: &mut Out<'_>) -> usize {
    let at = skip_ws(text, end);
    match keyword_at(&rules.o_keywords, text, at) {
        Some(keyword_end) => {
            out.push(at, keyword_end, TokenKind::Keyword, 0, Flags::default());
            keyword_end
        }
        None => end,
    }
}

/// Start of the first end-of-line comment from `from`, outside strings.
fn line_comment_start(rules: &Rules, text: &[u8], from: usize) -> usize {
    let mut j = from;
    while j < text.len() {
        if let Some((end, _)) = string_end(rules, text, j) {
            j = end;
            continue;
        }
        let comment = rules
            .comments
            .iter()
            .any(|c| c.end.is_none() && !c.extended_only && text[j..].starts_with(&c.start));
        if comment {
            return j;
        }
        j += 1;
    }
    text.len()
}

/// Free text up to an end-of-line comment or a trailing checksum.
fn lex_text(rules: &Rules, text: &[u8], from: usize, out: &mut Out<'_>) -> usize {
    let start = skip_ws(text, from);
    let mut end = line_comment_start(rules, text, start);
    if let Some(marker) = rules.checksum {
        let body = &text[start..trim_end(text, end, start)];
        if let Some(star) = body.iter().rposition(|&b| b == marker)
            && body.len() > star + 1
            && body[star + 1..].iter().all(u8::is_ascii_digit)
        {
            end = start + star;
        }
    }
    let text_end = trim_end(text, end, start);
    if text_end > start {
        out.push(start, text_end, TokenKind::Text, 0, Flags::default());
    }
    text_end.max(from)
}

fn lex_rest_as_expression(rules: &Rules, text: &[u8], from: usize, out: &mut Out<'_>) {
    let start = skip_ws(text, from);
    let comment = line_comment_start(rules, text, start);
    let end = trim_end(text, comment, start);
    if end > start {
        out.push(start, end, TokenKind::Expression, 0, Flags::default());
    }
    if comment < text.len() {
        lex_words(rules, text, comment, out);
    }
}

fn lex_extended(rules: &Rules, text: &[u8], start: usize, name_end: usize, out: &mut Out<'_>) {
    out.push(
        start,
        name_end,
        TokenKind::ExtendedCommand,
        0,
        Flags::default(),
    );
    let name = String::from_utf8_lossy(&text[start..name_end]).to_ascii_uppercase();
    if rules.text_extended.contains(&name) {
        let end = lex_text(rules, text, name_end, out);
        lex_words(rules, text, end, out);
        return;
    }
    let mut i = name_end;
    while i < text.len() {
        i = skip_ws(text, i);
        if i >= text.len() {
            break;
        }
        if let Some((style, end, _)) = comment_at(rules, text, i, true) {
            out.push(i, end, TokenKind::Comment, style, Flags::default());
            i = end;
            continue;
        }
        // Shell-style argument: quotes group text with spaces.
        let mut j = i;
        let mut flags = Flags::default();
        while j < text.len() && !matches!(text[j], b' ' | b'\t') {
            if matches!(text[j], b'"' | b'\'') {
                let quote = text[j];
                match text[j + 1..].iter().position(|&b| b == quote) {
                    Some(p) => j += p + 2,
                    None => {
                        flags.insert(Flags::UNTERMINATED);
                        j = text.len();
                    }
                }
            } else {
                j += 1;
            }
        }
        out.push(i, j, TokenKind::ExtendedArgument, 0, flags);
        i = j;
    }
}
