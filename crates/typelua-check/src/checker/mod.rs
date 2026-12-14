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

use typelua_syntax::{Span, lex, parse};

use self::functions::FunctionState;
use crate::error::{CheckError, CheckErrorKind};
use crate::scope::Scopes;
use crate::types::{TypeId, TypeTable};

const STANDARD_LIBRARY: &str = include_str!("../default/stdlib.d.tlua");

// A generic alias that is not ready yet.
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
    insert_at: Option<TypeId>,
    errors: Vec<CheckError>,
}

impl<'a> Checker<'a> {
    pub(crate) fn new(source: &'a [u8]) -> Self {
        let mut checker = Self {
            source: STANDARD_LIBRARY.as_bytes(),
            types: TypeTable::new(),
            scopes: Scopes::default(),
            functions: vec![FunctionState::chunk()],
            pending: Vec::new(),
            inferring: Vec::new(),
            assigned: Vec::new(),
            assigned_roots: Vec::new(),
            shared: 0,
            insert_at: None,
            errors: Vec::new(),
        };
        // The outermost scope is the standard library.
        let lexed = lex(STANDARD_LIBRARY);
        let library = parse(&lexed.tokens, STANDARD_LIBRARY);
        checker.scopes.push();
        checker.statements(&library.chunk.block);
        checker.source = source;
        checker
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
    fn undeclared_global(&self) -> Option<bool> {
        self.scopes.global_star()
    }
}
