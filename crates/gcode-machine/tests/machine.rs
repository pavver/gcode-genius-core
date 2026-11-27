use gcode_db::Database;
use gcode_machine::{Attributes, MachineRules, MachineState, Page, SegmentKind};
use gcode_syntax::{Options, Rules, TokenChunk};

fn page(id: &str, options: &[&str], text: &str) -> Page {
    let db = Database::embedded().unwrap();
    let dialect = db.resolve(id).unwrap();
    let options = Options::new(options.iter().copied());
    let chunk = TokenChunk::lex(&Rules::new(&dialect, &options), text, true);
    Page::build(
        &MachineRules::new(&dialect, &options),
        MachineState::default(),
        &chunk,
    )
}

fn ends(page: &Page) -> Vec<[f32; 3]> {
    page.segments.iter().map(|s| s.end).collect()
}

fn kinds(page: &Page) -> Vec<SegmentKind> {
    page.segments.iter().map(|s| s.attributes.kind()).collect()
}

#[test]
fn marlin_second_command_is_a_parameter() {
    let fast = page("marlin", &["FASTER_GCODE_PARSER"], "G1 X1 Y1 G1 X3");
    assert_eq!(ends(&fast), [[3.0, 1.0, 0.0]]);
    let first_wins = page("marlin", &[], "G1 X1 Y1 G1 X3");
    assert_eq!(ends(&first_wins), [[1.0, 1.0, 0.0]]);
}

#[test]
fn reprapfirmware_runs_every_command() {
    let p = page("reprapfirmware", &[], "G1 X10 G1 Y5");
    assert_eq!(ends(&p), [[10.0, 0.0, 0.0], [10.0, 5.0, 0.0]]);
}

#[test]
fn extruder_distance_differs_between_marlin_and_klipper() {
    // After M83, G90 makes E absolute again in Marlin but not in Klipper.
    let text = "M83\nG1 X1 E1\nG90\nG1 X2 E0.5";
    assert_eq!(
        kinds(&page("marlin", &[], text)),
        [SegmentKind::Extrude, SegmentKind::Feed]
    );
    assert_eq!(
        kinds(&page("klipper", &[], text)),
        [SegmentKind::Extrude, SegmentKind::Extrude]
    );
}

#[test]
fn travel_retract_and_g92() {
    let p = page(
        "klipper",
        &[],
        "G0 X5\nG1 X6 E2\nG1 E1.5\nG92 E0\nG1 X7 E0.1\nG1 X8",
    );
    assert_eq!(
        kinds(&p),
        [
            SegmentKind::Rapid,
            SegmentKind::Extrude,
            SegmentKind::Extrude,
            SegmentKind::Feed
        ]
    );
    // An E-only move (retract) draws nothing.
    assert_eq!(p.line_segments(2), 2..2);
    assert_eq!(p.line_of_segment(3), Some(5));
}

#[test]
fn modal_motion_follows_the_dialect() {
    let text = "G0 X1\nY2";
    assert_eq!(page("linuxcnc", &[], text).segments.len(), 2);
    assert_eq!(page("marlin", &[], text).segments.len(), 1);
    assert_eq!(
        page("marlin", &["GCODE_MOTION_MODES"], text).segments.len(),
        2
    );
}

#[test]
fn rejected_lines_do_nothing() {
    // grbl: a repeated word is error 25, a letter without value is an error.
    assert!(page("grbl", &[], "G1 X1 X2 F100").segments.is_empty());
    assert!(page("grbl", &[], "G1 X F100").segments.is_empty());
    assert_eq!(page("grbl", &[], "G1 X1 F100").segments.len(), 1);
}

#[test]
fn units_relative_moves_and_home() {
    let p = page("linuxcnc", &[], "G20 G0 X1\nG21 G91 G0 X1 Y1\nG90 G28");
    assert_eq!(ends(&p), [[25.4, 0.0, 0.0], [26.4, 1.0, 0.0]]);
    assert_eq!(p.end_state.position[..3], [0.0, 0.0, 0.0]);
}

#[test]
fn arcs() {
    // Clockwise half circle over the top: centre (5, 0), radius 5.
    let p = page("marlin", &[], "G2 X10 Y0 I5 J0");
    assert!(p.segments.len() > 10);
    let top = p.segments.iter().map(|s| s.end[1]).fold(f32::MIN, f32::max);
    assert!((top - 5.0).abs() < 0.01, "top {top}");
    assert_eq!(p.segments.last().unwrap().end, [10.0, 0.0, 0.0]);
    assert!(p.segments.iter().all(|s| s.attributes.has(Attributes::ARC)));
    // The same arc with R; G3 goes under.
    let r = page("marlin", &[], "G3 X10 Y0 R5");
    let bottom = r.segments.iter().map(|s| s.end[1]).fold(f32::MAX, f32::min);
    assert!((bottom + 5.0).abs() < 0.01, "bottom {bottom}");
    // A full circle when the end is the start.
    let full = page("marlin", &[], "G0 X10\nG2 X10 Y0 I-5 J0");
    let left = full
        .segments
        .iter()
        .map(|s| s.end[0])
        .fold(f32::MAX, f32::min);
    assert!(left.abs() < 0.01);
}

#[test]
fn expressions_make_segments_uncertain() {
    let p = page("reprapfirmware", &[], "G1 X{move.axes[0].max} Y5");
    assert_eq!(ends(&p), [[0.0, 5.0, 0.0]]);
    assert!(p.segments[0].attributes.has(Attributes::UNCERTAIN));
}

#[test]
fn tools_are_kept_in_segments() {
    let p = page("marlin", &[], "T1\nG1 X1 E1");
    assert_eq!(p.segments[0].attributes.tool(), 1);
}
