//! Compiler from TypeLua to Lua.

mod erase;

use core::fmt;
use typelua_check::check;
use typelua_syntax::{Span, lex, parse};

/// An error found while compiling.
#[derive(Debug)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
    pub help: Option<String>,
}

/// Compiles TypeLua source to Lua.
// IMPORTANT
// - For 5.4, strip `global`.
pub fn compile(source: &str) -> Result<String, Vec<Diagnostic>> {
    let lexed = lex(source);
    let parsed = parse(&lexed.tokens, source);
    let mut diagnostics = Vec::new();

    for error in &lexed.errors {
        diagnostics.push(Diagnostic::new(error.span, error.kind));
    }

    for error in &parsed.errors {
        diagnostics.push(Diagnostic::new(error.span, error.kind));
    }

    if diagnostics.is_empty() {
        for error in check(&parsed.chunk, source) {
            diagnostics.push(Diagnostic {
                span: error.span,
                message: error.kind.to_string(),
                help: error.help,
            });
        }
    }

    if diagnostics.is_empty() {
        Ok(erase::erase(&parsed.chunk, &lexed.tokens, source))
    } else {
        diagnostics.sort_by_key(|d| d.span.start);
        Err(diagnostics)
    }
}

impl Diagnostic {
    fn new(span: Span, kind: impl fmt::Display) -> Self {
        Self {
            span,
            message: kind.to_string(),
            help: None,
        }
    }
}
