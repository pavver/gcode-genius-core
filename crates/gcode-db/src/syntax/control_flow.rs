//! Control-flow syntaxes (loops, conditions, subprograms).

use crate::merge_by_replace;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How blocks of a control-flow syntax are delimited.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BlockStyle {
    /// Block = following lines with deeper indentation (RepRapFirmware).
    Indentation,
    /// Explicit end keyword (`o100 endwhile`, `END1`, `ENDWHILE`).
    EndKeyword,
    /// Jumps to labels or sequence numbers (`GOTO`).
    Jumps,
}

/// A control-flow syntax known to the system. Defined globally (base layer);
/// dialects list the ids they support in [`Syntax::control_flow`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlFlowSyntax {
    pub name: String,
    pub description: String,
    pub block_style: Vec<BlockStyle>,
    /// Keyword forms, e.g. "if <expr>", "o<n> while [<expr>]".
    pub constructs: Vec<ControlFlowConstruct>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub variables: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expressions: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}
merge_by_replace!(ControlFlowSyntax);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstructKind {
    If,
    ElseIf,
    Else,
    EndIf,
    While,
    EndWhile,
    DoWhile,
    Repeat,
    EndRepeat,
    For,
    EndFor,
    Break,
    Continue,
    Goto,
    Label,
    SubroutineDefine,
    SubroutineEnd,
    Call,
    Return,
    Assign,
    Declare,
    Abort,
    Echo,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlFlowConstruct {
    pub kind: ConstructKind,
    /// Human-readable form, e.g. "while <expr>".
    pub form: String,
}

/// All control-flow syntaxes by id.
pub type ControlFlowSyntaxes = BTreeMap<String, ControlFlowSyntax>;
