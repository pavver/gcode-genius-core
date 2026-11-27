//! How numbers are written.

use crate::{merge_by_replace, merge_fields};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CommaInNumber {
    /// Reading stops at the comma: `X10,5` is X10 (Marlin).
    TerminatesNumber,
    /// The command fails (Klipper).
    Error,
    /// Separates arguments (Klipper `CENTER=10,20` style values).
    ArgumentSeparator,
    /// Accepted as decimal separator.
    DecimalSeparator,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WithoutDecimalPoint {
    /// `X10` is 10 units.
    Units,
    /// `X10` is 10 x least input increment (0.001 mm): Fanuc without decimal point programming.
    LeastInputIncrement,
    /// Selected by a controller parameter.
    Configurable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Exponent {
    /// `E` always starts a new word (Marlin).
    None,
    /// `E` directly after a digit is an exponent: `X10E5` = 1e6 (RepRapFirmware).
    EAfterDigit,
    /// Any float syntax of the host language (Klipper uses Python `float()`).
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FractionInInteger {
    Truncated,
    Rounded,
    Error,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct NumberRules {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decimal_separator: Option<char>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub comma: Option<CommaInNumber>,
    /// `.5` is accepted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub leading_dot: Option<bool>,
    /// `5.` is accepted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub trailing_dot: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub without_decimal_point: Option<WithoutDecimalPoint>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exponent: Option<Exponent>,
    /// Accepted non-numeric values such as "inf", "nan".
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special_values: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hex: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plus_sign: Option<bool>,
    /// Digits after this count are ignored or lose precision.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_significant_digits: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fraction_in_integer: Option<FractionInInteger>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}
merge_fields!(NumberRules {
    decimal_separator,
    comma,
    leading_dot,
    trailing_dot,
    without_decimal_point,
    exponent,
    special_values,
    hex,
    plus_sign,
    max_significant_digits,
    fraction_in_integer,
    notes,
});

merge_by_replace!(
    CommaInNumber,
    WithoutDecimalPoint,
    Exponent,
    FractionInInteger,
);
