//! Layered G-code database.
//!
//! The data lives in `data/` as RON files, one directory per layer:
//!
//! ```text
//! data/
//!   base/                 common to every dialect
//!   dialects/reprap/      3D printer family        (extends base)
//!   dialects/rs274ngc/    CNC family               (extends base)
//!   firmware/marlin/      a concrete firmware      (extends reprap)
//! ```
//!
//! Each layer directory has `layer.ron` ([`Layer`]: metadata and syntax rules) and
//! optionally `commands.ron` and `overrides.ron` ([`CommandsFile`]). A layer only
//! states what differs from its parent; [`Database::resolve`] applies the chain.
//! See [`merge`] and [`Command::merge_from`] for the merge rules.

pub mod database;
pub mod layer;
pub mod merge;
pub mod model;
pub mod syntax;

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/embedded.rs"));
}

pub use database::{Database, Dialect, Error, LayerData, to_ron};
pub use layer::{Confidence, Layer, LayerKind};
pub use model::{
    CodesFile, Command, CommandKind, CommandsFile, Parameter, Setting, Value, ValueType,
};
pub use syntax::Syntax;

/// Normalizes a command code: `G000` -> `G0`, `m862.3` -> `M862.3`, `g01.1` -> `G1.1`.
/// Extended command names are returned unchanged (trimmed).
pub fn canonical_code(code: &str) -> String {
    let code = code.trim();
    let bytes = code.as_bytes();
    let is_word = bytes.len() >= 2
        && bytes[0].is_ascii_alphabetic()
        && code[1..].split_once('.').map_or_else(
            || code[1..].bytes().all(|b| b.is_ascii_digit()),
            |(int, frac)| {
                !int.is_empty()
                    && int.bytes().all(|b| b.is_ascii_digit())
                    && !frac.is_empty()
                    && frac.bytes().all(|b| b.is_ascii_digit())
            },
        );
    if !is_word {
        return code.to_string();
    }
    let letter = (bytes[0] as char).to_ascii_uppercase();
    let (int, frac) = match code[1..].split_once('.') {
        Some((int, frac)) => (int, Some(frac)),
        None => (&code[1..], None),
    };
    let int = int.trim_start_matches('0');
    let int = if int.is_empty() { "0" } else { int };
    match frac {
        // The subcode is not a fraction: M862.30 and M862.3 are different commands.
        Some(frac) => format!("{letter}{int}.{frac}"),
        None => format!("{letter}{int}"),
    }
}

/// Order of codes: by letter, number, subcode; extended command names last, alphabetically.
pub fn compare_codes(a: &str, b: &str) -> std::cmp::Ordering {
    fn key(code: &str) -> (u8, char, u64, i64, &str) {
        let mut chars = code.chars();
        if let Some(letter) = chars.next() {
            let rest = chars.as_str();
            let (int, frac) = rest.split_once('.').unwrap_or((rest, ""));
            if let Ok(number) = int.parse::<u64>() {
                let sub = if frac.is_empty() {
                    -1
                } else {
                    frac.parse().unwrap_or(-1)
                };
                return (0, letter, number, sub, "");
            }
        }
        (1, ' ', 0, 0, code)
    }
    key(a).cmp(&key(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_codes() {
        assert_eq!(canonical_code("G000"), "G0");
        assert_eq!(canonical_code("g01"), "G1");
        assert_eq!(canonical_code("M862.30"), "M862.30");
        assert_eq!(canonical_code("G038.2"), "G38.2");
        assert_eq!(canonical_code("SET_FAN_SPEED"), "SET_FAN_SPEED");
        assert_eq!(canonical_code("T"), "T");
    }

    #[test]
    fn code_order() {
        let mut codes = vec![
            "M104",
            "G10",
            "G2",
            "G1",
            "G38.2",
            "G38",
            "PRINT_START",
            "M3",
        ];
        codes.sort_by(|a, b| compare_codes(a, b));
        assert_eq!(
            codes,
            [
                "G1",
                "G2",
                "G10",
                "G38",
                "G38.2",
                "M3",
                "M104",
                "PRINT_START"
            ]
        );
    }
}
