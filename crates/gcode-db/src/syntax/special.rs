//! Special characters: block delete, program delimiter and realtime commands.

use crate::{merge_by_replace, merge_fields};
use serde::{Deserialize, Serialize};

/// What a controller does with a special character such as block delete `/` or the
/// program delimiter `%`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CharacterBehavior {
    /// Has its documented meaning (skip the line when block delete is on, start/end the program).
    Supported,
    /// Removed before parsing; the rest of the line runs normally.
    Ignored,
    /// The line is rejected.
    Error,
}
merge_by_replace!(CharacterBehavior);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct SpecialCharacter {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub character: Option<char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub behavior: Option<CharacterBehavior>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(SpecialCharacter {
    character,
    behavior,
    notes
});

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RealtimeCommand {
    /// The character, e.g. "?" or "0x18".
    pub character: String,
    pub action: String,
}
merge_by_replace!(RealtimeCommand);

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RealtimeCommands {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Vec<RealtimeCommand>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(RealtimeCommands { commands, notes });
