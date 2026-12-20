//! Abstract syntax tree for Typelua.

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
    /// `export type Box<T> = { value: T }`.
    TypeAlias {
        name: Name,
        generics: Option<Generics>,
        value: TypeExpression,
        is_exported: bool,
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
    pub generics: Option<Generics>,
    pub parameters: Vec<Parameter>,
    pub vararg: Option<Vararg>,
    pub results: Option<ResultAnnotation>,
    pub body: Block,
}

/// The vararg parameter, like `...args: number`; the span is the `...`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vararg {
    pub span: Span,
    pub name: Option<Name>,
    pub annotation: Option<TypeAnnotation>,
}

/// A function parameter, like `x: number`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parameter {
    pub name: Name,
    pub annotation: Option<TypeAnnotation>,
}

/// A condition and its block in an `if` statement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IfBranch {
    pub condition: Expression,
    pub body: Block,
}

/// A name with an optional attribute and type, like `a <const>: number`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttributedName {
    pub name: Name,
    pub attribute: Option<Attribute>,
    pub annotation: Option<TypeAnnotation>,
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
    /// `value as Type`.
    Cast {
        value: Box<Expression>,
        target: Box<TypeAnnotation>,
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

/// A type after `:` or `as`; the span starts at that token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeAnnotation {
    pub value: TypeExpression,
    pub span: Span,
}

/// Result types after `:`; the span starts at the colon.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultAnnotation {
    pub value: ResultTypes,
    pub span: Span,
}

/// Generic parameters, like `<T, U: Shape>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Generics {
    pub parameters: Vec<GenericParameter>,
    pub span: Span,
}

/// A generic parameter with an optional constraint, like `T: Shape`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericParameter {
    pub name: Name,
    pub constraint: Option<TypeExpression>,
}

/// A type and its location in the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeExpression {
    pub kind: TypeExpressionKind,
    pub span: Span,
}

/// The kind of a [`TypeExpression`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypeExpressionKind {
    Nil,
    True,
    False,
    /// `"open"`.
    String,
    /// `number`, `geometry.Point` or `Box<T>`.
    Name {
        path: Vec<Name>,
        arguments: Vec<TypeExpression>,
    },
    /// `T?`.
    Optional(Box<TypeExpression>),
    /// `A | B`.
    Union(Vec<TypeExpression>),
    /// `{T}`.
    Array(Box<TypeExpression>),
    /// `{ x: T, [K]: V }`.
    Table {
        fields: Vec<TypeField>,
        indexer: Option<Box<TypeIndexer>>,
    },
    Function(Box<FunctionType>),
    Parenthesized(Box<TypeExpression>),
    Error,
}

/// A field of a table type, like `x: number`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeField {
    pub name: Name,
    pub value: TypeExpression,
}

/// The indexer of a table type, like `[string]: number`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeIndexer {
    pub key: TypeExpression,
    pub value: TypeExpression,
}

/// A function type, like `<T>(x: T, ...T) -> T`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionType {
    pub generics: Option<Generics>,
    pub parameters: Vec<FunctionTypeParameter>,
    pub vararg: Option<TypeExpression>,
    pub results: ResultTypes,
}

/// A parameter of a function type, like `x: number` or `number`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FunctionTypeParameter {
    pub name: Option<Name>,
    pub value: TypeExpression,
}

/// The results of a function, like `number` or `(number, ...string)`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultTypes {
    pub types: Vec<TypeExpression>,
    pub vararg: Option<TypeExpression>,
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

impl TypeExpression {
    pub fn new(kind: TypeExpressionKind, span: Span) -> Self {
        Self { kind, span }
    }
}
