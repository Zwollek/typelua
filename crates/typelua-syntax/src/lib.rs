//! Syntax layer for TypeLua: source spans and tokens.

pub mod span;
pub mod token;

pub use span::Span;
pub use token::{Token, TokenKind};
