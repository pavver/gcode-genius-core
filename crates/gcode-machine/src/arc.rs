//! G2/G3 arcs as chords within a tolerance.

use crate::interpreter::Param;
use crate::state::{MachineState, Plane, X, Y, Z};
use crate::{Attributes, Segment};
use std::f64::consts::TAU;

const MAX_CHORDS: f64 = 4096.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ArcWords {
    pub i: Param,
    pub j: Param,
    pub k: Param,
    pub r: Param,
}

fn point(p: &[f64; 4]) -> [f32; 3] {
    [p[X] as f32, p[Y] as f32, p[Z] as f32]
}

/// Chords of the arc from `state.position` to `target`. An arc without a usable
/// centre or radius is drawn as a straight line.
pub(crate) fn tessellate(
    tolerance: f64,
    state: &MachineState,
    target: [f64; 4],
    words: ArcWords,
    clockwise: bool,
    attributes: Attributes,
    out: &mut Vec<Segment>,
) {
    let (a0, a1, linear) = match state.plane {
        Plane::Xy => (X, Y, Z),
        Plane::Zx => (Z, X, Y),
        Plane::Yz => (Y, Z, X),
    };
    let scale = if state.inches { 25.4 } else { 1.0 };
    let start = state.position;
    let offset_word = |axis: usize| match axis {
        X => words.i,
        Y => words.j,
        _ => words.k,
    };
    let centre_on = |axis: usize| match offset_word(axis) {
        Param::Value(v) if state.arc_absolute => Some(v * scale + state.offset[axis]),
        Param::Value(v) => Some(start[axis] + v * scale),
        _ => None,
    };
    let centre = match (centre_on(a0), centre_on(a1)) {
        (None, None) => match words.r {
            Param::Value(r) => centre_from_radius(start, target, a0, a1, r * scale, clockwise),
            _ => None,
        },
        (c0, c1) => Some([c0.unwrap_or(start[a0]), c1.unwrap_or(start[a1])]),
    };
    let line = |out: &mut Vec<Segment>| {
        if target[..3] != start[..3] {
            out.push(Segment {
                end: point(&target),
                attributes,
            });
        }
    };
    let Some([c0, c1]) = centre else {
        return line(out);
    };
    let radius = (start[a0] - c0).hypot(start[a1] - c1);
    if !radius.is_finite() || radius < 1e-9 {
        return line(out);
    }
    let angle_start = (start[a1] - c1).atan2(start[a0] - c0);
    let angle_end = (target[a1] - c1).atan2(target[a0] - c0);
    let mut sweep = if clockwise {
        angle_start - angle_end
    } else {
        angle_end - angle_start
    };
    while sweep <= 1e-12 {
        sweep += TAU;
    }
    let step = if radius > tolerance {
        2.0 * (1.0 - tolerance / radius).acos()
    } else {
        sweep
    };
    let chords = (sweep / step).ceil().clamp(1.0, MAX_CHORDS) as u32;
    let direction = if clockwise { -1.0 } else { 1.0 };
    for n in 1..=chords {
        if n == chords {
            out.push(Segment {
                end: point(&target),
                attributes,
            });
            break;
        }
        let t = f64::from(n) / f64::from(chords);
        let angle = angle_start + direction * sweep * t;
        let mut p = start;
        p[a0] = c0 + radius * angle.cos();
        p[a1] = c1 + radius * angle.sin();
        p[linear] = start[linear] + (target[linear] - start[linear]) * t;
        out.push(Segment {
            end: point(&p),
            attributes,
        });
    }
}

/// Centre of an `R` arc: positive R takes the shorter arc, negative the longer one.
fn centre_from_radius(
    start: [f64; 4],
    end: [f64; 4],
    a0: usize,
    a1: usize,
    r: f64,
    clockwise: bool,
) -> Option<[f64; 2]> {
    let (d0, d1) = (end[a0] - start[a0], end[a1] - start[a1]);
    let chord = d0.hypot(d1);
    if chord < 1e-12 || !r.is_finite() || r == 0.0 {
        return None;
    }
    let h = (r * r - chord * chord / 4.0).max(0.0).sqrt();
    // Unit vector to the left of the chord direction.
    let (l0, l1) = (-d1 / chord, d0 / chord);
    let side = if clockwise { -1.0 } else { 1.0 } * r.signum();
    let (m0, m1) = (start[a0] + d0 / 2.0, start[a1] + d1 / 2.0);
    Some([m0 + side * l0 * h, m1 + side * l1 * h])
}
