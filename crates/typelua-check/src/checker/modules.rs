//! Required modules: their files, what they give and the types they export.

use std::collections::HashMap;

use typelua_syntax::ast::{Block, Chunk, Expression, ExpressionKind, Name, StatementKind};
use typelua_syntax::{Span, lex, parse};

use super::Checker;
use super::annotations::string_value;
use super::narrow::unparenthesized;
use crate::error::{CheckError, CheckErrorKind};
use crate::scope::TypeName;
use crate::types::{AliasId, TypeId, TypeTable};

/// A file that a loader found for a module.
#[derive(Debug)]
pub struct SourceFile {
    pub path: String,
    pub source: String,
}

/// Finds the files of required modules.
pub trait ModuleLoader {
    /// The file of the module `name`, like `app.geometry`.
    fn load(&self, name: &str) -> Option<SourceFile>;
}

/// A loader that finds no module.
#[derive(Debug)]
pub struct NoModules;

impl ModuleLoader for NoModules {
    fn load(&self, _name: &str) -> Option<SourceFile> {
        None
    }
}

/// The errors of one required file.
#[derive(Debug)]
pub struct FileErrors {
    pub path: String,
    pub source: String,
    pub errors: Vec<CheckError>,
}

/// The index of a checked file in [`Modules`].
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct ModuleId(usize);

/// A checked file.
pub(crate) struct Module {
    /// The type of what the file returns.
    pub(crate) ty: TypeId,
    pub(crate) exports: Vec<(String, AliasId)>,
    pub(crate) errors: Vec<CheckError>,
    /// A module it requires has errors.
    pub(crate) has_broken_module: bool,
}

impl Module {
    fn is_broken(&self) -> bool {
        !self.errors.is_empty() || self.has_broken_module
    }
}

/// Why `require` gave no module.
pub(super) enum RequireError {
    /// No file has this name.
    NotFound,
    /// The file is still being checked; these files require each other.
    Circular(Vec<String>),
}

/// The variables and types of the standard library; the spans are in its source.
#[derive(Default)]
pub(crate) struct Library {
    pub(crate) variables: Vec<(Span, TypeId)>,
    pub(crate) types: Vec<(Span, TypeName)>,
}

/// The files of a program, each checked once.
pub(crate) struct Modules {
    loader: Box<dyn ModuleLoader>,
    modules: Vec<Module>,
    /// `None` while the file is being checked.
    by_path: HashMap<String, Option<ModuleId>>,
    /// The files being checked, outermost first.
    loading: Vec<String>,
    /// Errors of required files that are not taken yet.
    reports: Vec<FileErrors>,
    pub(crate) library: Library,
}

impl Modules {
    pub(crate) fn new(loader: Box<dyn ModuleLoader>) -> Self {
        Self {
            loader,
            modules: Vec::new(),
            by_path: HashMap::new(),
            loading: Vec::new(),
            reports: Vec::new(),
            library: Library::default(),
        }
    }

    pub(crate) fn get(&self, id: ModuleId) -> &Module {
        &self.modules[id.0]
    }

    pub(crate) fn take_reports(&mut self) -> Vec<FileErrors> {
        std::mem::take(&mut self.reports)
    }

    pub(crate) fn check(
        &mut self,
        types: &mut TypeTable,
        chunk: &Chunk,
        source: &[u8],
        path: &str,
    ) -> ModuleId {
        if let Some(&Some(id)) = self.by_path.get(path) {
            return id;
        }
        self.by_path.insert(path.to_string(), None);
        self.loading.push(path.to_string());
        let mut checker = Checker::new(source, types, self);
        checker.is_declaration = path.ends_with(".d.tlua");
        let flow = checker.chunk(&chunk.block);
        let module = checker.finish(flow);
        self.loading.pop();
        self.add(path, module)
    }

    fn add(&mut self, path: &str, module: Module) -> ModuleId {
        let id = ModuleId(self.modules.len());
        self.modules.push(module);
        self.by_path.insert(path.to_string(), Some(id));
        id
    }

    fn require(&mut self, types: &mut TypeTable, name: &str) -> Result<ModuleId, RequireError> {
        let Some(file) = self.loader.load(name) else {
            return Err(RequireError::NotFound);
        };
        match self.by_path.get(&file.path) {
            Some(&Some(id)) => return Ok(id),
            Some(None) => {
                let first = self.loading.iter().position(|path| *path == file.path);
                let mut cycle = self.loading[first.unwrap_or(0)..].to_vec();
                cycle.push(file.path);
                return Err(RequireError::Circular(cycle));
            }
            None => {}
        }

        let lexed = lex(&file.source);
        let parsed = parse(&lexed.tokens, &file.source);
        let mut syntax = Vec::new();
        for error in &lexed.errors {
            syntax.push(CheckError::syntax(error.span, &error.kind));
        }
        for error in &parsed.errors {
            syntax.push(CheckError::syntax(error.span, &error.kind));
        }
        let id = if syntax.is_empty() {
            self.check(types, &parsed.chunk, file.source.as_bytes(), &file.path)
        } else {
            syntax.sort_by_key(|error| error.span.start);
            let module = Module {
                ty: TypeId::ERROR,
                exports: Vec::new(),
                errors: syntax,
                has_broken_module: false,
            };
            self.add(&file.path, module)
        };

        let errors = self.get(id).errors.clone();
        if !errors.is_empty() {
            self.reports.push(FileErrors {
                path: file.path,
                source: file.source,
                errors,
            });
        }
        Ok(id)
    }
}

impl Checker<'_> {
    pub(super) fn declare_modules(&mut self, block: &Block) {
        if !self.scopes.is_standard(b"require") {
            return;
        }
        for statement in &block.statements {
            let StatementKind::Local { variables, values } = &statement.kind else {
                continue;
            };
            for (variable, value) in variables.iter().zip(values) {
                let Some(module) = self.required_name(value) else {
                    continue;
                };
                // The statement reports a missing module.
                let id = self.modules.require(self.types, &module).ok();
                let name = self.text(variable.name.span);
                self.scopes.declare_module(name, id);
            }
        }
    }

    fn required_name(&self, expression: &Expression) -> Option<String> {
        let ExpressionKind::Call { callee, arguments } = &unparenthesized(expression).kind else {
            return None;
        };
        let [argument] = arguments.as_slice() else {
            return None;
        };
        let argument = unparenthesized(argument);
        let is_require =
            callee.kind == ExpressionKind::Name && self.text(callee.span) == b"require";
        let is_literal = argument.kind == ExpressionKind::String;
        (is_require && is_literal).then(|| string_value(self.text(argument.span)))
    }

    pub(super) fn require(&mut self, arguments: &[Expression], span: Span) -> Option<TypeId> {
        let [argument] = arguments else {
            return None;
        };
        let literal = unparenthesized(argument);
        if literal.kind != ExpressionKind::String {
            self.check(argument, TypeId::STRING);
            let name = self.name(argument.span);
            self.error_with_help(
                CheckErrorKind::RequireName,
                argument.span,
                format!("say what the module is: `require({name}) as Type`"),
            );
            return Some(TypeId::ERROR);
        }

        let name = string_value(self.text(literal.span));
        match self.modules.require(self.types, &name) {
            Ok(id) => {
                let module = self.modules.get(id);
                self.has_broken_module |= module.is_broken();
                Some(module.ty)
            }
            Err(RequireError::NotFound) => {
                let file = name.replace('.', "/");
                let help = format!(
                    "no `{file}.tlua`, `{file}.d.tlua` or `{file}/init.tlua` was found; a cast like `require(\"{name}\") as any` needs no file"
                );
                self.error_with_help(CheckErrorKind::ModuleNotFound(name), argument.span, help);
                Some(TypeId::ERROR)
            }
            Err(RequireError::Circular(files)) => {
                self.error(CheckErrorKind::CircularRequire(files), span);
                Some(TypeId::ERROR)
            }
        }
    }

    pub(super) fn module_type(
        &mut self,
        path: &[Name],
        arguments: Vec<TypeId>,
        whole: Span,
    ) -> TypeId {
        let variable = path[0].span;
        let declared = match path {
            [_, _] => self.scopes.module(self.text(variable)),
            _ => None,
        };
        let Some(found) = declared else {
            let name = self.name(variable);
            let help = format!(
                "a module with types is kept in a variable: `local {name} = require(\"{name}\")`"
            );
            self.error_with_help(CheckErrorKind::NotModule(name), variable, help);
            return TypeId::ERROR;
        };
        // Already reported at `require`.
        let Some(id) = found else {
            return TypeId::ERROR;
        };

        let name = self.name(path[1].span);
        let module = self.modules.get(id);
        let exported = module.exports.iter().find(|(export, _)| *export == name);
        match exported {
            Some(&(_, alias)) => self.alias_type(alias, arguments, whole),
            // A module with errors may miss types.
            None if module.is_broken() => TypeId::ERROR,
            None => {
                let kind = CheckErrorKind::UnknownExport {
                    module: self.name(variable),
                    name,
                };
                self.error(kind, path[1].span);
                TypeId::ERROR
            }
        }
    }
}
