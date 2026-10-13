//! Parser error types.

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
