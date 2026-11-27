//! Commands and their parameters.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueType {
    Float,
    Int,
    /// 0/1, or a flag without value meaning true.
    Bool,
    /// The letter alone, without a value.
    Flag,
    String,
    Char,
    Hex,
    /// One of the listed values (see [`Value::value`]).
    Enum,
    Expression,
    Any,
}

/// One accepted form of a parameter value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Value {
    #[serde(rename = "type")]
    pub kind: ValueType,
    /// Placeholder name, e.g. "temp" in `S<temp>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// For [`ValueType::Enum`]: the accepted value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// The value is a list of items of `kind` joined by this character
    /// (RepRapFirmware `E0:1:2`, Klipper `1,2,3`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub list_separator: Option<char>,
}

impl Value {
    pub fn of(kind: ValueType) -> Self {
        Self {
            kind,
            name: None,
            value: None,
            description: None,
            unit: None,
            min: None,
            max: None,
            default: None,
            since: None,
            list_separator: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Parameter {
    /// Letter (`X`) or, for extended commands, key name (`SPEED`).
    pub name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub values: Option<Vec<Value>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    /// Build options (or machine modes) that must be enabled.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<String>,
    /// Removes an inherited parameter.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unsupported: bool,
}

impl Parameter {
    fn merge_from(&mut self, child: Parameter) {
        macro_rules! take {
            ($($f:ident),*) => { $( if child.$f.is_some() { self.$f = child.$f; } )* };
        }
        take!(
            optional,
            description,
            values,
            since,
            until,
            requires,
            deprecated
        );
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConstraintRule {
    /// All listed parameters must be present.
    Require,
    /// At least one of the listed parameters must be present.
    RequireOne,
    /// At most one of the listed parameters may be present.
    MutuallyExclusive,
    /// If one is present, all must be present.
    RequiresTogether,
    /// At least one axis word must be present.
    AtLeastOneAxis,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Constraint {
    pub rule: ConstraintRule,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArgumentKind {
    /// Free text to the end of the line (M117 message).
    Text,
    /// A file path (M23).
    Path,
    QuotedString,
}

/// Free-text argument that follows the parameters.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Argument {
    #[serde(rename = "type")]
    pub kind: ArgumentKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub optional: Option<bool>,
    /// Characters around the argument, e.g. `!` and `#` in Marlin `M32 !/path#`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delimiters: Option<(char, char)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Example {
    pub code: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// An alternative definition of a command, e.g. selected by a build option
/// (Marlin G29 for bilinear leveling vs. UBL).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Variant {
    pub id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<Constraint>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Example>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommandKind {
    /// Letter + number word (G1, M104, M862.3).
    #[default]
    Gcode,
    /// Named command (Klipper `SET_FAN_SPEED`).
    Extended,
    /// Controller system command outside G-code (grbl `$H`, `$J=...`).
    System,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct Command {
    /// Canonical code (`G0`, `M862.3`, `T`) or extended command name (`SET_FAN_SPEED`).
    pub code: String,
    #[serde(skip_serializing_if = "is_default")]
    pub kind: CommandKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub modal_group: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub until: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deprecated: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub experimental: Option<bool>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<Parameter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub argument: Option<Argument>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub constraints: Option<Vec<Constraint>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub variants: Option<Vec<Variant>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub related: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub examples: Option<Vec<Example>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Drop the inherited definition instead of merging into it.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub replace: bool,
    /// The command is not available in this layer (removes it from the inherited set).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unsupported: bool,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

impl Command {
    /// Applies a child layer's definition of the same command.
    /// Fields set by the child replace the parent's; parameters are merged by name.
    pub fn merge_from(&mut self, child: Command) {
        debug_assert_eq!(self.code, child.code);
        if child.replace {
            *self = Command {
                replace: false,
                ..child
            };
            return;
        }
        if child.kind != CommandKind::default() {
            self.kind = child.kind;
        }
        macro_rules! take {
            ($($f:ident),*) => { $( if child.$f.is_some() { self.$f = child.$f; } )* };
        }
        take!(
            title,
            description,
            group,
            modal_group,
            since,
            until,
            requires,
            deprecated,
            experimental,
            argument,
            constraints,
            variants,
            related,
            examples,
            notes,
            url
        );
        for parameter in child.parameters {
            let existing = self
                .parameters
                .iter()
                .position(|p| p.name == parameter.name);
            match (existing, parameter.unsupported) {
                (Some(index), true) => {
                    self.parameters.remove(index);
                }
                (Some(index), false) => self.parameters[index].merge_from(parameter),
                (None, true) => {}
                (None, false) => self.parameters.push(parameter),
            }
        }
    }

    pub fn parameter(&self, name: &str) -> Option<&Parameter> {
        self.parameters
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(name))
    }
}

/// Contents of a `commands.ron` / `overrides.ron` file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CommandsFile {
    /// Set when the file is produced by an importer. Such a file is not edited by hand:
    /// corrections go into `overrides.ron` of the same layer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated: Option<Generated>,
    pub commands: Vec<Command>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Generated {
    pub by: String,
    pub from: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<String>,
}

/// One setting of the controller (grbl `$32=1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    pub code: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// `codes.ron`: generated error, alarm and setting codes of a layer.
/// Each non-empty list replaces the inherited one.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CodesFile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generated: Option<Generated>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub error_codes: Vec<crate::layer::ErrorCode>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub alarm_codes: Vec<crate::layer::ErrorCode>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub settings: Vec<Setting>,
}
