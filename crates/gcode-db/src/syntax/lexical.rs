//! Case, whitespace, comments, line numbers and checksums.

use super::Configurable;
use crate::{merge_by_replace, merge_fields};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LetterCase {
    Insensitive,
    UppercaseOnly,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CaseRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commands: Option<Configurable<LetterCase>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Configurable<LetterCase>>,
    /// Prefix that marks a lowercase axis letter (`'` in RepRapFirmware).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lowercase_letter_escape: Option<char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(CaseRules {
    commands,
    parameters,
    lowercase_letter_escape,
    notes
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InsideWords {
    /// `G 1`, `X 10` are accepted.
    Allowed,
    /// All whitespace is removed before parsing (RS274NGC, grbl).
    Ignored,
    Forbidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BetweenWords {
    Optional,
    Required,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct WhitespaceRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub between_words: Option<BetweenWords>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub inside_words: Option<InsideWords>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub indentation_significant: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(WhitespaceRules {
    between_words,
    inside_words,
    indentation_significant,
    notes
});

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommentEnd {
    EndOfLine,
    Delimiter(String),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommentStyle {
    pub start: String,
    pub end: CommentEnd,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nested: bool,
    /// Build option or machine mode needed for this comment style.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub requires: Option<String>,
    /// Only valid in this context, e.g. "extended_commands".
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only_in: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Position {
    First,
    Anywhere,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct LineNumberRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub letter: Option<char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub position: Option<Position>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_value: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(LineNumberRules {
    supported,
    letter,
    position,
    max_value,
    notes
});

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChecksumAlgorithm {
    /// XOR of all bytes before `*` (RepRap).
    Xor8,
    Crc16,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ChecksumRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub supported: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub marker: Option<char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub algorithms: Option<Vec<ChecksumAlgorithm>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub requires_line_number: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(ChecksumRules {
    supported,
    marker,
    algorithms,
    requires_line_number,
    notes
});

merge_by_replace!(
    LetterCase,
    InsideWords,
    BetweenWords,
    CommentEnd,
    Position,
    ChecksumAlgorithm,
    CommentStyle,
);
