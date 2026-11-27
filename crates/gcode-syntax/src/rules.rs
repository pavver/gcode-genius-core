//! Lexer rules compiled from a resolved dialect, so that the hot loop reads
//! plain fields instead of the database model.

use crate::Options;
use gcode_db::Dialect;
use gcode_db::syntax::{
    CharacterBehavior, CommaInNumber, CommentEnd, Exponent, InsideWords, LetterCase, Position,
};

#[derive(Debug, Clone)]
pub(crate) struct CommentRule {
    pub start: Vec<u8>,
    /// `None` = to the end of the line.
    pub end: Option<Vec<u8>>,
    pub nested: bool,
    /// Only on extended-command lines (Klipper `#`).
    pub extended_only: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct NumberRules {
    pub comma: CommaInNumber,
    pub exponent: Exponent,
    pub leading_dot: bool,
    pub trailing_dot: bool,
    pub plus_sign: bool,
    /// Lowercase names such as "inf", longest first.
    pub special_values: Vec<Vec<u8>>,
    /// Whitespace is removed before parsing (RS274NGC): `1 0` is 10.
    pub spaces_inside: bool,
}

#[derive(Debug, Clone)]
pub(crate) struct StringRules {
    pub quote: u8,
    /// `""` inside a string is one quote (RepRapFirmware).
    pub doubled_quote: bool,
    /// `\"` inside a string is one quote (Marlin).
    pub backslash: bool,
}

/// Lexer rules of one dialect.
#[derive(Debug, Clone)]
pub struct Rules {
    pub(crate) commands_case_insensitive: bool,
    pub(crate) parameters_case_insensitive: bool,
    pub(crate) lowercase_escape: Option<u8>,
    pub(crate) inside_words: InsideWords,
    pub(crate) comments: Vec<CommentRule>,
    pub(crate) line_number: Option<(u8, Position)>,
    pub(crate) checksum: Option<u8>,
    pub(crate) block_delete: Option<u8>,
    pub(crate) program_delimiter: Option<u8>,
    pub(crate) program_letter: Option<u8>,
    pub(crate) numbers: NumberRules,
    pub(crate) strings: Option<StringRules>,
    /// Commands whose rest of line is text: (letter, code x 10).
    pub(crate) text_commands: Vec<(u8, u32)>,
    /// Extended commands whose rest of line is text (`RESPOND`).
    pub(crate) text_extended: Vec<String>,
    pub(crate) expression: Option<(Vec<u8>, Vec<u8>)>,
    pub(crate) variable_prefix: Option<u8>,
    pub(crate) extended_commands: bool,
    /// Keywords that start a control-flow line (`while`, `if`).
    pub(crate) line_keywords: Vec<String>,
    /// Keywords after an O-word (`sub`, `endwhile`).
    pub(crate) o_keywords: Vec<String>,
}

fn byte(c: char) -> Option<u8> {
    u8::try_from(c).ok().filter(u8::is_ascii)
}

/// "M117" -> (b'M', 1170); "G38.2" -> (b'G', 382).
pub(crate) fn code_key(code: &str) -> Option<(u8, u32)> {
    let mut chars = code.chars();
    let letter = byte(chars.next()?)?.to_ascii_uppercase();
    let number: f64 = chars.as_str().parse().ok()?;
    let tenths = (number * 10.0).round();
    (tenths >= 0.0 && tenths < f64::from(u32::MAX)).then_some((letter, tenths as u32))
}

impl Rules {
    pub fn new(dialect: &Dialect, options: &Options) -> Self {
        let syntax = &dialect.syntax;
        let case = syntax.case.clone().unwrap_or_default();
        let insensitive = |c: &Option<gcode_db::syntax::Configurable<LetterCase>>| {
            c.as_ref()
                .is_none_or(|c| options.resolve(c) == LetterCase::Insensitive)
        };
        let comments = syntax
            .comments
            .iter()
            .flatten()
            .filter(|c| options.allows(c.requires.as_ref()))
            .map(|c| CommentRule {
                start: c.start.as_bytes().to_vec(),
                end: match &c.end {
                    CommentEnd::EndOfLine => None,
                    CommentEnd::Delimiter(d) => Some(d.as_bytes().to_vec()),
                },
                nested: c.nested,
                extended_only: c.only_in.as_deref() == Some("extended_commands"),
            })
            .collect();
        let line_number = syntax
            .line_number
            .as_ref()
            .filter(|l| l.supported != Some(false))
            .and_then(|l| {
                Some((
                    byte(l.letter.unwrap_or('N'))?,
                    l.position.unwrap_or(Position::First),
                ))
            });
        let checksum = syntax
            .checksum
            .as_ref()
            .filter(|c| c.supported == Some(true))
            .and_then(|c| byte(c.marker.unwrap_or('*')));
        let special = |c: &Option<gcode_db::syntax::SpecialCharacter>| {
            c.as_ref()
                .filter(|c| c.behavior != Some(CharacterBehavior::Error))
                .and_then(|c| byte(c.character?))
        };
        let numbers = syntax.numbers.clone().unwrap_or_default();
        let mut special_values: Vec<Vec<u8>> = numbers
            .special_values
            .iter()
            .flatten()
            .map(|v| v.to_ascii_lowercase().into_bytes())
            .collect();
        special_values.sort_by_key(|v| std::cmp::Reverse(v.len()));
        let inside_words = syntax
            .whitespace
            .as_ref()
            .and_then(|w| w.inside_words)
            .unwrap_or(InsideWords::Allowed);
        let strings = syntax
            .strings
            .as_ref()
            .filter(|s| s.supported == Some(true) && options.allows(s.requires.as_ref()))
            .and_then(|s| {
                let quote = byte(s.quote.unwrap_or('"'))?;
                let escape = s.escape.as_deref().unwrap_or_default();
                Some(StringRules {
                    quote,
                    doubled_quote: escape.len() == 2 && escape.bytes().all(|b| b == quote),
                    backslash: escape.starts_with('\\'),
                })
            });
        let (text_commands, text_extended) = text_commands(dialect);
        let expression = syntax
            .expressions
            .as_ref()
            .filter(|e| e.supported == Some(true))
            .and_then(|e| Some((e.open.clone()?.into_bytes(), e.close.clone()?.into_bytes())));
        let variable_prefix = syntax
            .expressions
            .as_ref()
            .filter(|e| e.supported == Some(true))
            .and_then(|e| e.variables.as_deref())
            .filter(|v| v.starts_with('#'))
            .map(|_| b'#');
        let (line_keywords, o_keywords) = keywords(dialect);
        Self {
            commands_case_insensitive: insensitive(&case.commands),
            parameters_case_insensitive: insensitive(&case.parameters),
            lowercase_escape: case.lowercase_letter_escape.and_then(byte),
            inside_words,
            comments,
            line_number,
            checksum,
            block_delete: special(&syntax.block_delete),
            program_delimiter: special(&syntax.program_delimiter),
            program_letter: syntax.program_number.and_then(byte),
            numbers: NumberRules {
                comma: numbers.comma.unwrap_or(CommaInNumber::Error),
                exponent: numbers.exponent.unwrap_or(Exponent::None),
                leading_dot: numbers.leading_dot.unwrap_or(true),
                trailing_dot: numbers.trailing_dot.unwrap_or(true),
                plus_sign: numbers.plus_sign.unwrap_or(true),
                special_values,
                spaces_inside: inside_words == InsideWords::Ignored,
            },
            strings,
            text_commands,
            text_extended,
            expression,
            variable_prefix,
            extended_commands: syntax
                .extended_commands
                .as_ref()
                .is_some_and(|e| e.supported == Some(true)),
            line_keywords,
            o_keywords,
        }
    }

    pub(crate) fn is_text_command(&self, letter: u8, value: f64) -> bool {
        let tenths = (value * 10.0).round();
        tenths >= 0.0
            && self
                .text_commands
                .iter()
                .any(|&(l, code)| l == letter && f64::from(code) == tenths)
    }
}

fn text_commands(dialect: &Dialect) -> (Vec<(u8, u32)>, Vec<String>) {
    let mut codes = Vec::new();
    let mut extended = Vec::new();
    for code in dialect
        .syntax
        .text_arguments
        .as_ref()
        .and_then(|t| t.commands.as_ref())
        .into_iter()
        .flatten()
    {
        match code_key(code) {
            Some(key) => codes.push(key),
            None => extended.push(code.to_ascii_uppercase()),
        }
    }
    (codes, extended)
}

/// Keywords from the forms of the supported control-flow syntaxes:
/// "while <expr>" gives a line keyword, "o<n> while [<expr>]" an O-word keyword.
fn keywords(dialect: &Dialect) -> (Vec<String>, Vec<String>) {
    let mut line = Vec::new();
    let mut o_word = Vec::new();
    let supported = dialect.syntax.control_flow.iter().flatten();
    for syntax in supported.filter_map(|id| dialect.control_flow_syntaxes.get(id)) {
        for construct in &syntax.constructs {
            let mut words = construct.form.split_whitespace();
            let Some(first) = words.next() else { continue };
            let (target, keyword) = if first.starts_with("o<") {
                (&mut o_word, words.next())
            } else {
                (&mut line, Some(first))
            };
            let Some(keyword) = keyword.filter(|k| k.bytes().all(|b| b.is_ascii_lowercase()))
            else {
                continue;
            };
            if !target.iter().any(|k| k == keyword) {
                target.push(keyword.to_string());
            }
        }
    }
    (line, o_word)
}
