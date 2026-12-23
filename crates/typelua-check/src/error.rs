//! Check error types.

use core::fmt;

use typelua_syntax::Span;

/// A check error category.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckErrorKind {
    /// A variable is used before it is declared.
    UndefinedVariable(String),

    /// A read-only variable is assigned.
    AssignmentToConstant(String),

    /// A `goto` has no visible label.
    UndefinedLabel(String),

    /// A label has the same name as a visible one.
    DuplicateLabel(String),

    /// A `goto` skips the declaration of a variable that the label can see.
    JumpIntoScope { label: String, variable: String },

    /// A value does not fit the type of its place.
    Mismatch { expected: String, found: String },

    /// An operator does not work on a value of this type.
    Operator {
        operator: &'static str,
        operand: String,
    },

    /// Two values can never be equal or have no order.
    Comparison { left: String, right: String },

    /// A cast between two types where neither fits the other.
    Cast { from: String, to: String },

    /// A value that is not a function is called.
    NotCallable(String),

    /// A call or a `return` has too many or too few values.
    Count { expected: String, found: usize },

    /// A function without a result type uses the result of calling itself.
    RecursiveFunction,

    /// A function with a result type can reach its end without `return`.
    MissingReturn,

    /// The result of `type` is compared with a string it never returns.
    TypeName(String),

    /// A table type has no field of this name.
    UnknownField { field: String, ty: String },

    /// A table leaves out fields its type needs.
    MissingFields(Vec<String>),

    /// A value without fields or elements is indexed.
    NotIndexable(String),

    /// A table is indexed with a key it does not take.
    Index { ty: String, key: String },

    /// A parameter has no type.
    ParameterNeedsType,

    /// A variable is read before anything gave it a type.
    UnknownVariableType(String),

    /// A variable with a declared type is read before its first assignment.
    UnassignedVariable(String),

    /// A type name is not declared.
    UnknownType(String),

    /// A type has the same name as another one in its block.
    DuplicateType(String),

    /// A type has the name of a built-in type.
    BuiltInType(String),

    /// A type is defined only by itself.
    CircularType(String),

    /// A type gets the wrong number of type arguments.
    TypeArguments {
        name: String,
        expected: usize,
        found: usize,
    },

    /// A table type has two fields with the same name.
    DuplicateField(String),

    /// A lexer or parser error in a required file.
    Syntax(String),

    /// No file for a required module.
    ModuleNotFound(String),

    /// Files that require each other in a circle.
    CircularRequire(Vec<String>),

    /// `require` with a name that is not a string literal.
    RequireName,

    /// `a.T` where `a` holds no required module.
    NotModule(String),

    /// `a.T` where the module exports no `T`.
    UnknownExport { module: String, name: String },

    /// `export type` inside a block or a function.
    NestedExport,
}

impl fmt::Display for CheckErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UndefinedVariable(name) => write!(f, "undefined variable `{name}`"),
            Self::AssignmentToConstant(name) => {
                write!(f, "assignment to a read-only variable `{name}`")
            }
            Self::UndefinedLabel(name) => write!(f, "undefined label `{name}`"),
            Self::DuplicateLabel(name) => write!(f, "duplicate label `{name}`"),
            Self::JumpIntoScope { label, variable } => {
                write!(f, "`goto {label}` jumps into the scope of `{variable}`")
            }
            Self::Mismatch { expected, found } => {
                write!(f, "expected `{expected}`, found `{found}`")
            }
            Self::Operator { operator, operand } => {
                write!(f, "cannot use `{operator}` on `{operand}`")
            }
            Self::Comparison { left, right } => {
                write!(f, "cannot compare `{left}` with `{right}`")
            }
            Self::Cast { from, to } => write!(f, "cannot cast `{from}` to `{to}`"),
            Self::NotCallable(callee) => write!(f, "cannot call `{callee}`"),
            Self::Count { expected, found } => write!(f, "expected {expected}, found {found}"),
            Self::RecursiveFunction => f.write_str("recursive function needs a result type"),
            Self::MissingReturn => f.write_str("function can end without returning a value"),
            Self::TypeName(name) => write!(f, "`type` never returns `\"{name}\"`"),
            Self::UnknownField { field, ty } => write!(f, "no field `{field}` in `{ty}`"),
            Self::MissingFields(fields) => {
                let word = if fields.len() == 1 { "field" } else { "fields" };
                write!(f, "missing {word} `{}`", fields.join("`, `"))
            }
            Self::NotIndexable(ty) => write!(f, "cannot index `{ty}`"),
            Self::Index { ty, key } => write!(f, "cannot index `{ty}` with `{key}`"),
            Self::ParameterNeedsType => f.write_str("parameter needs a type"),
            Self::UnknownVariableType(name) => write!(f, "type of `{name}` is not known yet"),
            Self::UnassignedVariable(name) => {
                write!(f, "variable `{name}` is used before it is assigned")
            }
            Self::UnknownType(name) => write!(f, "unknown type `{name}`"),
            Self::DuplicateType(name) => write!(f, "duplicate type `{name}`"),
            Self::BuiltInType(name) => write!(f, "cannot redefine built-in type `{name}`"),
            Self::CircularType(name) => write!(f, "type `{name}` refers to itself"),
            Self::TypeArguments {
                name,
                expected,
                found,
            } => {
                let plural = if *expected == 1 { "" } else { "s" };
                write!(
                    f,
                    "type `{name}` takes {expected} type argument{plural}, found {found}"
                )
            }
            Self::DuplicateField(name) => write!(f, "duplicate field `{name}`"),
            Self::Syntax(message) => f.write_str(message),
            Self::ModuleNotFound(name) => write!(f, "module `{name}` not found"),
            Self::CircularRequire(files) => {
                f.write_str("circular require: ")?;
                for (index, file) in files.iter().enumerate() {
                    if index > 0 {
                        f.write_str(" requires ")?;
                    }
                    write!(f, "`{file}`")?;
                }
                Ok(())
            }
            Self::RequireName => f.write_str("`require` needs a string literal"),
            Self::NotModule(name) => write!(f, "`{name}` is not a required module"),
            Self::UnknownExport { module, name } => {
                write!(f, "module `{module}` exports no type `{name}`")
            }
            Self::NestedExport => f.write_str("`export type` must be at the top of a file"),
        }
    }
}

/// A check error with its byte span and an optional hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckError {
    pub kind: CheckErrorKind,
    pub span: Span,
    pub help: Option<String>,
}

impl CheckError {
    pub(crate) fn syntax(span: Span, kind: &impl fmt::Display) -> Self {
        Self {
            kind: CheckErrorKind::Syntax(kind.to_string()),
            span,
            help: None,
        }
    }
}
