//! Name and type checks for TypeLua.

mod checker;
mod error;
mod relations;
mod scope;
mod types;

pub use error::{CheckError, CheckErrorKind};

use checker::Checker;
use typelua_syntax::ast::Chunk;

/// Checks a parsed chunk.
pub fn check<S: AsRef<[u8]> + ?Sized>(chunk: &Chunk, source: &S) -> Vec<CheckError> {
    let mut checker = Checker::new(source.as_ref());
    checker.block(&chunk.block);
    let mut errors = checker.into_errors();
    errors.sort_by_key(|error| error.span.start);
    errors
}

#[cfg(test)]
mod tests;
