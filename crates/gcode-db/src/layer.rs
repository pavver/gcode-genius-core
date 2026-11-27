//! Layer metadata (`layer.ron`).

use crate::syntax::{ControlFlowSyntaxes, Syntax};
use crate::{merge_by_replace, merge_fields};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LayerKind {
    Base,
    Dialect,
    Firmware,
}

/// How the data of a layer was obtained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Confidence {
    /// Written from general knowledge; needs checking against real documentation.
    Unverified,
    /// Written by hand from documentation.
    Curated,
    /// Generated from or checked against official documentation.
    OfficialDocs,
    /// Checked against the firmware's parser source code.
    SourceCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MachineType {
    Fdm,
    CncMill,
    CncLathe,
    Laser,
    Plasma,
    PickAndPlace,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Source {
    pub name: String,
    pub url: String,
    /// Commit or version the data was taken from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<String>,
}

/// Commands of one modal group must not appear on the same line.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ModalGroup {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub codes: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
}
merge_fields!(ModalGroup {
    description,
    codes,
    default
});

/// A step of the order in which the words of one line are executed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExecutionStep {
    pub step: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub codes: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ErrorCode {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

/// What part of a layer was checked against which firmware version.
///
/// When the firmware changes, compare `files` between `ref` and the new commit:
/// only behaviour recorded here is known to be correct for `version`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Verification {
    /// What was verified, e.g. "syntax" or "commands".
    pub what: String,
    /// Firmware version (release, or branch with its version string).
    pub version: String,
    /// Repository or page the files come from.
    pub source: String,
    /// Files (paths in the repository) or page sections that were read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Exact commit, or "retrieved <date>" for unversioned pages.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub r#ref: Option<String>,
    /// Date of the check, YYYY-MM-DD.
    pub date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

merge_by_replace!(
    LayerKind,
    Confidence,
    MachineType,
    Source,
    ExecutionStep,
    ErrorCode,
    Verification
);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    pub id: String,
    pub name: String,
    pub kind: LayerKind,
    /// Id of the parent layer. `None` only for the base layer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version_range: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub machine_types: Option<Vec<MachineType>>,
    pub confidence: Confidence,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Source>,
    /// Firmware versions this layer was checked against (not inherited).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub verified: Vec<Verification>,
    #[serde(default)]
    pub syntax: Syntax,
    /// Modal groups by id, merged key by key with the parent's.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub modal_groups: BTreeMap<String, ModalGroup>,
    /// Replaces the parent's list when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_order: Option<Vec<ExecutionStep>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_codes: Option<Vec<ErrorCode>>,
    /// Global definitions of control-flow syntaxes (normally only in the base layer).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub control_flow_syntaxes: ControlFlowSyntaxes,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}
