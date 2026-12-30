//! Lexer error types.

use crate::Span;
use core::fmt;

/// A lexical error category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LexerErrorKind {
    /// A character was found that cannot start any valid token.
    UnexpectedCharacter,

    /// A numeric literal is malformed.
    InvalidNumber,

    /// A short string literal was not closed before the end of line.
    UnterminatedString,

    /// A string escape sequence is invalid.
    InvalidEscapeSequence,

    /// A Unicode escape sequence is missing its closing `}`.
    UnterminatedUnicodeEscape,

    /// A Unicode escape sequence is invalid.
    InvalidUnicodeEscape,

    /// A Lua long string was not closed before the end of input.
    UnterminatedLongString,

    /// A Lua long comment was not closed before the end of input.
    UnterminatedLongComment,
}

impl fmt::Display for LexerErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnexpectedCharacter => "unexpected character",
            Self::InvalidNumber => "malformed number",
            Self::UnterminatedString => "unfinished string",
            Self::InvalidEscapeSequence => "invalid escape sequence",
            Self::UnterminatedUnicodeEscape => "missing `}` in Unicode escape",
            Self::InvalidUnicodeEscape => "invalid Unicode escape",
            Self::UnterminatedLongString => "unfinished long string",
            Self::UnterminatedLongComment => "unfinished long comment",
        })
    }
}

/// A lexical error with its byte span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LexerError {
    pub kind: LexerErrorKind,
    pub span: Span,
}

impl LexerError {
    /// An error of `kind` at `span`.
    pub fn new(kind: LexerErrorKind, span: Span) -> Self {
        Self { kind, span }
    }
}
