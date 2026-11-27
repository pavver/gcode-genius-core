use gcode_db::Database;
use gcode_document::{Document, LoadEvent, LoadOptions, PageId, PageOp, Pages, TextPosition, load};
use gcode_machine::{MachineRules, Page, Segment};
use gcode_syntax::{Options, Rules};
use std::ops::ControlFlow;
use std::sync::Arc;
use std::time::Duration;

fn rules(id: &str) -> (Rules, MachineRules) {
    let db = Database::embedded().unwrap();
    let dialect = db.resolve(id).unwrap();
    let options = Options::default();
    (
        Rules::new(&dialect, &options),
        MachineRules::new(&dialect, &options),
    )
}

/// Deterministic pseudo-random numbers (no dependency, same run every time).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below.max(1)
    }
}

fn sample(lines: usize) -> String {
    let mut text = String::from("G90\nM83\n");
    for i in 0..lines {
        match i % 50 {
            0 => text.push_str(";LAYER_CHANGE\nG92 E0\n"),
            7 => text.push_str("G0 X1 Y1 F9000\n"),
            13 => text.push_str("G2 X20 Y10 I5 J0 E0.3\n"),
            _ => text.push_str(&format!(
                "G1 X{:.3} Y{:.3} E0.02 ; c\n",
                (i % 97) as f64 * 0.5,
                (i % 89) as f64 * 0.7
            )),
        }
    }
    text
}

fn segments(pages: &Pages) -> Vec<Segment> {
    pages
        .iter()
        .flat_map(|(_, p)| p.segments.iter().copied())
        .collect()
}

/// What a renderer that only sees page operations holds.
fn apply(model: &mut Vec<(PageId, Arc<Page>)>, ops: Vec<PageOp>) {
    for op in ops {
        match op {
            PageOp::Remove { ids } => model.retain(|(id, _)| !ids.contains(id)),
            PageOp::Insert { after, pages } => {
                let at = after.map_or(0, |a| {
                    model.iter().position(|(id, _)| *id == a).unwrap() + 1
                });
                model.splice(at..at, pages);
            }
            PageOp::Replace { id, page } => {
                let slot = model.iter_mut().find(|(i, _)| *i == id).unwrap();
                slot.1 = page;
            }
        }
    }
}

#[test]
fn parallel_load_equals_sequential_and_streams_pages() {
    let (r, m) = rules("marlin");
    let text = sample(5000);
    let reference = Document::with_chunk_bytes(r.clone(), m.clone(), &text, 2048);
    for threads in [1, 4] {
        let options = LoadOptions {
            threads,
            batch_interval: Duration::ZERO,
            chunk_bytes: 2048,
        };
        let mut streamed: Pages = Vec::new();
        let mut progress = Vec::new();
        let document = load(r.clone(), m.clone(), &text, &options, |event| {
            match event {
                LoadEvent::Pages(pages) => streamed.extend(pages),
                LoadEvent::Progress(p) => progress.push(p.bytes_done),
            }
            ControlFlow::Continue(())
        })
        .unwrap();
        assert_eq!(segments(&document.pages()), segments(&reference.pages()));
        assert_eq!(segments(&streamed), segments(&reference.pages()));
        assert!(progress.len() > 10 && progress.windows(2).all(|w| w[0] < w[1]));
        assert_eq!(progress.last(), Some(&text.len()));
        assert_eq!(document.text(), text);
    }
}

#[test]
fn load_can_be_stopped() {
    let (r, m) = rules("marlin");
    let text = sample(2000);
    let options = LoadOptions {
        threads: 2,
        batch_interval: Duration::ZERO,
        chunk_bytes: 1024,
    };
    assert!(load(r, m, &text, &options, |_| ControlFlow::Break(())).is_none());
}

fn position_of(text: &str, line: usize, column: usize) -> usize {
    let start: usize = text.split('\n').take(line).map(|l| l.len() + 1).sum();
    let len = text.split('\n').nth(line).map_or(0, str::len);
    start + column.min(len)
}

#[test]
fn random_edits_match_a_full_reparse() {
    let replacements = [
        "",
        "G91\n",
        "G90\n",
        "M82\n",
        "M83\n",
        "G92 E0\n",
        "G1 X5 Y5 E1\n",
        "X3 ",
        "; note",
        "\n",
        "G2 X1 Y1 R4\nG1 X0",
        "T1\n",
        "G0 Z10\n\n\n",
    ];
    for id in ["marlin", "klipper", "reprapfirmware", "linuxcnc"] {
        let (r, m) = rules(id);
        let mut text = sample(1500);
        let mut document = Document::with_chunk_bytes(r.clone(), m.clone(), &text, 1500);
        let mut model = document.pages();
        let mut rng = Lcg(42);
        for step in 0..300 {
            let lines = document.line_count();
            let a = TextPosition {
                line: rng.next(lines),
                column: rng.next(30),
            };
            let b = if rng.next(3) == 0 {
                TextPosition {
                    line: (a.line + rng.next(80)).min(lines - 1),
                    column: rng.next(30),
                }
            } else {
                a
            };
            let (a, b) = if b < a { (b, a) } else { (a, b) };
            let new = replacements[rng.next(replacements.len())];
            let (sa, sb) = (
                position_of(&text, a.line, a.column),
                position_of(&text, b.line, b.column),
            );
            text.replace_range(sa..sb, new);
            apply(&mut model, document.edit(a, b, new));

            let fresh = Document::with_chunk_bytes(r.clone(), m.clone(), &text, 1500);
            assert_eq!(document.text(), text, "{id} step {step}: text");
            assert_eq!(
                document.line_count(),
                text.split('\n').count(),
                "{id} step {step}: lines"
            );
            assert_eq!(
                segments(&document.pages()),
                segments(&fresh.pages()),
                "{id} step {step}: segments"
            );
            let ids = |p: &Pages| p.iter().map(|(id, _)| *id).collect::<Vec<_>>();
            assert_eq!(
                ids(&model),
                ids(&document.pages()),
                "{id} step {step}: page ids"
            );
            assert_eq!(
                segments(&model),
                segments(&fresh.pages()),
                "{id} step {step}: renderer"
            );
        }
    }
}

#[test]
fn edits_stop_where_the_state_is_unchanged() {
    let (r, m) = rules("marlin");
    let text = sample(3000);
    let mut document = Document::with_chunk_bytes(r, m, &text, 2048);
    // Changing one absolute coordinate rebuilds only the chunk that holds it.
    let ops = document.edit(
        TextPosition {
            line: 100,
            column: 0,
        },
        TextPosition {
            line: 100,
            column: 0,
        },
        "G1 X9 Y9 E0.1\n",
    );
    assert!(ops.iter().all(|op| !matches!(op, PageOp::Replace { .. })));
    // Switching to relative moves changes every following page.
    let pages = document.pages().len();
    let ops = document.edit(
        TextPosition {
            line: 100,
            column: 0,
        },
        TextPosition {
            line: 100,
            column: 0,
        },
        "G91\n",
    );
    let replaced = ops
        .iter()
        .filter(|op| matches!(op, PageOp::Replace { .. }))
        .count();
    assert!(replaced + 2 >= pages, "{replaced} of {pages}");
}

#[test]
fn lines_and_segments_map_both_ways() {
    let (r, m) = rules("marlin");
    let text = sample(3000);
    let document = Document::with_chunk_bytes(r, m, &text, 2048);
    for line in [5, 777, 2500] {
        let (page, range) = document.segments_of_line(line).unwrap();
        assert!(
            !range.is_empty(),
            "line {line}: {}",
            document.line_text(line)
        );
        assert_eq!(document.line_of_segment(page, range.start), Some(line));
    }
    assert_eq!(document.line_text(2), text.lines().nth(2).unwrap());
}
