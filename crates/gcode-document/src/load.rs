//! Loading a document chunk by chunk so that the toolpath can be shown while
//! the file is still being read.
//!
//! [`Loader`] is the single-threaded core (one chunk per [`Loader::step`], no
//! clock), usable from an event loop or a Web Worker. [`load`] runs the lexer
//! on worker threads and hands pages out in timed batches.

use crate::document::{CHUNK_BYTES, Chunk, Document};
use crate::{PageId, Pages};
use gcode_machine::{MachineRules, MachineState, Page};
use gcode_syntax::{Rules, TokenChunk, split_chunks};
use std::collections::BTreeMap;
use std::ops::{ControlFlow, Range};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    pub bytes_done: usize,
    pub bytes_total: usize,
    pub lines: usize,
    pub segments: usize,
}

/// Loads `text` one chunk per step.
pub struct Loader<'t> {
    text: &'t str,
    pieces: Vec<Range<usize>>,
    document: Document,
    state: MachineState,
    progress: Progress,
}

fn lex_piece(
    rules: &Rules,
    text: &str,
    pieces: &[Range<usize>],
    index: usize,
) -> (String, TokenChunk) {
    let piece = text[pieces[index].clone()].to_string();
    let tokens = TokenChunk::lex(rules, &piece, index + 1 == pieces.len());
    (piece, tokens)
}

impl<'t> Loader<'t> {
    pub fn new(rules: Rules, machine: MachineRules, text: &'t str, chunk_bytes: usize) -> Self {
        let pieces = split_chunks(text, chunk_bytes);
        Self {
            text,
            document: Document::from_chunks(
                rules,
                machine,
                Vec::with_capacity(pieces.len()),
                chunk_bytes,
            ),
            pieces,
            state: MachineState::default(),
            progress: Progress {
                bytes_total: text.len(),
                ..Progress::default()
            },
        }
    }

    pub fn chunk_count(&self) -> usize {
        self.pieces.len()
    }

    pub fn is_done(&self) -> bool {
        self.document.chunks.len() == self.pieces.len()
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    /// Lexes and runs the next chunk.
    pub fn step(&mut self) -> Option<(PageId, Arc<Page>)> {
        let index = self.document.chunks.len();
        if index >= self.pieces.len() {
            return None;
        }
        let (text, tokens) = lex_piece(&self.document.rules, self.text, &self.pieces, index);
        Some(self.accept(text, tokens))
    }

    /// Runs the next chunk, already lexed elsewhere.
    fn accept(&mut self, text: String, tokens: TokenChunk) -> (PageId, Arc<Page>) {
        let page = Arc::new(Page::build(&self.document.machine, self.state, &tokens));
        self.state = page.end_state;
        self.document.next_id += 1;
        let id = PageId(self.document.next_id);
        self.progress.bytes_done += text.len();
        self.progress.lines += tokens.line_count();
        self.progress.segments += page.segments.len();
        self.document.chunks.push(Chunk {
            id,
            text,
            tokens,
            page: Arc::clone(&page),
        });
        (id, page)
    }

    /// The document so far (all of it once [`Loader::is_done`]).
    pub fn finish(mut self) -> Document {
        while self.step().is_some() {}
        self.document
    }
}

#[derive(Debug, Clone)]
pub struct LoadOptions {
    /// Lexer threads; 1 lexes on the calling thread.
    pub threads: usize,
    /// How often pages are handed out.
    pub batch_interval: Duration,
    pub chunk_bytes: usize,
}

impl Default for LoadOptions {
    fn default() -> Self {
        Self {
            threads: std::thread::available_parallelism().map_or(1, |n| n.get()),
            batch_interval: Duration::from_millis(100),
            chunk_bytes: CHUNK_BYTES,
        }
    }
}

#[derive(Debug, Clone)]
pub enum LoadEvent {
    /// Pages to append to the toolpath, in order.
    Pages(Pages),
    Progress(Progress),
}

/// Loads `text`, sending pages to `sink` as they are built: the first page at
/// once, then a batch every `batch_interval`. `sink` may stop the load by
/// returning `Break`; the result is then `None`.
pub fn load(
    rules: Rules,
    machine: MachineRules,
    text: &str,
    options: &LoadOptions,
    mut sink: impl FnMut(LoadEvent) -> ControlFlow<()>,
) -> Option<Document> {
    let mut loader = Loader::new(rules, machine, text, options.chunk_bytes);
    let mut batch: Pages = Vec::new();
    let mut last_flush: Option<Instant> = None;
    let mut flush = |loader: &Loader<'_>, batch: &mut Pages, force: bool| -> ControlFlow<()> {
        let due = last_flush.is_none_or(|t| t.elapsed() >= options.batch_interval);
        if batch.is_empty() || !(due || force) {
            return ControlFlow::Continue(());
        }
        last_flush = Some(Instant::now());
        sink(LoadEvent::Pages(std::mem::take(batch)))?;
        sink(LoadEvent::Progress(loader.progress()))
    };

    if options.threads <= 1 {
        while let Some(page) = loader.step() {
            batch.push(page);
            if flush(&loader, &mut batch, false).is_break() {
                return None;
            }
        }
        if flush(&loader, &mut batch, true).is_break() {
            return None;
        }
        return Some(loader.finish());
    }

    let rules = loader.document.rules.clone();
    let pieces = loader.pieces.clone();
    let next = AtomicUsize::new(0);
    let stop = AtomicBool::new(false);
    let stopped = std::thread::scope(|scope| {
        let (tx, rx) = mpsc::channel::<(usize, String, TokenChunk)>();
        for _ in 0..options.threads {
            let tx = tx.clone();
            let (rules, pieces, next, stop) = (&rules, &pieces, &next, &stop);
            scope.spawn(move || {
                while !stop.load(Ordering::Relaxed) {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= pieces.len() {
                        break;
                    }
                    let (piece, tokens) = lex_piece(rules, text, pieces, index);
                    if tx.send((index, piece, tokens)).is_err() {
                        break;
                    }
                }
            });
        }
        drop(tx);
        // Chunks arrive in any order; pages are built in file order.
        let mut pending = BTreeMap::new();
        for (index, piece, tokens) in rx {
            pending.insert(index, (piece, tokens));
            while let Some((piece, tokens)) = pending.remove(&loader.document.chunks.len()) {
                batch.push(loader.accept(piece, tokens));
            }
            if flush(&loader, &mut batch, false).is_break() {
                stop.store(true, Ordering::Relaxed);
                return true;
            }
        }
        flush(&loader, &mut batch, true).is_break()
    });
    (!stopped).then(|| loader.finish())
}
