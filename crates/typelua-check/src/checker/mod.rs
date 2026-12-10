//! The checker and the helpers its parts share.

mod annotations;
mod builtins;
mod expressions;
mod functions;
mod generics;
mod narrow;
mod operators;
mod statements;
mod tables;

use typelua_syntax::Span;

use self::functions::FunctionState;
use crate::error::{CheckError, CheckErrorKind};
use crate::scope::Scopes;
use crate::types::{TypeId, TypeTable};

const STANDARD_GLOBALS: &[&str] = &[
    "_ENV",
    "_G",
    "_VERSION",
    "arg",
    "assert",
    "collectgarbage",
    "coroutine",
    "debug",
    "dofile",
    "error",
    "getmetatable",
    "io",
    "ipairs",
    "load",
    "loadfile",
    "math",
    "next",
    "os",
    "package",
    "pairs",
    "pcall",
    "print",
    "rawequal",
    "rawget",
    "rawlen",
    "rawset",
    "require",
    "select",
    "setmetatable",
    "string",
    "table",
    "tonumber",
    "tostring",
    "type",
    "utf8",
    "warn",
    "xpcall",
];

// Loop variables and string methods are not typed yet; this fits everything.
const UNTYPED: TypeId = TypeId::ERROR;

pub(crate) struct Checker<'a> {
    source: &'a [u8],
    types: TypeTable,
    scopes: Scopes<'a>,
    functions: Vec<FunctionState>,
    pending: Vec<TypeId>,
    inferring: Vec<TypeId>,
    assigned: Vec<&'a [u8]>,
    assigned_roots: Vec<&'a [u8]>,
    shared: usize,
    errors: Vec<CheckError>,
}

impl<'a> Checker<'a> {
    pub(crate) fn new(source: &'a [u8]) -> Self {
        Self {
            source,
            types: TypeTable::new(),
            scopes: Scopes::default(),
            functions: vec![FunctionState::chunk()],
            pending: Vec::new(),
            inferring: Vec::new(),
            assigned: Vec::new(),
            assigned_roots: Vec::new(),
            shared: 0,
            errors: Vec::new(),
        }
    }

    pub(crate) fn into_errors(self) -> Vec<CheckError> {
        self.errors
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
    fn undeclared_global(&self, name: &[u8]) -> Option<bool> {
        if let Some(is_const) = self.scopes.global_star() {
            return Some(is_const);
        }
        let is_standard = STANDARD_GLOBALS
            .iter()
            .any(|global| global.as_bytes() == name);
        is_standard.then_some(false)
    }
}
