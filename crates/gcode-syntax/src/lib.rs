//! Dialect-driven G-code tokenizer.
//!
//! [`Rules`] are compiled from a resolved [`gcode_db::Dialect`]; [`lex_line`]
//! splits a line into compact [`Token`]s; [`TokenChunk`] keeps the tokens of a
//! run of lines in flat arrays, the unit of parallel and incremental lexing.

mod chunk;
mod lexer;
mod number;
mod options;
mod rules;
mod scan;
mod token;

pub use chunk::{TokenChunk, line_ranges, split_chunks};
pub use lexer::lex_line;
pub use options::Options;
pub use rules::Rules;
pub use token::{Flags, LineTokens, Token, TokenKind};
