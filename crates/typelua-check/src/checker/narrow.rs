//! Narrowing of variable types by conditions and assignments.

use typelua_syntax::Span;
use typelua_syntax::ast::{
    BinaryOperator, Block, Expression, ExpressionKind, Statement, StatementKind, TableFieldKind,
    UnaryOperator,
};

use super::Checker;
use super::annotations::string_value;
use super::builtins::Builtin;
use crate::relations::is_assignable;
use crate::types::{FunctionType, TableType, TypeData, TypeId, TypeList};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    Next,
    Ends,
}

// A later entry wins.
pub(super) type Narrowing<'a> = Vec<(&'a [u8], TypeId)>;

pub(super) struct Condition<'a> {
    pub(super) ty: TypeId,
    pub(super) when_true: Narrowing<'a>,
    pub(super) when_false: Narrowing<'a>,
}

impl Condition<'_> {
    fn plain(ty: TypeId) -> Self {
        Self {
            ty,
            when_true: Vec::new(),
            when_false: Vec::new(),
        }
    }
}

enum Subject<'a> {
    Variable(&'a [u8]),
    TypeOf(&'a [u8]),
}

enum Tested {
    Nil,
    True,
    False,
    String(String),
}

fn last(narrowing: &Narrowing, name: &[u8]) -> Option<TypeId> {
    narrowing
        .iter()
        .rev()
        .find(|(narrowed, _)| *narrowed == name)
        .map(|&(_, ty)| ty)
}

pub(super) fn unparenthesized(expression: &Expression) -> &Expression {
    match &expression.kind {
        ExpressionKind::Parenthesized(inner) => unparenthesized(inner),
        _ => expression,
    }
}

fn kind_of(data: &TypeData) -> Option<&'static str> {
    match data {
        TypeData::Nil => Some("nil"),
        TypeData::Boolean | TypeData::True | TypeData::False => Some("boolean"),
        TypeData::Integer | TypeData::Number => Some("number"),
        TypeData::String | TypeData::Literal(_) => Some("string"),
        TypeData::Table(_) => Some("table"),
        TypeData::Function(_) => Some("function"),
        _ => None,
    }
}

// Also inside the functions the block creates.
pub(super) fn assigned_names(block: &Block, names: &mut Vec<Span>) {
    for statement in &block.statements {
        assigned_in_statement(statement, names);
    }
}

fn assigned_in_statement(statement: &Statement, names: &mut Vec<Span>) {
    match &statement.kind {
        StatementKind::Assign { targets, values } => {
            for target in targets {
                if target.kind == ExpressionKind::Name {
                    names.push(target.span);
                }
            }
            assigned_in_all(targets, names);
            assigned_in_all(values, names);
        }
        StatementKind::Function { name, body } => {
            if name.path.len() == 1 && name.method.is_none() {
                names.push(name.path[0].span);
            }
            assigned_names(&body.body, names);
        }
        StatementKind::Local { values, .. } | StatementKind::Global { values, .. } => {
            assigned_in_all(values, names);
        }
        StatementKind::GlobalFunction { body, .. } | StatementKind::LocalFunction { body, .. } => {
            assigned_names(&body.body, names);
        }
        StatementKind::Call(call) => assigned_in_expression(call, names),
        StatementKind::Do { body } => assigned_names(body, names),
        StatementKind::While { condition, body } | StatementKind::Repeat { body, condition } => {
            assigned_in_expression(condition, names);
            assigned_names(body, names);
        }
        StatementKind::If {
            branches,
            else_body,
        } => {
            for branch in branches {
                assigned_in_expression(&branch.condition, names);
                assigned_names(&branch.body, names);
            }
            if let Some(body) = else_body {
                assigned_names(body, names);
            }
        }
        StatementKind::NumericFor {
            start,
            limit,
            step,
            body,
            ..
        } => {
            assigned_in_expression(start, names);
            assigned_in_expression(limit, names);
            if let Some(step) = step {
                assigned_in_expression(step, names);
            }
            assigned_names(body, names);
        }
        StatementKind::GenericFor { values, body, .. } => {
            assigned_in_all(values, names);
            assigned_names(body, names);
        }
        StatementKind::Return { values } => assigned_in_all(values, names),
        StatementKind::GlobalAll { .. }
        | StatementKind::Break
        | StatementKind::Goto { .. }
        | StatementKind::Label { .. }
        | StatementKind::TypeAlias { .. }
        | StatementKind::Error => {}
    }
}

fn assigned_in_all(expressions: &[Expression], names: &mut Vec<Span>) {
    for expression in expressions {
        assigned_in_expression(expression, names);
    }
}

// An expression assigns only inside a function it creates.
fn assigned_in_expression(expression: &Expression, names: &mut Vec<Span>) {
    match &expression.kind {
        ExpressionKind::Function(body) => assigned_names(&body.body, names),
        ExpressionKind::Parenthesized(inner)
        | ExpressionKind::Unary { operand: inner, .. }
        | ExpressionKind::Cast { value: inner, .. }
        | ExpressionKind::Field { object: inner, .. } => assigned_in_expression(inner, names),
        ExpressionKind::Binary { left, right, .. } => {
            assigned_in_expression(left, names);
            assigned_in_expression(right, names);
        }
        ExpressionKind::Index { object, key } => {
            assigned_in_expression(object, names);
            assigned_in_expression(key, names);
        }
        ExpressionKind::Call { callee, arguments } => {
            assigned_in_expression(callee, names);
            assigned_in_all(arguments, names);
        }
        ExpressionKind::MethodCall {
            object, arguments, ..
        } => {
            assigned_in_expression(object, names);
            assigned_in_all(arguments, names);
        }
        ExpressionKind::Table { fields } => {
            for field in fields {
                match &field.kind {
                    TableFieldKind::Positional(value) | TableFieldKind::Named { value, .. } => {
                        assigned_in_expression(value, names);
                    }
                    TableFieldKind::Keyed { key, value } => {
                        assigned_in_expression(key, names);
                        assigned_in_expression(value, names);
                    }
                }
            }
        }
        ExpressionKind::Nil
        | ExpressionKind::True
        | ExpressionKind::False
        | ExpressionKind::Vararg
        | ExpressionKind::Number
        | ExpressionKind::String
        | ExpressionKind::Name
        | ExpressionKind::Error => {}
    }
}

impl<'a> Checker<'a> {
    pub(super) fn condition(
        &mut self,
        expression: &Expression,
        expected: Option<TypeId>,
    ) -> Condition<'a> {
        match &expression.kind {
            ExpressionKind::Parenthesized(inner) => self.condition(inner, expected),
            ExpressionKind::Name => {
                let ty = self.read(expression.span);
                let name = self.text(expression.span);
                let mut condition = Condition::plain(ty);
                if self.is_narrowable(name) {
                    condition.when_true.push((name, self.types.truthy(ty)));
                    condition.when_false.push((name, self.types.falsy(ty)));
                }
                condition
            }
            ExpressionKind::Unary {
                operator: UnaryOperator::Not,
                operand,
            } => {
                let inner = self.condition(operand, None);
                Condition {
                    ty: TypeId::BOOLEAN,
                    when_true: inner.when_false,
                    when_false: inner.when_true,
                }
            }
            ExpressionKind::Binary {
                operator: operator @ (BinaryOperator::And | BinaryOperator::Or),
                left,
                right,
            } => self.logical(*operator, left, right, expected),
            ExpressionKind::Binary {
                operator: operator @ (BinaryOperator::Equal | BinaryOperator::NotEqual),
                left,
                right,
            } => {
                let ty = self.binary(*operator, left, right, expression.span);
                let (when_equal, when_different) = self.equality_narrowing(left, right);
                if *operator == BinaryOperator::Equal {
                    Condition {
                        ty,
                        when_true: when_equal,
                        when_false: when_different,
                    }
                } else {
                    Condition {
                        ty,
                        when_true: when_different,
                        when_false: when_equal,
                    }
                }
            }
            _ => Condition::plain(match expected {
                Some(expected) => self.infer_expecting(expression, expected),
                None => self.infer(expression),
            }),
        }
    }

    pub(super) fn logical(
        &mut self,
        operator: BinaryOperator,
        left: &Expression,
        right: &Expression,
        expected: Option<TypeId>,
    ) -> Condition<'a> {
        let is_and = operator == BinaryOperator::And;
        // The left side of `and` gives the result only when it is false.
        let first = self.condition(left, if is_and { None } else { expected });
        let (taken, skipped) = if is_and {
            (first.when_true, first.when_false)
        } else {
            (first.when_false, first.when_true)
        };
        let before = self.scopes.snapshot();
        self.apply(&taken);
        let second = self.condition(right, expected);
        self.scopes.restore(&before);

        let (same, other) = if is_and {
            (second.when_true, second.when_false)
        } else {
            (second.when_false, second.when_true)
        };
        // `and` is true, and `or` is false, only after both sides agreed.
        let mut both = taken.clone();
        both.extend(same);
        let mut right_decided = taken;
        right_decided.extend(other);
        let one = self.either(&skipped, &right_decided);

        let kept = if is_and {
            self.types.falsy(first.ty)
        } else {
            self.types.truthy(first.ty)
        };
        let ty = self.types.union(&[kept, second.ty]);
        if is_and {
            Condition {
                ty,
                when_true: both,
                when_false: one,
            }
        } else {
            Condition {
                ty,
                when_true: one,
                when_false: both,
            }
        }
    }

    fn either(&mut self, left: &Narrowing<'a>, right: &Narrowing<'a>) -> Narrowing<'a> {
        let mut merged: Narrowing = Vec::new();
        for &(name, _) in left {
            if last(&merged, name).is_some() {
                continue;
            }
            if let (Some(one), Some(other)) = (last(left, name), last(right, name)) {
                merged.push((name, self.types.union(&[one, other])));
            }
        }
        merged
    }

    pub(super) fn apply(&mut self, narrowing: &Narrowing<'a>) {
        for &(name, ty) in narrowing {
            if let Some(variable) = self.scopes.variable(name) {
                variable.narrowed = Some(ty);
            }
        }
    }

    fn is_narrowable(&mut self, name: &[u8]) -> bool {
        self.scopes
            .variable(name)
            .is_some_and(|variable| variable.ty.is_some())
    }

    fn subject(&mut self, expression: &Expression) -> Option<Subject<'a>> {
        let expression = unparenthesized(expression);
        match &expression.kind {
            ExpressionKind::Name => Some(Subject::Variable(self.text(expression.span))),
            ExpressionKind::Call { callee, arguments } => {
                let [argument] = arguments.as_slice() else {
                    return None;
                };
                let argument = unparenthesized(argument);
                let is_type_of = argument.kind == ExpressionKind::Name
                    && self.builtin(callee) == Some(Builtin::Type);
                is_type_of.then(|| Subject::TypeOf(self.text(argument.span)))
            }
            _ => None,
        }
    }

    fn tested(&self, expression: &Expression) -> Option<Tested> {
        let expression = unparenthesized(expression);
        match expression.kind {
            ExpressionKind::Nil => Some(Tested::Nil),
            ExpressionKind::True => Some(Tested::True),
            ExpressionKind::False => Some(Tested::False),
            ExpressionKind::String => {
                Some(Tested::String(string_value(self.text(expression.span))))
            }
            _ => None,
        }
    }

    fn equality_narrowing(
        &mut self,
        left: &Expression,
        right: &Expression,
    ) -> (Narrowing<'a>, Narrowing<'a>) {
        let nothing = (Vec::new(), Vec::new());
        let sides = match (self.subject(left), self.tested(right)) {
            (Some(subject), Some(tested)) => Some((subject, tested)),
            _ => match (self.subject(right), self.tested(left)) {
                (Some(subject), Some(tested)) => Some((subject, tested)),
                _ => None,
            },
        };
        let Some((subject, tested)) = sides else {
            return nothing;
        };
        let name = match subject {
            Subject::Variable(name) | Subject::TypeOf(name) => name,
        };
        let current = self
            .scopes
            .variable(name)
            .and_then(|variable| variable.current());
        let Some(current) = current else {
            return nothing;
        };
        let (equal, different) = match (&subject, &tested) {
            (Subject::Variable(_), tested) => (
                self.equal_to(current, tested),
                self.different_from(current, tested),
            ),
            (Subject::TypeOf(_), Tested::String(kind)) => (
                self.of_kind(current, kind),
                self.types.map(current, &|data| {
                    (kind_of(data) == Some(kind.as_str())).then_some(TypeId::NEVER)
                }),
            ),
            (Subject::TypeOf(_), _) => return nothing,
        };
        (vec![(name, equal)], vec![(name, different)])
    }

    fn equal_to(&mut self, current: TypeId, tested: &Tested) -> TypeId {
        self.types.map(current, &|data| {
            if data.is_open() {
                return None;
            }
            match (tested, data) {
                (Tested::Nil, TypeData::Nil) => None,
                (Tested::True, TypeData::True) | (Tested::False, TypeData::False) => None,
                (Tested::True, TypeData::Boolean) => Some(TypeId::TRUE),
                (Tested::False, TypeData::Boolean) => Some(TypeId::FALSE),
                (Tested::String(_), TypeData::String) => None,
                (Tested::String(text), TypeData::Literal(literal)) if text == literal => None,
                _ => Some(TypeId::NEVER),
            }
        })
    }

    fn different_from(&mut self, current: TypeId, tested: &Tested) -> TypeId {
        self.types.map(current, &|data| match (tested, data) {
            (Tested::Nil, TypeData::Nil) => Some(TypeId::NEVER),
            (Tested::True, TypeData::True) | (Tested::False, TypeData::False) => {
                Some(TypeId::NEVER)
            }
            (Tested::True, TypeData::Boolean) => Some(TypeId::FALSE),
            (Tested::False, TypeData::Boolean) => Some(TypeId::TRUE),
            (Tested::String(text), TypeData::Literal(literal)) if text == literal => {
                Some(TypeId::NEVER)
            }
            _ => None,
        })
    }

    fn of_kind(&mut self, current: TypeId, kind: &str) -> TypeId {
        if current == TypeId::UNKNOWN {
            return self.any_of_kind(kind).unwrap_or(TypeId::UNKNOWN);
        }
        self.types.map(current, &|data| {
            let stays = data.is_open() || kind_of(data) == Some(kind);
            (!stays).then_some(TypeId::NEVER)
        })
    }

    fn any_of_kind(&mut self, kind: &str) -> Option<TypeId> {
        let rest = TypeList {
            types: Vec::new(),
            rest: Some(TypeId::UNKNOWN),
        };
        match kind {
            "nil" => Some(TypeId::NIL),
            "boolean" => Some(TypeId::BOOLEAN),
            "number" => Some(TypeId::NUMBER),
            "string" => Some(TypeId::STRING),
            "table" => Some(self.types.table(TableType {
                fields: Vec::new(),
                indexer: Some((TypeId::UNKNOWN, TypeId::UNKNOWN)),
            })),
            "function" => Some(self.types.function(FunctionType {
                generics: Vec::new(),
                parameters: rest.clone(),
                results: rest,
            })),
            _ => None,
        }
    }

    pub(super) fn assigned(&mut self, declared: TypeId, found: TypeId) -> Option<TypeId> {
        let TypeData::Union(members) = self.types.get(self.types.expand(declared)) else {
            return None;
        };
        let found = match self.types.get(self.types.expand(found)) {
            TypeData::Union(found) => found.clone(),
            _ => vec![found],
        };
        let mut kept = Vec::new();
        for &member in members {
            if found
                .iter()
                .any(|&one| is_assignable(&self.types, one, member))
            {
                kept.push(member);
            }
        }
        if kept.is_empty() || kept.len() == members.len() {
            return None;
        }
        Some(self.types.union(&kept))
    }

    pub(super) fn merge(
        &mut self,
        left: Vec<Option<TypeId>>,
        right: &[Option<TypeId>],
    ) -> Vec<Option<TypeId>> {
        let mut merged = Vec::new();
        for (one, other) in left.into_iter().zip(right) {
            merged.push(match (one, *other) {
                (Some(one), Some(other)) => Some(self.types.union(&[one, other])),
                _ => None,
            });
        }
        merged
    }

    // A loop body can run again after it changed these variables.
    pub(super) fn forget_assigned(&mut self, body: &Block) {
        let mut spans = Vec::new();
        assigned_names(body, &mut spans);
        let names: Vec<&[u8]> = spans.into_iter().map(|span| self.text(span)).collect();
        self.scopes.forget_narrowings(|name| names.contains(&name));
    }
}
