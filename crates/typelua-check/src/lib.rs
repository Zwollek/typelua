//! Name checks for TypeLua.

use core::fmt;

use typelua_syntax::Span;
use typelua_syntax::ast::{
    AttributedName, Block, Chunk, Expression, ExpressionKind, FunctionBody, Statement,
    StatementKind, TableFieldKind,
};

/// Globals of the standard library.
// TODO move to the constant file later.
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

/// A check error category.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckErrorKind {
    /// A variable is used before it is declared.
    UndefinedVariable,

    /// A read-only variable is assigned.
    AssignmentToConstant,

    /// A `goto` has no visible label.
    UndefinedLabel,

    /// A label has the same name as a visible one.
    DuplicateLabel,
}

// TEMP
impl fmt::Display for CheckErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UndefinedVariable => "undefined variable",
            Self::AssignmentToConstant => "assignment to a read-only variable",
            Self::UndefinedLabel => "undefined label",
            Self::DuplicateLabel => "duplicate label",
        })
    }
}

/// A check error with its byte span.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckError {
    pub kind: CheckErrorKind,
    pub span: Span,
}

/// Checks a parsed chunk.
pub fn check<S: AsRef<[u8]> + ?Sized>(chunk: &Chunk, source: &S) -> Vec<CheckError> {
    let mut resolver = Resolver {
        source: source.as_ref(),
        scopes: Vec::new(),
        function_start: 0,
        errors: Vec::new(),
    };
    resolver.block(&chunk.block);
    resolver.errors.sort_by_key(|error| error.span.start);
    resolver.errors
}

struct Resolver<'a> {
    source: &'a [u8],
    scopes: Vec<Scope<'a>>,
    function_start: usize,
    errors: Vec<CheckError>,
}

struct Scope<'a> {
    variables: Vec<(&'a [u8], bool)>,
    global_star: Option<bool>,
    labels: Vec<(&'a [u8], usize)>,
}

impl<'a> Resolver<'a> {
    fn text(&self, span: Span) -> &'a [u8] {
        &self.source[span.start..span.end]
    }

    fn error(&mut self, kind: CheckErrorKind, span: Span) {
        self.errors.push(CheckError { kind, span });
    }

    fn lookup(&self, name: &[u8]) -> Option<bool> {
        for scope in self.scopes.iter().rev() {
            for &(declared, is_const) in scope.variables.iter().rev() {
                if declared == name {
                    return Some(is_const);
                }
            }
        }
        for scope in self.scopes.iter().rev() {
            if scope.global_star.is_some() {
                return scope.global_star;
            }
        }
        let is_standard = STANDARD_GLOBALS
            .iter()
            .any(|global| global.as_bytes() == name);
        is_standard.then_some(false)
    }

    fn is_label(&self, name: &[u8]) -> bool {
        self.scopes[self.function_start..]
            .iter()
            .flat_map(|scope| &scope.labels)
            .any(|&(label, _)| label == name)
    }

    fn declare(&mut self, span: Span, is_const: bool) {
        self.declare_name(self.text(span), is_const);
    }

    fn declare_name(&mut self, name: &'a [u8], is_const: bool) {
        self.scope().variables.push((name, is_const));
    }

    fn scope(&mut self) -> &mut Scope<'a> {
        self.scopes.last_mut().expect("declared inside a block")
    }

    fn declaration(&mut self, variables: &[AttributedName], values: &[Expression]) {
        // Values first: in `local x = x` the right `x` is the outer one.
        self.expressions(values);
        for variable in variables {
            self.declare(variable.name.span, variable.attribute.is_some());
        }
    }

    fn read(&mut self, span: Span) {
        if self.lookup(self.text(span)).is_none() {
            self.error(CheckErrorKind::UndefinedVariable, span);
        }
    }

    fn assign(&mut self, span: Span) {
        match self.lookup(self.text(span)) {
            None => self.error(CheckErrorKind::UndefinedVariable, span),
            Some(true) => self.error(CheckErrorKind::AssignmentToConstant, span),
            Some(false) => {}
        }
    }

    fn block(&mut self, block: &Block) {
        self.enter(block);
        self.statements(block);
        self.scopes.pop();
    }

    fn enter(&mut self, block: &Block) {
        // Labels first, as `goto` can jump forward.
        let mut labels = Vec::new();
        for statement in &block.statements {
            if let StatementKind::Label { name } = &statement.kind {
                let text = self.text(name.span);
                let start = name.span.start;
                // Only an earlier label is a duplicate.
                let is_duplicate = self.scopes[self.function_start..]
                    .iter()
                    .flat_map(|scope| &scope.labels)
                    .chain(&labels)
                    .any(|&(label, at)| label == text && at < start);
                if is_duplicate {
                    self.error(CheckErrorKind::DuplicateLabel, name.span);
                }
                labels.push((text, start));
            }
        }
        self.scopes.push(Scope {
            variables: Vec::new(),
            global_star: None,
            labels,
        });
    }

    fn function(&mut self, function: &FunctionBody, is_method: bool) {
        let outer_start = std::mem::replace(&mut self.function_start, self.scopes.len());
        self.enter(&function.body);
        if is_method {
            self.declare_name(b"self", false);
        }
        for parameter in &function.parameters {
            self.declare(parameter.name.span, false);
        }
        if let Some(name) = function.vararg.as_ref().and_then(|vararg| vararg.name) {
            self.declare(name.span, false);
        }
        self.statements(&function.body);
        self.scopes.pop();
        self.function_start = outer_start;
    }

    fn statements(&mut self, block: &Block) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    fn statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Local { variables, values }
            | StatementKind::Global { variables, values } => self.declaration(variables, values),
            StatementKind::GlobalAll { attribute } => {
                self.scope().global_star = Some(attribute.is_some());
            }
            StatementKind::GlobalFunction { name, body } => {
                self.declare(name.span, false);
                self.function(body, false);
            }
            StatementKind::Assign { targets, values } => {
                for target in targets {
                    match target.kind {
                        ExpressionKind::Name => self.assign(target.span),
                        _ => self.expression(target),
                    }
                }
                self.expressions(values);
            }
            StatementKind::Call(call) => self.expression(call),
            StatementKind::Do { body } => self.block(body),
            StatementKind::While { condition, body } => {
                self.expression(condition);
                self.block(body);
            }
            StatementKind::Repeat { body, condition } => {
                self.enter(body);
                self.statements(body);
                self.expression(condition);
                self.scopes.pop();
            }
            StatementKind::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    self.expression(&branch.condition);
                    self.block(&branch.body);
                }
                if let Some(body) = else_body {
                    self.block(body);
                }
            }
            StatementKind::NumericFor {
                variable,
                start,
                limit,
                step,
                body,
            } => {
                self.expression(start);
                self.expression(limit);
                if let Some(step) = step {
                    self.expression(step);
                }
                self.enter(body);
                self.declare(variable.span, true);
                self.statements(body);
                self.scopes.pop();
            }
            StatementKind::GenericFor {
                variables,
                values,
                body,
            } => {
                self.expressions(values);
                self.enter(body);
                // Only the first one is read-only.
                for (index, variable) in variables.iter().enumerate() {
                    self.declare(variable.span, index == 0);
                }
                self.statements(body);
                self.scopes.pop();
            }
            StatementKind::Function { name, body } => {
                let variable = name.path[0].span;
                if name.path.len() == 1 && name.method.is_none() {
                    // `function f()` assigns to `f`.
                    self.assign(variable);
                } else {
                    // `function a.b()` changes a field of `a`.
                    self.read(variable);
                }
                self.function(body, name.method.is_some());
            }
            StatementKind::LocalFunction { name, body } => {
                self.declare(name.span, false);
                self.function(body, false);
            }
            StatementKind::Goto { label } => {
                if !self.is_label(self.text(label.span)) {
                    self.error(CheckErrorKind::UndefinedLabel, label.span);
                }
            }
            StatementKind::Return { values } => self.expressions(values),
            StatementKind::Break
            | StatementKind::Label { .. }
            | StatementKind::TypeAlias { .. }
            | StatementKind::Error => {}
        }
    }

    fn expressions(&mut self, expressions: &[Expression]) {
        for expression in expressions {
            self.expression(expression);
        }
    }

    fn expression(&mut self, expression: &Expression) {
        match &expression.kind {
            ExpressionKind::Name => self.read(expression.span),
            ExpressionKind::Parenthesized(inner) => self.expression(inner),
            ExpressionKind::Unary { operand, .. } => self.expression(operand),
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            ExpressionKind::Field { object, .. } => self.expression(object),
            ExpressionKind::Index { object, key } => {
                self.expression(object);
                self.expression(key);
            }
            ExpressionKind::Call { callee, arguments } => {
                self.expression(callee);
                self.expressions(arguments);
            }
            ExpressionKind::MethodCall {
                object, arguments, ..
            } => {
                self.expression(object);
                self.expressions(arguments);
            }
            ExpressionKind::Table { fields } => {
                for field in fields {
                    match &field.kind {
                        TableFieldKind::Positional(value) | TableFieldKind::Named { value, .. } => {
                            self.expression(value)
                        }
                        TableFieldKind::Keyed { key, value } => {
                            self.expression(key);
                            self.expression(value);
                        }
                    }
                }
            }
            ExpressionKind::Function(body) => self.function(body, false),
            ExpressionKind::Cast { value, .. } => self.expression(value),
            ExpressionKind::Nil
            | ExpressionKind::True
            | ExpressionKind::False
            | ExpressionKind::Vararg
            | ExpressionKind::Number
            | ExpressionKind::String
            | ExpressionKind::Error => {}
        }
    }
}

#[cfg(test)]
mod tests;
