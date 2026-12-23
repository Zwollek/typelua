//! Types of expressions.

use typelua_syntax::Span;
use typelua_syntax::ast::{BinaryOperator, Expression, ExpressionKind};

use super::Checker;
use super::annotations::string_value;
use super::builtins::Builtin;
use super::functions::{Own, Usage};
use super::narrow::unparenthesized;
use crate::error::CheckErrorKind;
use crate::relations::{is_assignable, is_related};
use crate::types::{TypeData, TypeId};

// Lua reads a numeral as a float when it has a fraction or an exponent.
fn is_float(text: &[u8]) -> bool {
    let is_hex = matches!(text.get(1), Some(b'x' | b'X'));
    if is_hex {
        return text.iter().any(|byte| matches!(byte, b'.' | b'p' | b'P'));
    }
    if text.iter().any(|byte| matches!(byte, b'.' | b'e' | b'E')) {
        return true;
    }
    // A decimal integer that does not fit in 64 bits is a float too.
    match std::str::from_utf8(text) {
        Ok(digits) => digits.parse::<i64>().is_err(),
        Err(_) => true,
    }
}

impl Checker<'_> {
    pub(super) fn infer(&mut self, expression: &Expression) -> TypeId {
        match &expression.kind {
            ExpressionKind::Nil => TypeId::NIL,
            ExpressionKind::True => TypeId::TRUE,
            ExpressionKind::False => TypeId::FALSE,
            ExpressionKind::Number => {
                if is_float(self.text(expression.span)) {
                    TypeId::NUMBER
                } else {
                    TypeId::INTEGER
                }
            }
            ExpressionKind::String => TypeId::STRING,
            ExpressionKind::Name => self.read(expression.span),
            ExpressionKind::Parenthesized(inner) => self.infer(inner),
            ExpressionKind::Cast { value, target } => {
                let to = self.resolve(&target.value);
                self.cast(value, to, expression.span);
                to
            }
            ExpressionKind::Function(body) => self.function(body, None, None, Own::Nothing),
            ExpressionKind::Unary { operator, operand } => self.unary(*operator, operand),
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => self.binary(*operator, left, right, expression.span),
            ExpressionKind::Field { object, name } => self.field(expression, object, *name),
            ExpressionKind::Index { object, key } => self.index(object, key),
            ExpressionKind::Call { callee, arguments } => self
                .call(callee, arguments, expression.span, Usage::Value)
                .at(0),
            ExpressionKind::MethodCall {
                object,
                method,
                arguments,
            } => self
                .method_call(object, *method, arguments, expression.span, Usage::Value)
                .at(0),
            ExpressionKind::Table { fields } => self.table(fields),
            ExpressionKind::Vararg => self.vararg(),
            ExpressionKind::Error => TypeId::ERROR,
        }
    }

    fn cast(&mut self, value: &Expression, to: TypeId, span: Span) {
        let value = unparenthesized(value);
        let from = match &value.kind {
            // A module without a file is what the cast says.
            ExpressionKind::Call { callee, arguments }
                if arguments.len() == 1 && self.builtin(callee) == Some(Builtin::Require) =>
            {
                self.check(&arguments[0], TypeId::STRING);
                return;
            }
            ExpressionKind::String if self.expects_literal(to) => {
                self.types.literal(string_value(self.text(value.span)))
            }
            // The other fields can come later.
            ExpressionKind::Table { fields } => self.table_expecting(fields, to).0,
            _ => self.infer(value),
        };
        if is_related(self.types, from, to) {
            return;
        }
        let from = self.types.widen(from);
        let to = self.display(to);
        let kind = CheckErrorKind::Cast {
            from: self.display(from),
            to: to.clone(),
        };
        let help = format!("when this is meant, cast to `any` first: `as any as {to}`");
        self.error_with_help(kind, span, help);
    }

    pub(super) fn infer_all(&mut self, expressions: &[Expression]) {
        for expression in expressions {
            self.infer(expression);
        }
    }

    pub(super) fn read(&mut self, name: Span) -> TypeId {
        let text = self.text(name);
        let Some(variable) = self.scopes.variable(text) else {
            if self.undeclared_global().is_some() {
                return TypeId::ANY;
            }
            self.error(CheckErrorKind::UndefinedVariable(self.name(name)), name);
            return TypeId::ERROR;
        };
        if let Some(ty) = variable.current() {
            // A variable without a type has its own error.
            if std::mem::take(&mut variable.known.is_unassigned) && ty != TypeId::ERROR {
                let text = self.name(name);
                let optional = self.types.union(&[ty, TypeId::NIL]);
                let help = format!(
                    "assign a value first, or declare it as `{text}: {}`",
                    self.display(optional)
                );
                self.error_with_help(CheckErrorKind::UnassignedVariable(text), name, help);
            }
            return ty;
        }
        // Never filled.
        if variable.is_empty_table {
            self.set_table_type(text, TypeId::EMPTY_TABLE);
            return TypeId::EMPTY_TABLE;
        }
        // One error is enough for a variable.
        variable.ty = Some(TypeId::ERROR);
        let text = self.name(name);
        self.error_with_help(
            CheckErrorKind::UnknownVariableType(text.clone()),
            name,
            format!("assign a value first, or declare the type, like `{text}: number?`"),
        );
        TypeId::ERROR
    }

    pub(super) fn check(&mut self, expression: &Expression, expected: TypeId) {
        if let Some(found) = self.fits(expression, expected) {
            self.mismatch(expression.span, expected, found, None);
        }
    }

    pub(super) fn fits(&mut self, expression: &Expression, expected: TypeId) -> Option<TypeId> {
        let found = self.infer_expecting(expression, expected);
        if is_assignable(self.types, found, expected) {
            None
        } else {
            Some(found)
        }
    }

    pub(super) fn infer_expecting(&mut self, expression: &Expression, expected: TypeId) -> TypeId {
        match &expression.kind {
            ExpressionKind::Parenthesized(inner) => self.infer_expecting(inner, expected),
            ExpressionKind::String if self.expects_literal(expected) => {
                self.types.literal(string_value(self.text(expression.span)))
            }
            ExpressionKind::Function(body) => {
                self.function(body, None, Some(expected), Own::Nothing)
            }
            ExpressionKind::Table { fields } => {
                let (ty, missing) = self.table_expecting(fields, expected);
                if !missing.is_empty() {
                    self.error(CheckErrorKind::MissingFields(missing), expression.span);
                }
                ty
            }
            ExpressionKind::Call { callee, arguments } => {
                let usage = Usage::Expected(expected);
                self.call(callee, arguments, expression.span, usage).at(0)
            }
            ExpressionKind::MethodCall {
                object,
                method,
                arguments,
            } => {
                let usage = Usage::Expected(expected);
                self.method_call(object, *method, arguments, expression.span, usage)
                    .at(0)
            }
            ExpressionKind::Name if self.empty_table(expression).is_some() => {
                self.table_variable(expression, expected)
            }
            ExpressionKind::Binary {
                operator: BinaryOperator::And | BinaryOperator::Or,
                ..
            } => self.condition(expression, Some(expected)).ty,
            _ => self.infer(expression),
        }
    }

    fn table_variable(&mut self, expression: &Expression, expected: TypeId) -> TypeId {
        let expanded = self.types.expand(expected);
        let target = match self.types.get(expanded) {
            TypeData::Table(_) => Some(expected),
            TypeData::Union(members) => {
                let is_table = |id: &TypeId| {
                    matches!(self.types.get(self.types.expand(*id)), TypeData::Table(_))
                };
                let mut tables = members.iter().copied().filter(is_table);
                let only = tables.next();
                only.filter(|_| tables.next().is_none())
            }
            // `any` says nothing about the table.
            TypeData::Any | TypeData::Unknown | TypeData::Error => return expected,
            _ => None,
        };
        match target {
            Some(target) => {
                self.set_table_type(self.text(expression.span), target);
                target
            }
            None => self.infer(expression),
        }
    }

    pub(super) fn expects_literal(&self, expected: TypeId) -> bool {
        let is_literal =
            |id: TypeId| matches!(self.types.get(self.types.expand(id)), TypeData::Literal(_));
        match self.types.get(self.types.expand(expected)) {
            TypeData::Union(members) => members.iter().any(|&member| is_literal(member)),
            _ => is_literal(expected),
        }
    }

    pub(super) fn expects_half(&self, expected: TypeId) -> bool {
        let is_half = |id: TypeId| {
            matches!(
                self.types.get(self.types.expand(id)),
                TypeData::True | TypeData::False
            )
        };
        match self.types.get(self.types.expand(expected)) {
            TypeData::Union(members) => members.iter().any(|&member| is_half(member)),
            _ => is_half(expected),
        }
    }

    pub(super) fn mismatch(
        &mut self,
        span: Span,
        expected: TypeId,
        found: TypeId,
        help: Option<String>,
    ) {
        // Messages say `boolean`, not `true`, unless `true` is expected.
        let found = if self.expects_half(expected) {
            found
        } else {
            self.types.widen(found)
        };
        let kind = CheckErrorKind::Mismatch {
            expected: self.display(expected),
            found: self.display(found),
        };
        match help {
            Some(help) => self.error_with_help(kind, span, help),
            None => self.error(kind, span),
        }
    }
}
