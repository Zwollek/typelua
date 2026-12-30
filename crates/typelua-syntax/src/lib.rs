//! Lexer, parser and syntax tree for Typelua.
//!
//! [`lex`] turns source text into tokens and [`parse`] turns the tokens into
//! an [`ast::Chunk`]. Both go on after a mistake and return their errors next
//! to the result. A token or a node holds a [`Span`] of bytes in the source
//! and no text of its own.

pub mod ast;
pub mod lexer;
pub mod parser;
pub mod span;
pub mod token;

pub use lexer::{LexResult, Lexer, LexerError, LexerErrorKind, lex};
pub use parser::{ParseError, ParseErrorKind, ParseResult, parse};
pub use span::Span;
pub use token::{Token, TokenKind};

#[cfg(test)]
mod tests;
