//! Types of operators.

use typelua_syntax::Span;
use typelua_syntax::ast::{BinaryOperator, Expression, ExpressionKind, UnaryOperator};

use super::Checker;
use super::annotations::string_value;
use crate::error::CheckErrorKind;
use crate::relations::{is_assignable, overlaps};
use crate::types::{TypeData, TypeId};

// The members of a union must agree.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Operand {
    Any,
    Error,
    Integer,
    Number,
    String,
    Other,
}

fn unary_symbol(operator: UnaryOperator) -> &'static str {
    match operator {
        UnaryOperator::Negate => "-",
        UnaryOperator::Not => "not",
        UnaryOperator::Length => "#",
        UnaryOperator::BitwiseNot => "~",
    }
}

fn binary_symbol(operator: BinaryOperator) -> &'static str {
    use BinaryOperator::*;
    match operator {
        Add => "+",
        Subtract => "-",
        Multiply => "*",
        Divide => "/",
        FloorDivide => "//",
        Modulo => "%",
        Power => "^",
        Concat => "..",
        Equal => "==",
        NotEqual => "~=",
        Less => "<",
        LessEqual => "<=",
        Greater => ">",
        GreaterEqual => ">=",
        And => "and",
        Or => "or",
        BitwiseAnd => "&",
        BitwiseOr => "|",
        BitwiseXor => "~",
        ShiftLeft => "<<",
        ShiftRight => ">>",
    }
}

impl Checker<'_> {
    pub(super) fn unary(&mut self, operator: UnaryOperator, operand: &Expression) -> TypeId {
        let symbol = unary_symbol(operator);
        match operator {
            UnaryOperator::Not => {
                self.infer(operand);
                TypeId::BOOLEAN
            }
            UnaryOperator::Negate => match self.number(symbol, operand) {
                Operand::Integer => TypeId::INTEGER,
                Operand::Number => TypeId::NUMBER,
                Operand::Any => TypeId::ANY,
                _ => TypeId::ERROR,
            },
            UnaryOperator::BitwiseNot => {
                let operand = self.integer(symbol, operand);
                self.result(operand, operand, TypeId::INTEGER)
            }
            UnaryOperator::Length => self.length(operand),
        }
    }

    pub(super) fn binary(
        &mut self,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
        span: Span,
    ) -> TypeId {
        use BinaryOperator::*;
        let symbol = binary_symbol(operator);
        match operator {
            Add | Subtract | Multiply | FloorDivide | Modulo => {
                let left = self.number(symbol, left);
                let right = self.number(symbol, right);
                let both_integers = left == Operand::Integer && right == Operand::Integer;
                let exact = if both_integers {
                    TypeId::INTEGER
                } else {
                    TypeId::NUMBER
                };
                self.result(left, right, exact)
            }
            Divide | Power => {
                let left = self.number(symbol, left);
                let right = self.number(symbol, right);
                self.result(left, right, TypeId::NUMBER)
            }
            BitwiseAnd | BitwiseOr | BitwiseXor | ShiftLeft | ShiftRight => {
                let left = self.integer(symbol, left);
                let right = self.integer(symbol, right);
                self.result(left, right, TypeId::INTEGER)
            }
            Concat => {
                let left = self.concatenated(left);
                let right = self.concatenated(right);
                self.result(left, right, TypeId::STRING)
            }
            Less | LessEqual | Greater | GreaterEqual => {
                self.ordering(left, right, span);
                TypeId::BOOLEAN
            }
            Equal | NotEqual => {
                self.equality(left, right, span);
                TypeId::BOOLEAN
            }
            And | Or => self.logical(operator, left, right, None).ty,
        }
    }

    // `any` gives `any`, an error stays quiet.
    fn result(&self, left: Operand, right: Operand, exact: TypeId) -> TypeId {
        if left == Operand::Error || right == Operand::Error {
            TypeId::ERROR
        } else if left == Operand::Any || right == Operand::Any {
            TypeId::ANY
        } else {
            exact
        }
    }

    fn operand(&self, ty: TypeId) -> Operand {
        match self.types.get(self.types.expand(ty)) {
            TypeData::Any => Operand::Any,
            TypeData::Error => Operand::Error,
            TypeData::Integer => Operand::Integer,
            TypeData::Number => Operand::Number,
            TypeData::String | TypeData::Literal(_) => Operand::String,
            TypeData::Union(members) => {
                let mut all = Operand::Error;
                for (index, &member) in members.iter().enumerate() {
                    let one = self.operand(member);
                    let is_numeric =
                        |operand| matches!(operand, Operand::Integer | Operand::Number);
                    all = if index == 0 || all == one {
                        one
                    } else if is_numeric(all) && is_numeric(one) {
                        Operand::Number
                    } else {
                        return Operand::Other;
                    };
                }
                all
            }
            _ => Operand::Other,
        }
    }

    fn number(&mut self, symbol: &'static str, expression: &Expression) -> Operand {
        let ty = self.infer(expression);
        let operand = self.operand(ty);
        match operand {
            Operand::String | Operand::Other => {
                let help = match operand {
                    Operand::String => Some("convert the value with `tonumber(...)`".to_string()),
                    _ => self.operand_help(ty),
                };
                self.operator_error(symbol, expression.span, ty, help)
            }
            _ => operand,
        }
    }

    fn integer(&mut self, symbol: &'static str, expression: &Expression) -> Operand {
        let ty = self.infer(expression);
        let operand = self.operand(ty);
        match operand {
            Operand::Number => {
                let help = "bitwise operators need `integer` values".to_string();
                self.operator_error(symbol, expression.span, ty, Some(help))
            }
            Operand::String | Operand::Other => {
                let help = self.operand_help(ty);
                self.operator_error(symbol, expression.span, ty, help)
            }
            _ => operand,
        }
    }

    fn concatenated(&mut self, expression: &Expression) -> Operand {
        let ty = self.infer(expression);
        let operand = self.operand(ty);
        if operand != Operand::Other {
            return operand;
        }
        let help = self
            .operand_help(ty)
            .unwrap_or_else(|| "convert the value with `tostring(...)`".to_string());
        self.operator_error("..", expression.span, ty, Some(help))
    }

    fn length(&mut self, expression: &Expression) -> TypeId {
        // `t[#t + 1] = v` on a table that waits for its type.
        if self.empty_table(expression).is_some() {
            return TypeId::INTEGER;
        }
        let ty = self.infer(expression);
        match self.operand(ty) {
            Operand::Error => TypeId::ERROR,
            Operand::Any => TypeId::ANY,
            Operand::String => TypeId::INTEGER,
            _ if self.is_sequence(ty) => TypeId::INTEGER,
            _ => {
                let help = self.operand_help(ty);
                self.operator_error("#", expression.span, ty, help);
                TypeId::ERROR
            }
        }
    }

    fn is_sequence(&self, ty: TypeId) -> bool {
        match self.types.get(self.types.expand(ty)) {
            TypeData::Table(table) => {
                matches!(table.indexer, Some((TypeId::INTEGER, _)))
            }
            TypeData::Union(members) => members.iter().all(|&member| self.is_sequence(member)),
            _ => false,
        }
    }

    fn operand_help(&self, ty: TypeId) -> Option<String> {
        if ty == TypeId::UNKNOWN {
            let help = "check the type with `type(...)` first, or cast the value with `as`";
            return Some(help.to_string());
        }
        let is_optional = ty != TypeId::NIL && is_assignable(&self.types, TypeId::NIL, ty);
        is_optional.then(|| "this value can be `nil`; check for `nil` first".to_string())
    }

    fn operator_error(
        &mut self,
        operator: &'static str,
        span: Span,
        ty: TypeId,
        help: Option<String>,
    ) -> Operand {
        let ty = self.types.widen(ty);
        let kind = CheckErrorKind::Operator {
            operator,
            operand: self.display(ty),
        };
        match help {
            Some(help) => self.error_with_help(kind, span, help),
            None => self.error(kind, span),
        }
        Operand::Error
    }

    fn ordering(&mut self, left: &Expression, right: &Expression, span: Span) {
        let (left, right) = (self.infer(left), self.infer(right));
        let is_fine = matches!(
            (self.operand(left), self.operand(right)),
            (Operand::Any | Operand::Error, _)
                | (_, Operand::Any | Operand::Error)
                | (
                    Operand::Integer | Operand::Number,
                    Operand::Integer | Operand::Number
                )
                | (Operand::String, Operand::String)
        );
        if !is_fine {
            self.comparison_error(left, right, span);
        }
    }

    fn equality(&mut self, left: &Expression, right: &Expression, span: Span) {
        self.check_type_name(left, right);
        self.check_type_name(right, left);
        let (left, right) = (self.compared(left), self.compared(right));
        // Comparing with `nil` is always fine.
        let (some_left, some_right) = (self.types.without_nil(left), self.types.without_nil(right));
        let is_fine = some_left == TypeId::NEVER
            || some_right == TypeId::NEVER
            || overlaps(&self.types, some_left, some_right);
        if !is_fine {
            let (left, right) = (self.shown(left, right), self.shown(right, left));
            self.comparison_error(left, right, span);
        }
    }

    fn shown(&self, ty: TypeId, other: TypeId) -> TypeId {
        let is_literal = matches!(self.types.get(ty), TypeData::Literal(_));
        if is_literal && !self.expects_literal(other) {
            TypeId::STRING
        } else {
            ty
        }
    }

    // A literal type, so `kind == "okk"` is caught.
    fn compared(&mut self, expression: &Expression) -> TypeId {
        match &expression.kind {
            ExpressionKind::Parenthesized(inner) => self.compared(inner),
            ExpressionKind::String => self.types.literal(string_value(self.text(expression.span))),
            _ => self.infer(expression),
        }
    }

    fn comparison_error(&mut self, left: TypeId, right: TypeId, span: Span) {
        let (wide_left, wide_right) = (self.types.widen(left), self.types.widen(right));
        // `true` against `false` is the one case where the halves matter.
        let (left, right) = if wide_left == wide_right {
            (left, right)
        } else {
            (wide_left, wide_right)
        };
        let kind = CheckErrorKind::Comparison {
            left: self.display(left),
            right: self.display(right),
        };
        self.error(kind, span);
    }
}
