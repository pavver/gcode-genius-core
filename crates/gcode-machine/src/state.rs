//! Machine state between lines.

pub const X: usize = 0;
pub const Y: usize = 1;
pub const Z: usize = 2;
pub const E: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Plane {
    Xy,
    Zx,
    Yz,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Rapid,
    Linear,
    ArcClockwise,
    ArcCounterClockwise,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MachineState {
    /// Machine position of X, Y, Z in mm, and the logical E position.
    ///
    /// E is kept logical (G92 E0 sets it to 0) so that the state after a
    /// G92 E0 does not depend on the extrusion before it, and an edit stops
    /// changing the following pages there.
    pub position: [f64; 4],
    /// Work offset set by G92 for X, Y, Z: logical = machine - offset. E is unused.
    pub offset: [f64; 4],
    /// G90 (true) / G91.
    pub absolute: bool,
    /// M82 (Some(true)) / M83 (Some(false)); `None` when not given since the last G90/G91.
    pub extruder_absolute: Option<bool>,
    /// G90.1: arc centres are absolute.
    pub arc_absolute: bool,
    pub inches: bool,
    pub plane: Plane,
    pub motion: Option<Motion>,
    /// Feed rate in units per minute.
    pub feed: f64,
    pub tool: u16,
}

impl Default for MachineState {
    fn default() -> Self {
        Self {
            position: [0.0; 4],
            offset: [0.0; 4],
            absolute: true,
            extruder_absolute: None,
            arc_absolute: false,
            inches: false,
            plane: Plane::Xy,
            motion: None,
            feed: 0.0,
            tool: 0,
        }
    }
}

impl MachineState {
    pub fn point(&self) -> [f32; 3] {
        [
            self.position[X] as f32,
            self.position[Y] as f32,
            self.position[Z] as f32,
        ]
    }
}
