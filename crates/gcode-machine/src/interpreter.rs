//! Runs the words of one line through the machine state.

use crate::arc::{ArcWords, tessellate};
use crate::rules::{ExtruderDistance, MachineRules};
use crate::state::{E, MachineState, Motion, Plane, X, Y, Z};
use crate::{Attributes, Segment, SegmentKind};
use gcode_db::syntax::{DuplicateParameters, ExtraCommands, ParameterWithoutValue};
use gcode_syntax::{Flags, LineTokens, TokenKind};

#[derive(Debug, Clone, Copy)]
struct Word {
    letter: u8,
    value: Option<f64>,
    flags: Flags,
}

impl Word {
    fn is_command(&self) -> bool {
        matches!(self.letter, b'G' | b'M' | b'T') && self.value.is_some()
    }
}

/// The value of a parameter after the duplicate and no-value rules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Param {
    Absent,
    /// Present without a usable number (`G28 X`, a string).
    Flag,
    Value(f64),
    /// An expression: the value is known only when the program runs.
    Unknown,
}

pub(crate) struct Params<'a> {
    words: &'a [Word],
    skip: Option<usize>,
    rules: &'a MachineRules,
}

impl Params<'_> {
    pub(crate) fn get(&self, letter: u8) -> Param {
        let mut found = self
            .words
            .iter()
            .enumerate()
            .filter(|&(i, w)| Some(i) != self.skip && w.letter == letter)
            .map(|(_, w)| w);
        let first = found.next();
        let word = match self.rules.duplicates {
            DuplicateParameters::LastWins => found.next_back().or(first),
            _ => first,
        };
        let Some(word) = word else {
            return Param::Absent;
        };
        if word.flags.contains(Flags::EXPRESSION_VALUE) {
            return Param::Unknown;
        }
        match word.value {
            Some(value) => Param::Value(value),
            None if word.flags.contains(Flags::STRING_VALUE) => Param::Flag,
            None if self.rules.without_value == ParameterWithoutValue::Zero => Param::Value(0.0),
            None => Param::Flag,
        }
    }

    fn any_axis(&self) -> bool {
        b"XYZE".iter().any(|&l| self.get(l) != Param::Absent)
    }
}

/// Executes lines. Keeps a word buffer so that no line allocates.
pub struct Interpreter<'r> {
    rules: &'r MachineRules,
    words: Vec<Word>,
}

impl<'r> Interpreter<'r> {
    pub fn new(rules: &'r MachineRules) -> Self {
        Self {
            rules,
            words: Vec::new(),
        }
    }

    pub fn run_line(
        &mut self,
        state: &mut MachineState,
        line: LineTokens<'_>,
        out: &mut Vec<Segment>,
    ) {
        self.words.clear();
        for (token, value) in line.iter() {
            match token.kind {
                TokenKind::Word => self.words.push(Word {
                    letter: token.letter,
                    value,
                    flags: token.flags,
                }),
                TokenKind::BlockDelete if self.rules.block_delete => return,
                // Control flow, extended and system commands do not move the tool here.
                TokenKind::Keyword | TokenKind::ExtendedCommand | TokenKind::System => return,
                _ => {}
            }
        }
        if self.words.is_empty() || self.rejected() {
            return;
        }
        let words = std::mem::take(&mut self.words);
        match self.rules.extra_commands {
            ExtraCommands::ExecutedInOrder => {
                let mut start = 0;
                for i in 1..=words.len() {
                    if i == words.len() || words[i].is_command() {
                        let group = &words[start..i];
                        let (command, skip) = match group.first() {
                            Some(w) if w.is_command() => (Some(*w), Some(0)),
                            _ => (None, None),
                        };
                        self.execute(state, command, self.params(group, skip), out);
                        start = i;
                    }
                }
            }
            ExtraCommands::ModalGroupRules => self.execute_modal_line(state, &words, out),
            ExtraCommands::TreatedAsParameters | ExtraCommands::Error => {
                let commands = words.iter().filter(|w| w.is_command()).count();
                if commands > 1 && self.rules.extra_commands == ExtraCommands::Error {
                    self.words = words;
                    return;
                }
                let index = words.iter().position(Word::is_command);
                let command = index.map(|i| words[i]);
                self.execute(state, command, self.params(&words, index), out);
            }
        }
        self.words = words;
    }

    fn params<'a>(&'a self, words: &'a [Word], skip: Option<usize>) -> Params<'a> {
        Params {
            words,
            skip,
            rules: self.rules,
        }
    }

    /// A line the firmware rejects as a whole does nothing.
    fn rejected(&self) -> bool {
        let words = &self.words;
        let without_value = self.rules.without_value == ParameterWithoutValue::Error
            && words.iter().any(|w| {
                w.value.is_none()
                    && !w.flags.contains(Flags::STRING_VALUE)
                    && !w.flags.contains(Flags::EXPRESSION_VALUE)
            });
        let duplicate = self.rules.duplicates == DuplicateParameters::Error
            && words.iter().enumerate().any(|(i, w)| {
                !w.is_command()
                    && words[i + 1..]
                        .iter()
                        .any(|o| !o.is_command() && o.letter == w.letter)
            });
        without_value || duplicate
    }

    fn execute(
        &self,
        state: &mut MachineState,
        command: Option<Word>,
        params: Params<'_>,
        out: &mut Vec<Segment>,
    ) {
        let Some(command) = command else {
            match state.motion {
                Some(motion) if self.rules.modal_motion && params.any_axis() => {
                    self.motion(state, motion, &params, out);
                }
                _ => set_feed(state, &params),
            }
            return;
        };
        let value = command.value.unwrap_or_default();
        let code = (value * 10.0).round() as i64;
        match (command.letter, code) {
            (b'T', _) => state.tool = value.clamp(0.0, f64::from(u16::MAX)) as u16,
            (b'G', 0) => self.motion(state, Motion::Rapid, &params, out),
            (b'G', 10) => self.motion(state, Motion::Linear, &params, out),
            (b'G', 20) => self.motion(state, Motion::ArcClockwise, &params, out),
            (b'G', 30) => self.motion(state, Motion::ArcCounterClockwise, &params, out),
            (b'G', 280) => home(state, &params),
            (b'G', 920) => self.set_position(state, &params),
            (b'G', _) => self.set_mode(state, code),
            (b'M', 820) => state.extruder_absolute = Some(true),
            (b'M', 830) => state.extruder_absolute = Some(false),
            _ => {}
        }
    }

    /// Modes that change no position: plane, units, distance.
    fn set_mode(&self, state: &mut MachineState, code: i64) {
        match code {
            170 => state.plane = Plane::Xy,
            180 => state.plane = Plane::Zx,
            190 => state.plane = Plane::Yz,
            200 => state.inches = true,
            210 => state.inches = false,
            900 | 910 => {
                state.absolute = code == 900;
                if self.rules.extruder_distance == ExtruderDistance::FollowsLastMode {
                    state.extruder_absolute = None;
                }
            }
            901 => state.arc_absolute = true,
            911 => state.arc_absolute = false,
            _ => {}
        }
    }

    /// RS274NGC: all commands of the line share its words and run in execution order.
    fn execute_modal_line(&self, state: &mut MachineState, words: &[Word], out: &mut Vec<Segment>) {
        let params = self.params(words, None);
        let codes: Vec<(u8, i64, f64)> = words
            .iter()
            .filter(|w| w.is_command())
            .map(|w| {
                let value = w.value.unwrap_or_default();
                (w.letter, (value * 10.0).round() as i64, value)
            })
            .collect();
        for &(letter, code, value) in &codes {
            if letter == b'T' {
                state.tool = value.clamp(0.0, f64::from(u16::MAX)) as u16;
            } else if letter == b'G' && !matches!(code, 0 | 10 | 20 | 30 | 280 | 920) {
                self.set_mode(state, code);
            }
        }
        set_feed(state, &params);
        // Commands that use the axis words instead of a motion.
        if codes.iter().any(|&(l, c, _)| l == b'G' && c == 280) {
            return home(state, &params);
        }
        if codes.iter().any(|&(l, c, _)| l == b'G' && c == 920) {
            return self.set_position(state, &params);
        }
        let motion = codes
            .iter()
            .rev()
            .find_map(|&(letter, code, _)| match (letter, code) {
                (b'G', 0) => Some(Motion::Rapid),
                (b'G', 10) => Some(Motion::Linear),
                (b'G', 20) => Some(Motion::ArcClockwise),
                (b'G', 30) => Some(Motion::ArcCounterClockwise),
                _ => None,
            });
        match motion.or(state.motion) {
            Some(motion) if params.any_axis() => self.motion(state, motion, &params, out),
            Some(motion) if codes.iter().any(|&(l, _, _)| l == b'G') => state.motion = Some(motion),
            _ => {}
        }
    }

    fn e_relative(&self, state: &MachineState) -> bool {
        match self.rules.extruder_distance {
            ExtruderDistance::FollowsLastMode => !state.extruder_absolute.unwrap_or(state.absolute),
            ExtruderDistance::RelativeIfEither => {
                !state.absolute || state.extruder_absolute == Some(false)
            }
        }
    }

    fn motion(
        &self,
        state: &mut MachineState,
        motion: Motion,
        params: &Params<'_>,
        out: &mut Vec<Segment>,
    ) {
        let scale = if state.inches { 25.4 } else { 1.0 };
        let mut target = state.position;
        let mut flags = 0;
        let e_relative = self.e_relative(state);
        for (axis, letter) in [(X, b'X'), (Y, b'Y'), (Z, b'Z'), (E, b'E')] {
            match params.get(letter) {
                Param::Value(v) => {
                    let relative = if axis == E {
                        e_relative
                    } else {
                        !state.absolute
                    };
                    target[axis] = if relative {
                        state.position[axis] + v * scale
                    } else if axis == E {
                        v * scale
                    } else {
                        v * scale + state.offset[axis]
                    };
                }
                Param::Unknown => flags |= Attributes::UNCERTAIN,
                Param::Absent | Param::Flag => {}
            }
        }
        set_feed(state, params);
        let kind = match motion {
            Motion::Rapid => SegmentKind::Rapid,
            _ if target[E] > state.position[E] => SegmentKind::Extrude,
            _ => SegmentKind::Feed,
        };
        match motion {
            Motion::ArcClockwise | Motion::ArcCounterClockwise => {
                let arc = ArcWords {
                    i: params.get(b'I'),
                    j: params.get(b'J'),
                    k: params.get(b'K'),
                    r: params.get(b'R'),
                };
                let clockwise = motion == Motion::ArcClockwise;
                let attributes = Attributes::new(kind, state.tool, flags | Attributes::ARC);
                tessellate(
                    self.rules.arc_tolerance,
                    state,
                    target,
                    arc,
                    clockwise,
                    attributes,
                    out,
                );
            }
            _ => {
                if target[..3] != state.position[..3] {
                    out.push(Segment {
                        end: [target[X] as f32, target[Y] as f32, target[Z] as f32],
                        attributes: Attributes::new(kind, state.tool, flags),
                    });
                }
            }
        }
        state.position = target;
        state.motion = Some(motion);
    }

    fn set_position(&self, state: &mut MachineState, params: &Params<'_>) {
        let scale = if state.inches { 25.4 } else { 1.0 };
        let mut any = false;
        for (axis, letter) in [(X, b'X'), (Y, b'Y'), (Z, b'Z'), (E, b'E')] {
            if let Param::Value(v) = params.get(letter) {
                if axis == E {
                    state.position[E] = v * scale;
                } else {
                    state.offset[axis] = state.position[axis] - v * scale;
                }
                any = true;
            }
        }
        if !any && self.rules.g92_without_axes_zeroes {
            for axis in [X, Y, Z] {
                state.offset[axis] = state.position[axis];
            }
            state.position[E] = 0.0;
        }
    }
}

fn set_feed(state: &mut MachineState, params: &Params<'_>) {
    if let Param::Value(f) = params.get(b'F') {
        state.feed = f;
    }
}

/// G28: the listed axes (all when none is listed) go to machine zero.
fn home(state: &mut MachineState, params: &Params<'_>) {
    let axes = [(X, b'X'), (Y, b'Y'), (Z, b'Z')];
    let none_listed = axes.iter().all(|&(_, l)| params.get(l) == Param::Absent);
    for (axis, letter) in axes {
        if none_listed || params.get(letter) != Param::Absent {
            state.position[axis] = 0.0;
        }
    }
}
