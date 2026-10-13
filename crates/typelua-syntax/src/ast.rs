//! Abstract syntax tree for TypeLua.

use crate::Span;

/// A whole source file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chunk {
    pub block: Block,
}

/// A list of statements.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Block {
    pub statements: Vec<Statement>,
    pub span: Span,
}

/// A statement and its location in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Statement {
    pub kind: StatementKind,
    pub span: Span,
}

/// The kind of a [`Statement`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatementKind {
    Local {
        variables: Vec<AttributedName>,
        values: Vec<Expression>,
    },
    Global {
        variables: Vec<AttributedName>,
        values: Vec<Expression>,
    },
    GlobalAll {
        attribute: Option<Attribute>,
    },
    GlobalFunction {
        name: Name,
        body: FunctionBody,
    },
    Assign {
        targets: Vec<Expression>,
        values: Vec<Expression>,
    },
    Call(Expression),
    Do {
        body: Block,
    },
    While {
        condition: Expression,
        body: Block,
    },
    Repeat {
        body: Block,
        condition: Expression,
    },
    If {
        branches: Vec<IfBranch>,
        else_body: Option<Block>,
    },
    NumericFor {
        variable: Name,
        start: Expression,
        limit: Expression,
        step: Option<Expression>,
        body: Block,
    },
    GenericFor {
        variables: Vec<Name>,
        values: Vec<Expression>,
        body: Block,
    },
    Function {
        name: FunctionName,
        body: FunctionBody,
    },
    LocalFunction {
        name: Name,
        body: FunctionBody,
    },
    Break,
    Goto {
        label: Name,
    },
    Label {
        name: Name,
    },
    Return {
        values: Vec<Expression>,
    },
    Error,
}

/// The name in `function a.b:c()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionName {
    pub path: Vec<Name>,
    pub method: Option<Name>,
}

/// The parameters and body of a function.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionBody {
    pub parameters: Vec<Name>,
    pub is_vararg: bool,
    /// `args` in `...args`.
    pub vararg_name: Option<Name>,
    pub body: Block,
}

/// A condition and its block in an `if` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfBranch {
    pub condition: Expression,
    pub body: Block,
}

/// A name with an optional attribute, like `a <const>`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttributedName {
    pub name: Name,
    pub attribute: Option<Attribute>,
}

/// An attribute of a variable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Attribute {
    Const,
    Close,
}

/// An expression and its location in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Expression {
    pub kind: ExpressionKind,
    pub span: Span,
}

/// The kind of an [`Expression`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExpressionKind {
    Nil,
    True,
    False,
    Vararg,
    Number,
    String,
    Name,
    Parenthesized(Box<Expression>),
    Unary {
        operator: UnaryOperator,
        operand: Box<Expression>,
    },
    Binary {
        operator: BinaryOperator,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    Field {
        object: Box<Expression>,
        name: Name,
    },
    Index {
        object: Box<Expression>,
        key: Box<Expression>,
    },
    Table {
        fields: Vec<TableField>,
    },
    Function(Box<FunctionBody>),
    Call {
        callee: Box<Expression>,
        arguments: Vec<Expression>,
    },
    MethodCall {
        object: Box<Expression>,
        method: Name,
        arguments: Vec<Expression>,
    },
    Error,
}

/// A table field and its location in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableField {
    pub kind: TableFieldKind,
    pub span: Span,
}

/// The kind of a [`TableField`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TableFieldKind {
    Positional(Expression),
    Named { name: Name, value: Expression },
    Keyed { key: Expression, value: Expression },
}

/// A name, like `b` in `a.b`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Name {
    pub span: Span,
}

/// A unary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOperator {
    Negate,
    Not,
    Length,
    BitwiseNot,
}

/// A binary operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOperator {
    Add,
    Subtract,
    Multiply,
    Divide,
    FloorDivide,
    Modulo,
    Power,
    Concat,
    Equal,
    NotEqual,
    Less,
    LessEqual,
    Greater,
    GreaterEqual,
    And,
    Or,
    BitwiseAnd,
    BitwiseOr,
    BitwiseXor,
    ShiftLeft,
    ShiftRight,
}

impl Statement {
    pub fn new(kind: StatementKind, span: Span) -> Self {
        Self { kind, span }
    }
}

impl Expression {
    pub fn new(kind: ExpressionKind, span: Span) -> Self {
        Self { kind, span }
    }
}
