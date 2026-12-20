//! Compiler from TypeLua to Lua.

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
    pub fn new(loader: Box<dyn ModuleLoader>) -> Self {
        Self {
            program: Program::new(loader),
        }
    }

    /// Compiles one file to Lua; an empty error list means a required module has errors.
    // IMPORTANT
    // - For 5.4, strip `global`.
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

/// Compiles TypeLua source that requires no other file.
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
    fn new(span: Span, kind: impl fmt::Display) -> Self {
        Self {
            span,
            message: kind.to_string(),
            help: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Compiler, ModuleLoader, SourceFile};

    struct OneFile(&'static str);

    impl ModuleLoader for OneFile {
        fn load(&self, name: &str) -> Option<SourceFile> {
            (name == "util").then(|| SourceFile {
                path: "util.tlua".to_string(),
                source: self.0.to_string(),
            })
        }
    }

    const MAIN: &str = "local util = require(\"util\")\nlocal n: number = util.size\n";

    #[test]
    fn compiles_a_file_that_requires_another() {
        let mut compiler = Compiler::new(Box::new(OneFile("return { size = 1 }")));
        let lua = compiler.compile(MAIN, "main.tlua");
        assert_eq!(
            lua.ok().as_deref(),
            Some("local util = require(\"util\")\nlocal n = util.size\n")
        );
        assert!(compiler.take_module_errors().is_empty());
    }

    #[test]
    fn a_broken_module_stops_the_file_that_requires_it() {
        let mut compiler = Compiler::new(Box::new(OneFile("return { size = 1 + nil }")));
        let errors = compiler.compile(MAIN, "main.tlua");
        assert!(errors.is_err_and(|errors| errors.is_empty()));
        let modules = compiler.take_module_errors();
        assert_eq!(modules.len(), 1);
        assert_eq!(modules[0].path, "util.tlua");
        assert_eq!(modules[0].diagnostics.len(), 1);
    }

    #[test]
    fn syntax_errors_of_a_module_are_its_own() {
        let mut compiler = Compiler::new(Box::new(OneFile("return {")));
        assert!(compiler.compile(MAIN, "main.tlua").is_err());
        let modules = compiler.take_module_errors();
        assert_eq!(modules.len(), 1);
        assert!(!modules[0].diagnostics.is_empty());
    }
}
