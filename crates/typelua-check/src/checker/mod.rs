//! The checker and the helpers its parts share.

mod annotations;
mod builtins;
mod expressions;
mod functions;
mod generics;
pub(crate) mod modules;
mod narrow;
mod operators;
mod statements;
mod tables;

use typelua_syntax::ast::StatementKind;
use typelua_syntax::{Span, lex, parse};

use self::functions::FunctionState;
use self::modules::{Library, Module, Modules};
use self::narrow::Flow;
use crate::error::{CheckError, CheckErrorKind};
use crate::scope::{Known, Scopes, Variable};
use crate::types::{AliasId, TypeId, TypeTable};

const STANDARD_LIBRARY: &str = include_str!("../default/stdlib.d.tlua");

// A generic alias that is not ready yet.
const UNTYPED: TypeId = TypeId::ERROR;

// A `goto` to a label further down.
struct Jump<'a> {
    /// The offset where the label starts.
    label: usize,
    span: Span,
    /// What was known about the variables at the `goto`.
    known: Vec<Known<'a>>,
}

/// Checks one file.
pub(crate) struct Checker<'a> {
    source: &'a [u8],
    types: &'a mut TypeTable,
    modules: &'a mut Modules,
    scopes: Scopes<'a>,
    /// The functions around the current statement, innermost last.
    functions: Vec<FunctionState>,
    /// Forward `goto`s that wait for their label.
    jumps: Vec<Jump<'a>>,
    /// Functions without a result type whose body is being checked.
    pending: Vec<TypeId>,
    /// Type parameters of the generic calls being checked.
    inferring: Vec<TypeId>,
    /// Variables assigned anywhere in the file.
    assigned: Vec<&'a [u8]>,
    /// Variables with a field or an element assigned anywhere in the file.
    assigned_roots: Vec<&'a [u8]>,
    /// How many variables an inner function assigns.
    shared: usize,
    /// The type of `table.insert` with a position, made once.
    insert_at: Option<TypeId>,
    exports: Vec<(String, AliasId)>,
    has_broken_module: bool,
    /// The file is a `.d.tlua` file.
    is_declaration: bool,
    errors: Vec<CheckError>,
}

impl<'a> Checker<'a> {
    fn new(source: &'a [u8], types: &'a mut TypeTable, modules: &'a mut Modules) -> Self {
        // The outermost scope is the standard library.
        let mut scopes = Scopes::default();
        scopes.push();
        let name = |span: Span| &STANDARD_LIBRARY.as_bytes()[span.start..span.end];
        for &(span, ty) in &modules.library.variables {
            scopes.declare(Variable::new(name(span), span, Some(ty)));
        }
        for &(span, type_name) in &modules.library.types {
            scopes.declare_type(name(span), type_name);
        }
        Self {
            source,
            types,
            modules,
            scopes,
            functions: vec![FunctionState::chunk()],
            jumps: Vec::new(),
            pending: Vec::new(),
            inferring: Vec::new(),
            assigned: Vec::new(),
            assigned_roots: Vec::new(),
            shared: 0,
            insert_at: None,
            exports: Vec::new(),
            has_broken_module: false,
            is_declaration: false,
            errors: Vec::new(),
        }
    }

    pub(crate) fn library(types: &mut TypeTable, modules: &mut Modules) -> Library {
        let lexed = lex(STANDARD_LIBRARY);
        let parsed = parse(&lexed.tokens, STANDARD_LIBRARY);
        let block = &parsed.chunk.block;
        let mut checker = Checker::new(STANDARD_LIBRARY.as_bytes(), types, modules);
        checker.declare_aliases(block);
        checker.statements(block);
        let mut types = Vec::new();
        for statement in &block.statements {
            if let StatementKind::TypeAlias { name, .. } = &statement.kind
                && let Some(type_name) = checker.scopes.type_name(checker.text(name.span))
            {
                types.push((name.span, type_name));
            }
        }
        Library {
            variables: checker.scopes.library(),
            types,
        }
    }

    fn finish(mut self, flow: Flow) -> Module {
        let ty = self.chunk_result(flow);
        self.errors.sort_by_key(|error| error.span.start);
        Module {
            ty,
            exports: self.exports,
            errors: self.errors,
            has_broken_module: self.has_broken_module,
        }
    }

    fn text(&self, span: Span) -> &'a [u8] {
        &self.source[span.start..span.end]
    }

    fn name(&self, span: Span) -> String {
        String::from_utf8_lossy(self.text(span)).into_owned()
    }

    fn error(&mut self, kind: CheckErrorKind, span: Span) {
        self.errors.push(CheckError {
            kind,
            span,
            help: None,
        });
    }

    fn error_with_help(&mut self, kind: CheckErrorKind, span: Span, help: String) {
        self.errors.push(CheckError {
            kind,
            span,
            help: Some(help),
        });
    }

    fn display(&self, id: TypeId) -> String {
        self.types.display(id).to_string()
    }

    // `Some(is_const)` under `global *`.
    fn undeclared_global(&self) -> Option<bool> {
        self.scopes.global_star()
    }
}
