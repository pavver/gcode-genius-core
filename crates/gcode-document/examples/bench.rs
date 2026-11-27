//! Load and edit benchmark on a real file.
//!
//! cargo run --release -p gcode-document --example bench -- [file] [dialect]
//! Defaults: testdata/large/orca-klipper-qidi-q2-cyclone-filter.gcode, klipper.

use gcode_db::Database;
use gcode_document::{Document, LoadEvent, LoadOptions, PageOp, TextPosition, load};
use gcode_machine::{MachineRules, SegmentKind};
use gcode_syntax::{Options, Rules};
use std::ops::ControlFlow;
use std::time::Instant;

const DEFAULT_FILE: &str = "testdata/large/orca-klipper-qidi-q2-cyclone-filter.gcode";

/// Resident memory of this process in MB (Linux).
fn rss_mb() -> u64 {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    status
        .lines()
        .find_map(|l| l.strip_prefix("VmRSS:"))
        .and_then(|v| v.split_whitespace().next()?.parse::<u64>().ok())
        .map_or(0, |kb| kb / 1024)
}

fn ops_summary(ops: &[PageOp]) -> String {
    let (mut inserted, mut replaced, mut removed) = (0, 0, 0);
    for op in ops {
        match op {
            PageOp::Insert { pages, .. } => inserted += pages.len(),
            PageOp::Replace { .. } => replaced += 1,
            PageOp::Remove { ids } => removed += ids.len(),
        }
    }
    format!("-{removed} +{inserted} ~{replaced} pages")
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let path = args.next().unwrap_or_else(|| DEFAULT_FILE.to_string());
    let dialect_id = args.next().unwrap_or_else(|| "klipper".to_string());
    let Ok(text) = std::fs::read_to_string(&path) else {
        println!("{path} not found, skipping (run testdata/join.sh to join the parts)");
        return Ok(());
    };
    let db = Database::embedded()?;
    let dialect = db.resolve(&dialect_id)?;
    let options = Options::default();
    let (rules, machine) = (
        Rules::new(&dialect, &options),
        MachineRules::new(&dialect, &options),
    );
    println!(
        "{path}: {} MB, dialect {dialect_id}, rss {} MB",
        text.len() / 1_000_000,
        rss_mb()
    );

    let start = Instant::now();
    let single = Document::new(rules.clone(), machine.clone(), &text);
    println!(
        "single thread: {:.2} s, {} lines, {} pages",
        start.elapsed().as_secs_f64(),
        single.line_count(),
        single.pages().len()
    );
    drop(single);

    let load_options = LoadOptions::default();
    let start = Instant::now();
    let mut first_page = None;
    let mut batches = 0;
    let mut segments = 0;
    let mut document = load(rules, machine, &text, &load_options, |event| {
        if let LoadEvent::Pages(pages) = event {
            first_page.get_or_insert_with(|| start.elapsed());
            batches += 1;
            segments += pages.iter().map(|(_, p)| p.segments.len()).sum::<usize>();
        }
        ControlFlow::Continue(())
    })
    .ok_or("load stopped")?;
    let total = start.elapsed();
    drop(text);
    println!(
        "{} threads: first page after {:.1} ms, all {:.2} s, {batches} batches, {segments} segments",
        load_options.threads,
        first_page.unwrap_or_default().as_secs_f64() * 1000.0,
        total.as_secs_f64()
    );
    let lines = document.line_count();
    let (mut min, mut max) = ([f32::MAX; 3], [f32::MIN; 3]);
    for (_, page) in document.pages() {
        for segment in page
            .segments
            .iter()
            .filter(|s| s.attributes.kind() == SegmentKind::Extrude)
        {
            for axis in 0..3 {
                min[axis] = min[axis].min(segment.end[axis]);
                max[axis] = max[axis].max(segment.end[axis]);
            }
        }
    }
    println!("extrusion bounds: {min:?} .. {max:?}");
    println!(
        "memory: document {} MB ({} B/line incl. text), process rss {} MB",
        document.memory_bytes() / 1_000_000,
        document.memory_bytes() / lines.max(1),
        rss_mb()
    );

    let at = |line: usize| TextPosition { line, column: 0 };
    let line_end = |document: &Document, line: usize| TextPosition {
        line,
        column: document.line_text(line).encode_utf16().count(),
    };
    let edits: [(&str, usize, bool, &str); 5] = [
        (
            "replace a move near the start",
            2000,
            true,
            "G1 X100 Y100 E0.5",
        ),
        ("insert G91 near the start", 2000, false, "G91\n"),
        ("remove that G91", 2000, true, ""),
        (
            "insert a line in the middle",
            lines / 2,
            false,
            "G1 X10 Y10 E1\n",
        ),
        ("type one character at the end", lines - 10, false, "1"),
    ];
    for (name, line, replace_line, new) in edits {
        let end = if replace_line {
            if new.is_empty() {
                at(line + 1)
            } else {
                line_end(&document, line)
            }
        } else {
            at(line)
        };
        let start = Instant::now();
        let ops = document.edit(at(line), end, new);
        println!(
            "edit, {name} (line {line}): {:.3} ms, {}",
            start.elapsed().as_secs_f64() * 1000.0,
            ops_summary(&ops)
        );
    }
    Ok(())
}
