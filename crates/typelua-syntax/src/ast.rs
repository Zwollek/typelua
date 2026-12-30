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
    /// `local a <const>: number, b = 1, 2`.
    Local {
        variables: Vec<AttributedName>,
        values: Vec<Expression>,
    },
    /// `global a: number = 1`.
    Global {
        variables: Vec<AttributedName>,
        values: Vec<Expression>,
    },
    /// `global *` or `global <const> *`.
    GlobalAll { attribute: Option<Attribute> },
    /// `global function f() end`.
    GlobalFunction { name: Name, body: FunctionBody },
    /// `a, b.c = 1, 2`.
    Assign {
        targets: Vec<Expression>,
        values: Vec<Expression>,
    },
    /// A call used as a statement, like `print(x)`.
    Call(Expression),
    /// `do ... end`.
    Do { body: Block },
    /// `while condition do ... end`.
    While { condition: Expression, body: Block },
    /// `repeat ... until condition`.
    Repeat { body: Block, condition: Expression },
    /// `if a then ... elseif b then ... else ... end`.
    If {
        branches: Vec<IfBranch>,
        else_body: Option<Block>,
    },
    /// `for i = 1, 10, 2 do ... end`.
    NumericFor {
        variable: Name,
        start: Expression,
        limit: Expression,
        step: Option<Expression>,
        body: Block,
    },
    /// `for key, value in pairs(t) do ... end`.
    GenericFor {
        variables: Vec<Name>,
        values: Vec<Expression>,
        body: Block,
    },
    /// `function a.b:c() end`.
    Function {
        name: FunctionName,
        body: FunctionBody,
    },
    /// `local function f() end`.
    LocalFunction { name: Name, body: FunctionBody },
    /// `break`.
    Break,
    /// `goto done`.
    Goto { label: Name },
    /// `::done::`.
    Label { name: Name },
    /// `return a, b`.
    Return { values: Vec<Expression> },
    /// `export type Box<T> = { value: T }`.
    TypeAlias {
        name: Name,
        generics: Option<Generics>,
        value: TypeExpression,
        is_exported: bool,
    },
    /// A statement that did not parse.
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
    /// `<const>`.
    Const,
    /// `<close>`.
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
    /// `nil`.
    Nil,
    /// `true`.
    True,
    /// `false`.
    False,
    /// `...`.
    Vararg,
    /// A numeral, like `42` or `0x1p4`.
    Number,
    /// A string, like `"a"` or `[[a]]`.
    String,
    /// A variable, like `x`.
    Name,
    /// `(a)`.
    Parenthesized(Box<Expression>),
    /// `-a`, `not a`, `#a` or `~a`.
    Unary {
        operator: UnaryOperator,
        operand: Box<Expression>,
    },
    /// `a + b`.
    Binary {
        operator: BinaryOperator,
        left: Box<Expression>,
        right: Box<Expression>,
    },
    /// `a.b`.
    Field { object: Box<Expression>, name: Name },
    /// `a[b]`.
    Index {
        object: Box<Expression>,
        key: Box<Expression>,
    },
    /// `{ 1, x = 2, [k] = 3 }`.
    Table { fields: Vec<TableField> },
    /// `function(x) end`.
    Function(Box<FunctionBody>),
    /// `f(a, b)`, `f "a"` or `f { a }`.
    Call {
        callee: Box<Expression>,
        arguments: Vec<Expression>,
    },
    /// `object:method(a, b)`.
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
    /// An expression that did not parse.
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
    /// `value`.
    Positional(Expression),
    /// `name = value`.
    Named { name: Name, value: Expression },
    /// `[key] = value`.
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
    /// `nil`.
    Nil,
    /// `true`.
    True,
    /// `false`.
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
    /// `(x: T) -> U`.
    Function(Box<FunctionType>),
    /// `(T)`.
    Parenthesized(Box<TypeExpression>),
    /// A type that did not parse.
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
    /// A statement of `kind` at `span`.
    pub fn new(kind: StatementKind, span: Span) -> Self {
        Self { kind, span }
    }
}

impl Expression {
    /// An expression of `kind` at `span`.
    pub fn new(kind: ExpressionKind, span: Span) -> Self {
        Self { kind, span }
    }
}

impl TypeExpression {
    /// A type of `kind` at `span`.
    pub fn new(kind: TypeExpressionKind, span: Span) -> Self {
        Self { kind, span }
    }
}
