//! Compact tokens: 12 bytes each, values stored separately.
//!
//! Whitespace is not stored: it is the gap between tokens, so the line text and
//! its tokens together are lossless.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TokenKind {
    /// A letter with an optional value: `G1`, `X10.5`, `P"file"`, `X[#1+2]`.
    Word,
    LineNumber,
    Comment,
    Checksum,
    BlockDelete,
    ProgramDelimiter,
    /// Free text argument of a message or file command (`M117 Hello`).
    Text,
    /// A quoted string outside a word.
    String,
    /// A bracketed expression outside a word.
    Expression,
    /// `#1`, `#<name>`.
    Variable,
    /// A control-flow keyword: `while`, `o100 sub`.
    Keyword,
    /// `=` and similar.
    Operator,
    /// A number without a letter.
    Number,
    /// Name of an extended command (`SET_FAN_SPEED`).
    ExtendedCommand,
    /// One `KEY=VALUE` argument of an extended command.
    ExtendedArgument,
    /// A line handled outside the G-code parser (`$H`, `$J=...`).
    System,
    Unknown,
}

/// Token flags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct Flags(pub u16);

impl Flags {
    /// The token has a numeric value in the chunk's value list.
    pub const HAS_VALUE: Self = Self(1);
    /// A number was expected but had no digits (`X.`, `X-`).
    pub const NO_DIGITS: Self = Self(1 << 1);
    /// The number is not valid for this dialect (comma, leading dot, ...).
    pub const BAD_NUMBER: Self = Self(1 << 2);
    /// A lowercase letter (kept with the case-insensitive rules, or rejected).
    pub const LOWERCASE: Self = Self(1 << 3);
    /// The value is a quoted string.
    pub const STRING_VALUE: Self = Self(1 << 4);
    /// The value is an expression or variable, known only when the program runs.
    pub const EXPRESSION_VALUE: Self = Self(1 << 5);
    /// A comment, string or expression without its closing delimiter.
    pub const UNTERMINATED: Self = Self(1 << 6);
    /// Whitespace between the letter and the value.
    pub const SPACE_INSIDE: Self = Self(1 << 7);
    /// The number used an exponent.
    pub const EXPONENT: Self = Self(1 << 8);
    /// The letter is not accepted by this dialect's case rules.
    pub const CASE_REJECTED: Self = Self(1 << 9);

    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

impl std::ops::BitOr for Flags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Token {
    /// Byte offset from the start of the line.
    pub start: u32,
    pub len: u32,
    pub kind: TokenKind,
    /// Uppercase letter of a word or line number; the comment style index for comments.
    pub letter: u8,
    pub flags: Flags,
}

impl Token {
    pub fn end(&self) -> u32 {
        self.start + self.len
    }

    pub fn has_value(&self) -> bool {
        self.flags.contains(Flags::HAS_VALUE)
    }

    /// Text of the token in its line.
    pub fn text<'a>(&self, line: &'a str) -> &'a str {
        line.get(self.start as usize..self.end() as usize)
            .unwrap_or_default()
    }
}

/// Tokens of one line with their values.
#[derive(Debug, Clone, Copy)]
pub struct LineTokens<'a> {
    pub tokens: &'a [Token],
    pub values: &'a [f64],
}

impl<'a> LineTokens<'a> {
    /// Tokens with their numeric values.
    pub fn iter(&self) -> impl Iterator<Item = (Token, Option<f64>)> + 'a {
        let values = self.values;
        let mut next_value = 0;
        self.tokens.iter().map(move |token| {
            if token.has_value() {
                let value = values.get(next_value).copied();
                next_value += 1;
                (*token, value)
            } else {
                (*token, None)
            }
        })
    }
}
