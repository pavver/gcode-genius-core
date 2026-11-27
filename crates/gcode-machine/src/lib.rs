//! Machine model: runs tokens of lines in order and produces toolpath segments.
//!
//! The pass is sequential (G90/G91, G92 and tool changes depend on everything
//! before), but works chunk by chunk: a [`Page`] holds the segments of one
//! token chunk with the state at its start and end, so an edit only reruns the
//! pages until the state is the same as before.

mod arc;
mod interpreter;
mod page;
mod rules;
mod segment;
mod state;

pub use interpreter::Interpreter;
pub use page::Page;
pub use rules::{ExtruderDistance, MachineRules};
pub use segment::{Attributes, Segment, SegmentKind};
pub use state::{MachineState, Motion, Plane};
