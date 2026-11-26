//! Types of expressions.

use typelua_syntax::Span;
use typelua_syntax::ast::{BinaryOperator, Expression, ExpressionKind, TableFieldKind};

use super::annotations::string_value;
use super::{Checker, UNTYPED};
use crate::error::CheckErrorKind;
use crate::relations::is_assignable;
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
                self.infer(value);
                self.resolve(&target.value)
            }
            ExpressionKind::Function(body) => self.function(body, false, None, None),
            ExpressionKind::Unary { operator, operand } => self.unary(*operator, operand),
            ExpressionKind::Binary {
                operator,
                left,
                right,
            } => self.binary(*operator, left, right, expression.span),
            ExpressionKind::Field { object, .. } => {
                self.infer(object);
                UNTYPED
            }
            ExpressionKind::Index { object, key } => {
                self.infer(object);
                self.infer(key);
                UNTYPED
            }
            ExpressionKind::Call { callee, arguments } => {
                self.call(callee, arguments, expression.span, true).at(0)
            }
            ExpressionKind::MethodCall {
                object, arguments, ..
            } => {
                self.infer(object);
                self.infer_all(arguments);
                UNTYPED
            }
            ExpressionKind::Table { fields } => {
                for field in fields {
                    match &field.kind {
                        TableFieldKind::Positional(value) | TableFieldKind::Named { value, .. } => {
                            self.infer(value);
                        }
                        TableFieldKind::Keyed { key, value } => {
                            self.infer(key);
                            self.infer(value);
                        }
                    }
                }
                UNTYPED
            }
            ExpressionKind::Vararg => self.vararg(),
            ExpressionKind::Error => TypeId::ERROR,
        }
    }

    pub(super) fn infer_all(&mut self, expressions: &[Expression]) {
        for expression in expressions {
            self.infer(expression);
        }
    }

    pub(super) fn read(&mut self, name: Span) -> TypeId {
        let text = self.text(name);
        let Some(variable) = self.scopes.variable(text) else {
            if self.undeclared_global(text).is_some() {
                return TypeId::ANY;
            }
            self.error(CheckErrorKind::UndefinedVariable(self.name(name)), name);
            return TypeId::ERROR;
        };
        if let Some(ty) = variable.current() {
            return ty;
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
        if is_assignable(&self.types, found, expected) {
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
            ExpressionKind::Function(body) => self.function(body, false, Some(expected), None),
            ExpressionKind::Binary {
                operator: BinaryOperator::And | BinaryOperator::Or,
                ..
            } => self.condition(expression, Some(expected)).ty,
            _ => self.infer(expression),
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

    pub(super) fn mismatch(
        &mut self,
        span: Span,
        expected: TypeId,
        found: TypeId,
        help: Option<String>,
    ) {
        // Messages say `boolean`, not `true`.
        let found = self.types.widen(found);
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
