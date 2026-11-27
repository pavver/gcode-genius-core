//! Lexical and grammatical rules of a G-code dialect.
//!
//! Every field is optional: a layer only states what differs from its parent.

use crate::merge::Merge;
use crate::{merge_by_replace, merge_fields};
use serde::{Deserialize, Serialize};

mod control_flow;
mod lexical;
mod numbers;
mod special;
mod structure;

pub use control_flow::*;
pub use lexical::*;
pub use numbers::*;
pub use special::*;
pub use structure::*;

/// A value that may depend on a firmware build option or machine mode,
/// e.g. Marlin's `FASTER_GCODE_PARSER` changes which duplicate parameter wins.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Configurable<T> {
    Fixed(T),
    Depends {
        requires: String,
        enabled: T,
        disabled: T,
    },
}

impl<T> Merge for Configurable<T> {
    fn merge_from(&mut self, child: Self) {
        *self = child;
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Syntax {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub case: Option<CaseRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub whitespace: Option<WhitespaceRules>,
    /// Replaces the inherited list as a whole.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comments: Option<Vec<CommentStyle>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escape_character: Option<char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub line_number: Option<LineNumberRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub checksum: Option<ChecksumRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub block_delete: Option<SpecialCharacter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program_delimiter: Option<SpecialCharacter>,
    /// Letter of program numbers (`O1000`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub program_number: Option<char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_line_length: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub numbers: Option<NumberRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands_per_line: Option<CommandsPerLine>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplicate_parameters: Option<Configurable<DuplicateParameters>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameter_without_value: Option<ParameterWithoutValue>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modal_motion: Option<Feature>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tool_word: Option<ToolWord>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub strings: Option<StringRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_arguments: Option<TextArguments>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expressions: Option<ExpressionRules>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extended_commands: Option<ExtendedCommands>,
    /// Ids of the control-flow syntaxes (see [`ControlFlowSyntax`]) this dialect supports.
    /// Any other known syntax is still recognized and reported as unsupported.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub control_flow: Option<Vec<String>>,
    /// Characters acted on as soon as they are received, anywhere in the stream
    /// (grbl `?`, `~`, `!`), so they never reach the line parser.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub realtime_commands: Option<RealtimeCommands>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
}
merge_fields!(Syntax {
    case,
    whitespace,
    comments,
    escape_character,
    line_number,
    checksum,
    block_delete,
    program_delimiter,
    program_number,
    max_line_length,
    numbers,
    commands_per_line,
    duplicate_parameters,
    parameter_without_value,
    modal_motion,
    tool_word,
    strings,
    text_arguments,
    expressions,
    extended_commands,
    control_flow,
    realtime_commands,
    notes,
});

merge_by_replace!(char);
