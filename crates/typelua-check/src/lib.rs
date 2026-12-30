//! Name and type checks for Typelua.
//!
//! [`check`] checks one parsed file that requires no other file. A
//! [`Program`] checks files that require each other: it finds them through a
//! [`ModuleLoader`], checks each file once and shares its types. The syntax
//! tree is only read, and what comes back is a list of errors.

mod checker;
mod error;
mod relations;
mod scope;
mod types;

pub use checker::modules::{FileErrors, ModuleLoader, NoModules, SourceFile};
pub use error::{CheckError, CheckErrorKind};

use typelua_syntax::ast::Chunk;

use checker::Checker;
use checker::modules::Modules;
use types::TypeTable;

/// What checking one file found.
#[derive(Debug)]
pub struct Checked {
    pub errors: Vec<CheckError>,
    pub has_broken_module: bool,
}

/// Checks files that can require each other.
pub struct Program {
    types: TypeTable,
    modules: Modules,
}

impl Program {
    /// A program that finds required modules through `loader`; checks the standard library.
    pub fn new(loader: Box<dyn ModuleLoader>) -> Self {
        let mut types = TypeTable::new();
        let mut modules = Modules::new(loader);
        modules.library = Checker::library(&mut types, &mut modules);
        Self { types, modules }
    }

    /// Checks a parsed file, once for each `path`.
    pub fn check<S: AsRef<[u8]> + ?Sized>(
        &mut self,
        chunk: &Chunk,
        source: &S,
        path: &str,
    ) -> Checked {
        let id = self
            .modules
            .check(&mut self.types, chunk, source.as_ref(), path);
        let module = self.modules.get(id);
        Checked {
            errors: module.errors.clone(),
            has_broken_module: module.has_broken_module,
        }
    }

    /// The errors of required modules found since the last call.
    pub fn take_module_errors(&mut self) -> Vec<FileErrors> {
        self.modules.take_reports()
    }
}

/// Checks a parsed chunk that requires no other file.
pub fn check<S: AsRef<[u8]> + ?Sized>(chunk: &Chunk, source: &S) -> Vec<CheckError> {
    let mut program = Program::new(Box::new(NoModules));
    program.check(chunk, source, "").errors
}

#[cfg(test)]
mod tests;
