//! Compiler from Typelua to Lua.
//!
//! [`compile`] takes one source that requires no other file. A [`Compiler`]
//! takes files that require each other and finds them through a
//! [`ModuleLoader`]. A source is lexed, parsed and checked, and only one
//! without errors becomes Lua: the same text with the types removed.

mod erase;

use core::fmt;

use typelua_check::{CheckError, NoModules, Program};
use typelua_syntax::{Span, lex, parse};

pub use typelua_check::{ModuleLoader, SourceFile};

/// An error found while compiling.
#[derive(Debug)]
pub struct Diagnostic {
    pub span: Span,
    pub message: String,
    pub help: Option<String>,
}

/// The errors of one required file.
#[derive(Debug)]
pub struct FileDiagnostics {
    pub path: String,
    pub source: String,
    pub diagnostics: Vec<Diagnostic>,
}

/// Compiles files that can require each other.
pub struct Compiler {
    program: Program,
}

impl Compiler {
    /// A compiler that finds required modules through `loader`.
    pub fn new(loader: Box<dyn ModuleLoader>) -> Self {
        Self {
            program: Program::new(loader),
        }
    }

    /// Compiles one file to Lua; an empty error list means a required module has errors.
    pub fn compile(&mut self, source: &str, path: &str) -> Result<String, Vec<Diagnostic>> {
        let lexed = lex(source);
        let parsed = parse(&lexed.tokens, source);

        let mut diagnostics = Vec::new();
        for error in &lexed.errors {
            diagnostics.push(Diagnostic::new(error.span, error.kind));
        }
        for error in &parsed.errors {
            diagnostics.push(Diagnostic::new(error.span, error.kind));
        }
        if !diagnostics.is_empty() {
            diagnostics.sort_by_key(|d| d.span.start);
            return Err(diagnostics);
        }

        let checked = self.program.check(&parsed.chunk, source, path);
        if checked.errors.is_empty() && !checked.has_broken_module {
            return Ok(erase::erase(&parsed.chunk, &lexed.tokens, source));
        }
        Err(checked.errors.into_iter().map(Diagnostic::from).collect())
    }

    /// The errors of required modules found since the last call.
    pub fn take_module_errors(&mut self) -> Vec<FileDiagnostics> {
        let mut files = Vec::new();
        for file in self.program.take_module_errors() {
            files.push(FileDiagnostics {
                path: file.path,
                source: file.source,
                diagnostics: file.errors.into_iter().map(Diagnostic::from).collect(),
            });
        }
        files
    }
}

/// Compiles Typelua source that requires no other file.
pub fn compile(source: &str) -> Result<String, Vec<Diagnostic>> {
    Compiler::new(Box::new(NoModules)).compile(source, "")
}

impl From<CheckError> for Diagnostic {
    fn from(error: CheckError) -> Self {
        Self {
            span: error.span,
            message: error.kind.to_string(),
            help: error.help,
        }
    }
}

impl Diagnostic {
    fn new(span: Span, message: impl fmt::Display) -> Self {
        Self {
            span,
            message: message.to_string(),
            help: None,
        }
    }
}

#[cfg(test)]
mod tests;
