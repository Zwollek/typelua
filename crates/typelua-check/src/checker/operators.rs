//! Types of operators.

use typelua_syntax::Span;
use typelua_syntax::ast::{BinaryOperator, Expression, ExpressionKind, UnaryOperator};

use super::Checker;
use super::annotations::string_value;
use crate::error::CheckErrorKind;
use crate::relations::{is_assignable, overlaps};
use crate::types::{FunctionType, TypeData, TypeId};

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

fn binary_metamethod(operator: BinaryOperator) -> Option<(&'static str, bool)> {
    use BinaryOperator::*;
    let name = match operator {
        Add => "__add",
        Subtract => "__sub",
        Multiply => "__mul",
        Divide => "__div",
        FloorDivide => "__idiv",
        Modulo => "__mod",
        Power => "__pow",
        Concat => "__concat",
        BitwiseAnd => "__band",
        BitwiseOr => "__bor",
        BitwiseXor => "__bxor",
        ShiftLeft => "__shl",
        ShiftRight => "__shr",
        Less => "__lt",
        LessEqual => "__le",
        // `a > b` is `b < a`.
        Greater => return Some(("__lt", true)),
        GreaterEqual => return Some(("__le", true)),
        Equal | NotEqual | And | Or => return None,
    };
    Some((name, false))
}

impl Checker<'_> {
    pub(super) fn unary(&mut self, operator: UnaryOperator, operand: &Expression) -> TypeId {
        let symbol = unary_symbol(operator);
        let name = match operator {
            UnaryOperator::Not => {
                self.infer(operand);
                return TypeId::BOOLEAN;
            }
            UnaryOperator::Length => return self.length(operand),
            UnaryOperator::Negate => "__unm",
            UnaryOperator::BitwiseNot => "__bnot",
        };
        let given = (self.infer(operand), operand.span);
        if let Some(result) = self.metamethod(name, &[given]) {
            return result;
        }
        if operator == UnaryOperator::BitwiseNot {
            let operand = self.integer(symbol, given);
            return self.result(operand, operand, TypeId::INTEGER);
        }
        match self.number(symbol, given) {
            Operand::Integer => TypeId::INTEGER,
            Operand::Number => TypeId::NUMBER,
            Operand::Any => TypeId::ANY,
            _ => TypeId::ERROR,
        }
    }

    // `a + b` is `__add(a, b)` when the type of `a` or `b` has `__add`.
    fn metamethod(&mut self, name: &str, operands: &[(TypeId, Span)]) -> Option<TypeId> {
        let mut found = None;
        for &(ty, _) in operands {
            found = found.or(self.field_function(ty, name));
        }
        let function = found?;
        Some(self.results_for(&function, operands).at(0))
    }

    fn field_function(&self, ty: TypeId, name: &str) -> Option<FunctionType> {
        let TypeData::Table(table) = self.types.get(self.types.bound(ty)) else {
            return None;
        };
        match self.types.get(self.types.expand(table.field(name)?)) {
            TypeData::Function(function) => Some(function.clone()),
            _ => None,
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
        let Some((name, is_swapped)) = binary_metamethod(operator) else {
            if matches!(operator, And | Or) {
                return self.logical(operator, left, right, None).ty;
            }
            self.equality(left, right, span);
            return TypeId::BOOLEAN;
        };
        let left = (self.infer(left), left.span);
        let right = (self.infer(right), right.span);
        let operands = if is_swapped {
            [right, left]
        } else {
            [left, right]
        };
        let is_ordering = matches!(operator, Less | LessEqual | Greater | GreaterEqual);
        if let Some(result) = self.metamethod(name, &operands) {
            return if is_ordering { TypeId::BOOLEAN } else { result };
        }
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
            _ => {
                self.ordering(left.0, right.0, span);
                TypeId::BOOLEAN
            }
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
        match self.types.get(self.types.bound(ty)) {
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

    fn number(&mut self, symbol: &'static str, (ty, span): (TypeId, Span)) -> Operand {
        let operand = self.operand(ty);
        match operand {
            Operand::String | Operand::Other => {
                let help = match operand {
                    Operand::String => Some("convert the value with `tonumber(...)`".to_string()),
                    _ => self.operand_help(ty),
                };
                self.operator_error(symbol, span, ty, help)
            }
            _ => operand,
        }
    }

    fn integer(&mut self, symbol: &'static str, (ty, span): (TypeId, Span)) -> Operand {
        let operand = self.operand(ty);
        match operand {
            Operand::Number => {
                let help = "bitwise operators need `integer` values".to_string();
                self.operator_error(symbol, span, ty, Some(help))
            }
            Operand::String | Operand::Other => {
                let help = self.operand_help(ty);
                self.operator_error(symbol, span, ty, help)
            }
            _ => operand,
        }
    }

    fn concatenated(&mut self, (ty, span): (TypeId, Span)) -> Operand {
        let operand = self.operand(ty);
        if operand != Operand::Other {
            return operand;
        }
        let help = self
            .operand_help(ty)
            .unwrap_or_else(|| "convert the value with `tostring(...)`".to_string());
        self.operator_error("..", span, ty, Some(help))
    }

    fn length(&mut self, expression: &Expression) -> TypeId {
        // `t[#t + 1] = v` on a table that waits for its type.
        if self.empty_table(expression).is_some() {
            return TypeId::INTEGER;
        }
        let ty = self.infer(expression);
        if let Some(result) = self.metamethod("__len", &[(ty, expression.span)]) {
            return result;
        }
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
        match self.types.get(self.types.bound(ty)) {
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
        let is_optional = ty != TypeId::NIL && is_assignable(self.types, TypeId::NIL, ty);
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

    fn ordering(&mut self, left: TypeId, right: TypeId, span: Span) {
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
            || overlaps(self.types, some_left, some_right);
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
