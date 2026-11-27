//! Commands and parameters on a line, strings, text arguments, expressions and extended commands.

use crate::{merge_by_replace, merge_fields};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExtraCommands {
    /// Each command runs in turn, as if on its own line (RepRapFirmware).
    ExecutedInOrder,
    /// Allowed when from different modal groups; run in `execution_order` (RS274NGC).
    ModalGroupRules,
    /// Only the first command runs, later command words become parameters (Marlin, Klipper).
    TreatedAsParameters,
    Error,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CommandsPerLine {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub extra_commands: Option<ExtraCommands>,
    /// Putting each command on its own line keeps the behaviour.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub split_is_safe: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(CommandsPerLine {
    extra_commands,
    split_is_safe,
    notes
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DuplicateParameters {
    FirstWins,
    LastWins,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterWithoutValue {
    Flag,
    Zero,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ToolWord {
    /// `Tn` changes the tool immediately (3D printers).
    SelectAndChange,
    /// `Tn` only prepares the tool, `M6` changes it (CNC).
    Preselect,
}

/// A feature that may need a build option.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Feature {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(Feature {
    supported,
    requires,
    notes
});

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct StringRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quote: Option<char>,
    /// How a quote is written inside a string, e.g. `""` (doubled) or `\"`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub escape: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(StringRules {
    supported,
    quote,
    escape,
    requires,
    notes
});

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct TextArguments {
    /// Commands whose arguments are free text (messages, file names).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(TextArguments { commands, notes });

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ExpressionRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub open: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub close: Option<String>,
    /// Variable syntax, e.g. "#1, #<name>".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variables: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(ExpressionRules {
    supported,
    open,
    close,
    variables,
    notes
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Quoting {
    /// Shell-style quoting (Klipper uses `shlex`).
    Shell,
    None,
}
merge_by_replace!(Quoting);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ExtendedCommands {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<bool>,
    /// Regex of a command name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name_pattern: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quoting: Option<Quoting>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(ExtendedCommands {
    supported,
    name_pattern,
    quoting,
    notes
});

merge_by_replace!(
    ExtraCommands,
    DuplicateParameters,
    ParameterWithoutValue,
    ToolWord,
);
