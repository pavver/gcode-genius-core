//! Toolpath segments in the renderer's line-buffer layout.

/// One straight piece of the toolpath. It starts at the previous segment's end
/// (or the page start) and ends at `end`; 16 bytes, ready for a GPU buffer.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Segment {
    pub end: [f32; 3],
    pub attributes: Attributes,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum SegmentKind {
    /// G0.
    Rapid = 0,
    /// A feed move that does not extrude: cutting on a CNC, travel on a printer.
    Feed = 1,
    /// A feed move that extrudes.
    Extrude = 2,
}

/// Packed attributes: kind (bits 0-3), flags (bits 4-7), tool (bits 8-23).
#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Attributes(pub u32);

impl Attributes {
    /// The segment is a chord of an arc.
    pub const ARC: u32 = 1 << 4;
    /// An axis value was an expression that is known only when the program runs.
    pub const UNCERTAIN: u32 = 1 << 5;

    pub fn new(kind: SegmentKind, tool: u16, flags: u32) -> Self {
        Self(kind as u32 | (flags & 0xF0) | (u32::from(tool) << 8))
    }

    pub fn kind(self) -> SegmentKind {
        match self.0 & 0xF {
            0 => SegmentKind::Rapid,
            2 => SegmentKind::Extrude,
            _ => SegmentKind::Feed,
        }
    }

    pub fn tool(self) -> u16 {
        ((self.0 >> 8) & 0xFFFF) as u16
    }

    pub fn has(self, flag: u32) -> bool {
        self.0 & flag != 0
    }
}
