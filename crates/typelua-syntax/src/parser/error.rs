//! Parser error types.

use core::fmt;

use crate::{Span, TokenKind};

/// A parser error category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseErrorKind {
    /// An expression is missing.
    ExpectedExpression,

    /// A token cannot appear here.
    UnexpectedToken,

    /// A specific token is missing.
    ExpectedToken(TokenKind),

    /// A name is missing.
    ExpectedName,

    /// A type is missing.
    ExpectedType,

    /// A table type has more than one indexer.
    MultipleIndexers,

    /// A method call has no arguments.
    ExpectedArguments,

    /// An expression statement is not a call.
    ExpectedAssignmentOrCall,

    /// An assignment target is not a variable, field or index.
    InvalidAssignmentTarget,

    /// An attribute is not `<const>` or `<close>`.
    UnknownAttribute,

    /// A `local` statement has more than one `<close>` variable.
    MultipleCloseVariables,

    /// A global has the `<close>` attribute.
    CloseGlobal,

    /// A `break` is outside of a loop.
    BreakOutsideLoop,

    /// A `...` is in a function that is not vararg.
    VarargOutsideVarargFunction,

    /// The input is nested too deep; the rest of the file is skipped.
    TooDeeplyNested,
}

impl fmt::Display for ParseErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ExpectedToken(kind) => write!(f, "expected `{kind}`"),
            Self::ExpectedExpression => f.write_str("expected expression"),
            Self::UnexpectedToken => f.write_str("unexpected symbol"),
            Self::ExpectedName => f.write_str("expected name"),
            Self::ExpectedType => f.write_str("expected type"),
            Self::MultipleIndexers => f.write_str("a table type can have only one indexer"),
            Self::ExpectedArguments => f.write_str("expected arguments after method name"),
            Self::ExpectedAssignmentOrCall => {
                f.write_str("syntax error, expected assignment or function call")
            }
            Self::InvalidAssignmentTarget => f.write_str("cannot assign to this expression"),
            Self::UnknownAttribute => f.write_str("unknown attribute"),
            Self::MultipleCloseVariables => {
                f.write_str("multiple to-be-closed variables in local list")
            }
            Self::CloseGlobal => f.write_str("global variable cannot be to-be-closed"),
            Self::BreakOutsideLoop => f.write_str("break outside a loop"),
            Self::VarargOutsideVarargFunction => {
                f.write_str("cannot use `...` outside a vararg function")
            }
            Self::TooDeeplyNested => f.write_str("too deeply nested"),
        }
    }
}

/// A parser error with its byte span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ParseError {
    pub kind: ParseErrorKind,
    pub span: Span,
}

impl ParseError {
    pub fn new(kind: ParseErrorKind, span: Span) -> Self {
        Self { kind, span }
    }
}
