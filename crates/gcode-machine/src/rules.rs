//! Machine rules of a dialect: how a line becomes commands and how modes combine.

use gcode_db::Dialect;
use gcode_db::syntax::{DuplicateParameters, ExtraCommands, ParameterWithoutValue};
use gcode_syntax::Options;

/// How G90/G91 and M82/M83 decide whether E is relative.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtruderDistance {
    /// G90/G91 set every axis including E and cancel M82/M83 (Marlin `gcode.h`,
    /// `set_relative_mode`, d3c269a332a20bbec554300eeff7c96af40874ed).
    FollowsLastMode,
    /// E is relative when G91 or M83 is active; G90 keeps M83 (Klipper
    /// `klippy/extras/gcode_move.py`, 7558e8c2f6f3f2ca4b5ff1ddd85d2b82f0c3881d).
    RelativeIfEither,
}

#[derive(Debug, Clone)]
pub struct MachineRules {
    pub(crate) extra_commands: ExtraCommands,
    pub(crate) duplicates: DuplicateParameters,
    pub(crate) without_value: ParameterWithoutValue,
    pub(crate) modal_motion: bool,
    /// The block delete switch is on: lines starting with `/` are skipped.
    pub(crate) block_delete: bool,
    pub(crate) extruder_distance: ExtruderDistance,
    /// `G92` without axes zeroes every axis (Klipper `cmd_G92`).
    pub(crate) g92_without_axes_zeroes: bool,
    /// Largest distance between an arc and its chords, in mm.
    pub arc_tolerance: f64,
}

impl MachineRules {
    pub fn new(dialect: &Dialect, options: &Options) -> Self {
        let syntax = &dialect.syntax;
        let extra_commands = syntax
            .commands_per_line
            .as_ref()
            .and_then(|c| c.extra_commands)
            .unwrap_or(ExtraCommands::TreatedAsParameters);
        let duplicates = syntax
            .duplicate_parameters
            .as_ref()
            .map_or(DuplicateParameters::LastWins, |d| options.resolve(d));
        let without_value = syntax
            .parameter_without_value
            .unwrap_or(ParameterWithoutValue::Flag);
        // RS274NGC words are modal by definition: axis words alone continue the motion.
        let modal_motion = options.feature(syntax.modal_motion.as_ref())
            || extra_commands == ExtraCommands::ModalGroupRules;
        let in_chain = |id: &str| dialect.chain.iter().any(|c| c == id);
        let klipper = in_chain("klipper");
        Self {
            extra_commands,
            duplicates,
            without_value,
            modal_motion,
            block_delete: options.is_enabled("block_delete"),
            // Verified for Marlin and Klipper only; other firmware uses the Marlin
            // behaviour until its source is checked.
            extruder_distance: if klipper {
                ExtruderDistance::RelativeIfEither
            } else {
                ExtruderDistance::FollowsLastMode
            },
            g92_without_axes_zeroes: klipper,
            arc_tolerance: 0.01,
        }
    }
}
