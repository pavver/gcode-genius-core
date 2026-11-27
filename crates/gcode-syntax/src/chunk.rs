//! Tokens of a run of lines in three flat arrays (no allocation per line).
//!
//! A chunk is the unit of parallel and incremental work: it is lexed on its own,
//! and an edit re-lexes only the chunks it touches.

use crate::{LineTokens, Rules, Token, lex_line};
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LineEntry {
    /// Byte offset of the line in the chunk text.
    start: u32,
    first_token: u32,
    first_value: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TokenChunk {
    lines: Vec<LineEntry>,
    tokens: Vec<Token>,
    values: Vec<f64>,
    text_len: u32,
}

/// Lines of `text` as byte ranges without the line break.
///
/// When `last` is false the text must end with a line break, and no empty line
/// follows it; the last chunk of a document keeps the empty line after a final
/// line break, as editors count it.
pub fn line_ranges(text: &str, last: bool) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut start = 0;
    let mut done = false;
    std::iter::from_fn(move || {
        if done {
            return None;
        }
        match text[start..].find('\n') {
            Some(p) => {
                let end = start + p;
                let line = start..end;
                start = end + 1;
                if start == text.len() && !last {
                    done = true;
                }
                Some(line)
            }
            None => {
                done = true;
                (last || start < text.len()).then_some(start..text.len())
            }
        }
    })
    .map(move |range: Range<usize>| {
        let end = if text[range.clone()].ends_with('\r') {
            range.end - 1
        } else {
            range.end
        };
        range.start..end
    })
}

impl TokenChunk {
    pub fn lex(rules: &Rules, text: &str, last: bool) -> Self {
        let mut chunk = Self {
            text_len: text.len() as u32,
            ..Self::default()
        };
        for range in line_ranges(text, last) {
            chunk.lines.push(LineEntry {
                start: range.start as u32,
                first_token: chunk.tokens.len() as u32,
                first_value: chunk.values.len() as u32,
            });
            lex_line(rules, &text[range], &mut chunk.tokens, &mut chunk.values);
        }
        chunk.tokens.shrink_to_fit();
        chunk.values.shrink_to_fit();
        chunk
    }

    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    pub fn line(&self, index: usize) -> LineTokens<'_> {
        let Some(entry) = self.lines.get(index) else {
            return LineTokens {
                tokens: &[],
                values: &[],
            };
        };
        let (token_end, value_end) = self
            .lines
            .get(index + 1)
            .map_or((self.tokens.len(), self.values.len()), |next| {
                (next.first_token as usize, next.first_value as usize)
            });
        LineTokens {
            tokens: self
                .tokens
                .get(entry.first_token as usize..token_end)
                .unwrap_or_default(),
            values: self
                .values
                .get(entry.first_value as usize..value_end)
                .unwrap_or_default(),
        }
    }

    /// Byte range of a line in the chunk text, without the line break.
    pub fn line_range(&self, text: &str, index: usize) -> Range<usize> {
        let Some(entry) = self.lines.get(index) else {
            return 0..0;
        };
        let start = entry.start as usize;
        let next = self
            .lines
            .get(index + 1)
            .map_or(self.text_len as usize, |n| n.start as usize - 1);
        let line = text.get(start..next).unwrap_or_default();
        start..start + line.trim_end_matches(['\n', '\r']).len()
    }

    /// Heap memory used by the chunk.
    pub fn memory_bytes(&self) -> usize {
        self.lines.capacity() * size_of::<LineEntry>()
            + self.tokens.capacity() * size_of::<Token>()
            + self.values.capacity() * size_of::<f64>()
    }
}

/// Splits `text` at line breaks into pieces of about `target` bytes.
pub fn split_chunks(text: &str, target: usize) -> Vec<Range<usize>> {
    let mut chunks = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let from = (start + target.max(1)).min(text.len());
        let end = text.as_bytes()[from..]
            .iter()
            .position(|&b| b == b'\n')
            .map_or(text.len(), |p| from + p + 1);
        chunks.push(start..end);
        start = end;
    }
    if chunks.is_empty() {
        chunks.push(0..0);
    }
    chunks
}
