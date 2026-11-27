//! The toolpath of one chunk of lines.

use crate::{Interpreter, MachineRules, MachineState, Segment};
use gcode_syntax::TokenChunk;
use std::ops::Range;

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    pub start_state: MachineState,
    pub end_state: MachineState,
    pub segments: Vec<Segment>,
    /// Segments of line `n` are `line_starts[n]..line_starts[n + 1]`.
    line_starts: Vec<u32>,
}

impl Page {
    /// Runs the lines of `chunk` from `start`.
    pub fn build(rules: &MachineRules, start: MachineState, chunk: &TokenChunk) -> Self {
        let mut interpreter = Interpreter::new(rules);
        let mut state = start;
        let mut segments = Vec::new();
        let mut line_starts = Vec::with_capacity(chunk.line_count() + 1);
        for line in 0..chunk.line_count() {
            line_starts.push(segments.len() as u32);
            interpreter.run_line(&mut state, chunk.line(line), &mut segments);
        }
        line_starts.push(segments.len() as u32);
        segments.shrink_to_fit();
        Self {
            start_state: start,
            end_state: state,
            segments,
            line_starts,
        }
    }

    /// Where the first segment starts.
    pub fn start_point(&self) -> [f32; 3] {
        self.start_state.point()
    }

    pub fn line_count(&self) -> usize {
        self.line_starts.len().saturating_sub(1)
    }

    pub fn line_segments(&self, line: usize) -> Range<usize> {
        let start = self.line_starts.get(line).copied().unwrap_or_default() as usize;
        let end = self.line_starts.get(line + 1).copied().unwrap_or_default() as usize;
        start..end.max(start)
    }

    /// The line that produced a segment.
    pub fn line_of_segment(&self, segment: usize) -> Option<usize> {
        let segment = u32::try_from(segment).ok()?;
        if self.segments.len() <= segment as usize {
            return None;
        }
        Some(
            self.line_starts
                .partition_point(|&s| s <= segment)
                .saturating_sub(1),
        )
    }

    /// The state before `line` (for hover and diagnostics).
    pub fn state_before(
        &self,
        rules: &MachineRules,
        chunk: &TokenChunk,
        line: usize,
    ) -> MachineState {
        let mut interpreter = Interpreter::new(rules);
        let mut state = self.start_state;
        let mut scratch = Vec::new();
        for n in 0..line.min(chunk.line_count()) {
            interpreter.run_line(&mut state, chunk.line(n), &mut scratch);
            scratch.clear();
        }
        state
    }

    pub fn memory_bytes(&self) -> usize {
        self.segments.capacity() * size_of::<Segment>()
            + self.line_starts.capacity() * size_of::<u32>()
    }
}
