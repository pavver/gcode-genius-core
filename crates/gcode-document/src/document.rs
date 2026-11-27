//! The document: text, tokens and toolpath, chunk by chunk.

use crate::{PageId, PageOp, Pages};
use gcode_machine::{MachineRules, MachineState, Page};
use gcode_syntax::{Rules, TokenChunk, split_chunks};
use std::ops::Range;
use std::sync::Arc;

/// Target size of a chunk in bytes. Small enough that one edit re-lexes and
/// reruns little, large enough that a 100 MB file has a few hundred chunks.
pub const CHUNK_BYTES: usize = 256 * 1024;

#[derive(Debug, Clone)]
pub(crate) struct Chunk {
    pub id: PageId,
    pub text: String,
    pub tokens: TokenChunk,
    pub page: Arc<Page>,
}

/// A position as editors send it: line and UTF-16 column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TextPosition {
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, Clone)]
pub struct Document {
    pub(crate) rules: Rules,
    pub(crate) machine: MachineRules,
    pub(crate) chunks: Vec<Chunk>,
    pub(crate) next_id: u64,
    pub(crate) chunk_bytes: usize,
    revision: u64,
}

/// Byte offset of a UTF-16 column in a line (clamped to the line end).
fn byte_of_column(line: &str, column: usize) -> usize {
    let mut units = 0;
    for (byte, c) in line.char_indices() {
        if units >= column {
            return byte;
        }
        units += c.len_utf16();
    }
    line.len()
}

impl Document {
    pub(crate) fn from_chunks(
        rules: Rules,
        machine: MachineRules,
        chunks: Vec<Chunk>,
        chunk_bytes: usize,
    ) -> Self {
        Self {
            rules,
            machine,
            chunks,
            next_id: 0,
            chunk_bytes,
            revision: 0,
        }
    }

    /// Lexes and runs the whole text on this thread.
    pub fn new(rules: Rules, machine: MachineRules, text: &str) -> Self {
        Self::with_chunk_bytes(rules, machine, text, CHUNK_BYTES)
    }

    pub fn with_chunk_bytes(
        rules: Rules,
        machine: MachineRules,
        text: &str,
        chunk_bytes: usize,
    ) -> Self {
        let mut document = Self::from_chunks(rules, machine, Vec::new(), chunk_bytes);
        let pieces = split_chunks(text, chunk_bytes);
        let last = pieces.len() - 1;
        let mut state = MachineState::default();
        for (i, range) in pieces.into_iter().enumerate() {
            let chunk = document.make_chunk(text[range].to_string(), i == last, state);
            state = chunk.page.end_state;
            document.chunks.push(chunk);
        }
        document
    }

    pub(crate) fn make_chunk(&mut self, text: String, last: bool, start: MachineState) -> Chunk {
        let tokens = TokenChunk::lex(&self.rules, &text, last);
        let page = Arc::new(Page::build(&self.machine, start, &tokens));
        self.next_id += 1;
        Chunk {
            id: PageId(self.next_id),
            text,
            tokens,
            page,
        }
    }

    /// Increases on every edit.
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn line_count(&self) -> usize {
        self.chunks.iter().map(|c| c.tokens.line_count()).sum()
    }

    /// Every page in order, as a renderer needs them after attaching.
    pub fn pages(&self) -> Pages {
        self.chunks
            .iter()
            .map(|c| (c.id, Arc::clone(&c.page)))
            .collect()
    }

    /// (chunk index, line in the chunk); the line past the end maps to the last line.
    fn locate(&self, line: usize) -> (usize, usize) {
        let mut first = 0;
        for (i, chunk) in self.chunks.iter().enumerate() {
            let count = chunk.tokens.line_count();
            if line < first + count {
                return (i, line - first);
            }
            first += count;
        }
        let last = self.chunks.len().saturating_sub(1);
        let count = self.chunks.get(last).map_or(0, |c| c.tokens.line_count());
        (last, count.saturating_sub(1))
    }

    fn first_line_of(&self, chunk: usize) -> usize {
        self.chunks[..chunk]
            .iter()
            .map(|c| c.tokens.line_count())
            .sum()
    }

    pub fn line_text(&self, line: usize) -> &str {
        let (chunk, local) = self.locate(line);
        let Some(c) = self.chunks.get(chunk) else {
            return "";
        };
        let range = c.tokens.line_range(&c.text, local);
        c.text.get(range).unwrap_or_default()
    }

    /// The page and segments drawn by a line.
    pub fn segments_of_line(&self, line: usize) -> Option<(PageId, Range<usize>)> {
        let (chunk, local) = self.locate(line);
        let c = self.chunks.get(chunk)?;
        Some((c.id, c.page.line_segments(local)))
    }

    /// The line that drew a segment of a page.
    pub fn line_of_segment(&self, page: PageId, segment: usize) -> Option<usize> {
        let index = self.chunks.iter().position(|c| c.id == page)?;
        let local = self.chunks[index].page.line_of_segment(segment)?;
        Some(self.first_line_of(index) + local)
    }

    /// Machine state before a line.
    pub fn state_before(&self, line: usize) -> MachineState {
        let (chunk, local) = self.locate(line);
        self.chunks
            .get(chunk)
            .map_or_else(MachineState::default, |c| {
                c.page.state_before(&self.machine, &c.tokens, local)
            })
    }

    /// The whole text (for tests and saving).
    pub fn text(&self) -> String {
        self.chunks.iter().map(|c| c.text.as_str()).collect()
    }

    /// Heap memory of tokens, pages and text.
    pub fn memory_bytes(&self) -> usize {
        self.chunks
            .iter()
            .map(|c| c.text.capacity() + c.tokens.memory_bytes() + c.page.memory_bytes())
            .sum()
    }

    /// Replaces the text between two positions and returns the page changes.
    ///
    /// Only the chunks that hold the edit are re-lexed; following pages are rerun
    /// until the machine state at a page start is the same as before the edit.
    pub fn edit(&mut self, start: TextPosition, end: TextPosition, new_text: &str) -> Vec<PageOp> {
        let (start, end) = if end < start {
            (end, start)
        } else {
            (start, end)
        };
        let (first, start_line) = self.locate(start.line);
        let (last, end_line) = self.locate(end.line);
        let offset = |chunk: &Chunk, line: usize, column: usize| {
            let range = chunk.tokens.line_range(&chunk.text, line);
            range.start + byte_of_column(&chunk.text[range], column)
        };
        let start_byte = offset(&self.chunks[first], start_line, start.column);
        let end_byte = offset(&self.chunks[last], end_line, end.column);
        let mut text = String::with_capacity(new_text.len() + 2 * self.chunk_bytes);
        text.push_str(&self.chunks[first].text[..start_byte]);
        text.push_str(new_text);
        text.push_str(&self.chunks[last].text[end_byte..]);

        let is_document_end = last == self.chunks.len() - 1;
        let mut state = self.chunks[first].page.start_state;
        let removed: Vec<Chunk> = self.chunks.drain(first..=last).collect();
        let mut inserted = Vec::new();
        let pieces = split_chunks(&text, self.chunk_bytes);
        let piece_count = pieces.len();
        for (i, range) in pieces.into_iter().enumerate() {
            // Empty text only remains as the empty last line of the document.
            if range.is_empty() && !is_document_end {
                continue;
            }
            let chunk = self.make_chunk(
                text[range].to_string(),
                is_document_end && i + 1 == piece_count,
                state,
            );
            state = chunk.page.end_state;
            inserted.push(chunk);
        }
        let after = first.checked_sub(1).map(|i| self.chunks[i].id);
        let mut ops = vec![PageOp::Remove {
            ids: removed.iter().map(|c| c.id).collect(),
        }];
        ops.push(PageOp::Insert {
            after,
            pages: inserted
                .iter()
                .map(|c| (c.id, Arc::clone(&c.page)))
                .collect(),
        });
        let resume = first + inserted.len();
        self.chunks.splice(first..first, inserted);

        for chunk in &mut self.chunks[resume..] {
            if chunk.page.start_state == state {
                break;
            }
            chunk.page = Arc::new(Page::build(&self.machine, state, &chunk.tokens));
            state = chunk.page.end_state;
            ops.push(PageOp::Replace {
                id: chunk.id,
                page: Arc::clone(&chunk.page),
            });
        }
        self.revision += 1;
        ops
    }
}
