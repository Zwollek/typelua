//! Narrowing of variable and field types by conditions and assignments.

use typelua_syntax::Span;
use typelua_syntax::ast::{
    BinaryOperator, Block, Expression, ExpressionKind, Statement, StatementKind, TableFieldKind,
    UnaryOperator,
};

use super::Checker;
use super::annotations::string_value;
use super::builtins::Builtin;
use crate::relations::is_assignable;
use crate::scope::Known;
use crate::types::{FunctionType, TableType, TypeData, TypeId, TypeList};

/// Whether the statement after this one can run.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Flow {
    /// It can.
    Next,
    /// It cannot: this one returns, breaks, jumps or never returns.
    Ends,
}

/// A variable and the fields read from it, like `a.b.c`.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Path<'a> {
    pub(super) root: &'a [u8],
    pub(super) fields: Vec<&'a [u8]>,
}

// A later entry wins.
pub(super) type Narrowing<'a> = Vec<(Path<'a>, TypeId)>;

/// A tested expression and what its result tells about variables.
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

/// The constant that a value is compared with.
enum Tested {
    Nil,
    True,
    False,
    String(String),
}

/// What a condition asks about a value.
enum Test {
    /// `x`.
    Truthy,
    /// `not x`.
    Falsy,
    /// `x == nil`.
    Equal(Tested),
    /// `x ~= nil`.
    Different(Tested),
    /// `type(x) == "string"`.
    Kind(String),
    /// `type(x) ~= "string"`.
    NotKind(String),
}

fn last(narrowing: &Narrowing, path: &Path) -> Option<TypeId> {
    narrowing
        .iter()
        .rev()
        .find(|(narrowed, _)| narrowed == path)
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

/// The names that a block assigns.
#[derive(Default)]
pub(super) struct Assignments {
    pub(super) variables: Vec<Span>,
    /// Variables with an assigned field or element.
    pub(super) roots: Vec<Span>,
}

fn root(target: &Expression) -> Option<Span> {
    match &target.kind {
        ExpressionKind::Name => Some(target.span),
        ExpressionKind::Field { object, .. } | ExpressionKind::Index { object, .. } => root(object),
        ExpressionKind::Parenthesized(inner) => root(inner),
        _ => None,
    }
}

// Also inside the functions the block creates.
pub(super) fn assigned_names(block: &Block, names: &mut Assignments) {
    for statement in &block.statements {
        assigned_in_statement(statement, names);
    }
}

fn assigned_in_statement(statement: &Statement, names: &mut Assignments) {
    match &statement.kind {
        StatementKind::Assign { targets, values } => {
            for target in targets {
                if target.kind == ExpressionKind::Name {
                    names.variables.push(target.span);
                } else if let Some(root) = root(target) {
                    names.roots.push(root);
                }
            }
            assigned_in_all(targets, names);
            assigned_in_all(values, names);
        }
        StatementKind::Function { name, body } => {
            if name.path.len() == 1 && name.method.is_none() {
                names.variables.push(name.path[0].span);
            } else {
                names.roots.push(name.path[0].span);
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

fn assigned_in_all(expressions: &[Expression], names: &mut Assignments) {
    for expression in expressions {
        assigned_in_expression(expression, names);
    }
}

// An expression assigns only inside a function it creates.
fn assigned_in_expression(expression: &Expression, names: &mut Assignments) {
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
            ExpressionKind::Name | ExpressionKind::Field { .. } => {
                let mut condition = Condition::plain(self.infer(expression));
                if let Some(path) = self.path(expression) {
                    self.narrow_path(&path, &Test::Truthy, &mut condition.when_true);
                    self.narrow_path(&path, &Test::Falsy, &mut condition.when_false);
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
        for (path, _) in left {
            if last(&merged, path).is_some() {
                continue;
            }
            if let (Some(one), Some(other)) = (last(left, path), last(right, path)) {
                merged.push((path.clone(), self.types.union(&[one, other])));
            }
        }
        merged
    }

    pub(super) fn apply(&mut self, narrowing: &Narrowing<'a>) {
        for (path, ty) in narrowing {
            self.set_known(path, Some(*ty));
        }
    }

    // The fields below the path are forgotten.
    pub(super) fn set_known(&mut self, path: &Path<'a>, ty: Option<TypeId>) {
        let Some(variable) = self.scopes.variable(path.root) else {
            return;
        };
        if path.fields.is_empty() {
            variable.known.narrowed = ty;
            return;
        }
        let paths = &mut variable.known.paths;
        if ty.is_some() {
            paths.retain(|(fields, _)| *fields != path.fields);
        } else {
            paths.retain(|(fields, _)| !fields.starts_with(&path.fields));
        }
        if let Some(ty) = ty {
            paths.push((path.fields.clone(), ty));
        }
    }

    pub(super) fn path(&self, expression: &Expression) -> Option<Path<'a>> {
        match &expression.kind {
            ExpressionKind::Parenthesized(inner) => self.path(inner),
            ExpressionKind::Name => Some(Path {
                root: self.text(expression.span),
                fields: Vec::new(),
            }),
            ExpressionKind::Field { object, name } => {
                let mut path = self.path(object)?;
                path.fields.push(self.text(name.span));
                Some(path)
            }
            _ => None,
        }
    }

    pub(super) fn known(&mut self, path: &Path<'a>) -> Option<TypeId> {
        let variable = self.scopes.variable(path.root)?;
        let paths = &variable.known.paths;
        let known = paths.iter().find(|(fields, _)| *fields == path.fields);
        known.map(|&(_, ty)| ty)
    }

    pub(super) fn path_type(&mut self, path: &Path<'a>) -> Option<TypeId> {
        let mut ty = self.scopes.variable(path.root)?.current()?;
        for count in 1..=path.fields.len() {
            let prefix = Path {
                root: path.root,
                fields: path.fields[..count].to_vec(),
            };
            ty = match self.known(&prefix) {
                Some(known) => known,
                None => {
                    let field = String::from_utf8_lossy(path.fields[count - 1]);
                    self.field_type(ty, &field)?
                }
            };
        }
        Some(ty)
    }

    fn narrow_path(&mut self, path: &Path<'a>, test: &Test, narrowing: &mut Narrowing<'a>) {
        let Some(current) = self.path_type(path) else {
            return;
        };
        // Keeps the members of a union that can pass the test.
        if let Some((field, parent)) = path.fields.split_last() {
            let parent = Path {
                root: path.root,
                fields: parent.to_vec(),
            };
            if let Some(kept) = self.members_passing(&parent, field, test) {
                narrowing.push((parent, kept));
            }
        }
        narrowing.push((path.clone(), self.narrow(current, test)));
    }

    fn members_passing(&mut self, path: &Path<'a>, field: &[u8], test: &Test) -> Option<TypeId> {
        let ty = self.path_type(path)?;
        let TypeData::Union(members) = self.types.get(self.types.expand(ty)) else {
            return None;
        };
        let members = members.clone();
        let field = String::from_utf8_lossy(field);
        let mut kept = Vec::new();
        for &member in &members {
            let passes = match self.field_type(member, &field) {
                Some(ty) => self.narrow(ty, test) != TypeId::NEVER,
                None => false,
            };
            if passes {
                kept.push(member);
            }
        }
        (kept.len() < members.len()).then(|| self.types.union(&kept))
    }

    fn narrow(&mut self, ty: TypeId, test: &Test) -> TypeId {
        match test {
            Test::Truthy => self.types.truthy(ty),
            Test::Falsy => self.types.falsy(ty),
            Test::Equal(tested) => self.equal_to(ty, tested),
            Test::Different(tested) => self.different_from(ty, tested),
            Test::Kind(kind) => self.of_kind(ty, kind),
            Test::NotKind(kind) => self.types.map(ty, &|data| {
                (kind_of(data) == Some(kind.as_str())).then_some(TypeId::NEVER)
            }),
        }
    }

    fn subject(&mut self, expression: &Expression) -> Option<(Path<'a>, bool)> {
        let expression = unparenthesized(expression);
        if let ExpressionKind::Call { callee, arguments } = &expression.kind {
            let [argument] = arguments.as_slice() else {
                return None;
            };
            if self.builtin(callee) != Some(Builtin::Type) {
                return None;
            }
            return Some((self.path(argument)?, true));
        }
        Some((self.path(expression)?, false))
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
        let (mut equal, mut different) = (Vec::new(), Vec::new());
        let sides = match (self.subject(left), self.tested(right)) {
            (Some(subject), Some(tested)) => Some((subject, tested)),
            _ => match (self.subject(right), self.tested(left)) {
                (Some(subject), Some(tested)) => Some((subject, tested)),
                _ => None,
            },
        };
        let tests = match sides {
            Some(((path, false), tested)) => {
                let same = match &tested {
                    Tested::Nil => Tested::Nil,
                    Tested::True => Tested::True,
                    Tested::False => Tested::False,
                    Tested::String(text) => Tested::String(text.clone()),
                };
                Some((path, Test::Equal(tested), Test::Different(same)))
            }
            Some(((path, true), Tested::String(kind))) => {
                Some((path, Test::Kind(kind.clone()), Test::NotKind(kind)))
            }
            _ => None,
        };
        if let Some((path, when_equal, when_different)) = tests {
            self.narrow_path(&path, &when_equal, &mut equal);
            self.narrow_path(&path, &when_different, &mut different);
        }
        (equal, different)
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
                .any(|&one| is_assignable(self.types, one, member))
            {
                kept.push(member);
            }
        }
        if kept.is_empty() || kept.len() == members.len() {
            return None;
        }
        Some(self.types.union(&kept))
    }

    pub(super) fn merge(&mut self, left: Vec<Known<'a>>, right: &[Known<'a>]) -> Vec<Known<'a>> {
        let mut merged = Vec::new();
        for (one, other) in left.into_iter().zip(right) {
            let narrowed = match (one.narrowed, other.narrowed) {
                (Some(one), Some(other)) => Some(self.types.union(&[one, other])),
                _ => None,
            };
            let mut paths = Vec::new();
            for (fields, ty) in one.paths {
                let same = other.paths.iter().find(|(others, _)| *others == fields);
                if let Some(&(_, other)) = same {
                    paths.push((fields, self.types.union(&[ty, other])));
                }
            }
            merged.push(Known {
                narrowed,
                paths,
                is_unassigned: one.is_unassigned || other.is_unassigned,
            });
        }
        merged
    }

    pub(super) fn names(&self, spans: Vec<Span>) -> Vec<&'a [u8]> {
        spans.into_iter().map(|span| self.text(span)).collect()
    }

    // A loop body can run again after it changed these variables.
    pub(super) fn forget_assigned(&mut self, body: &Block) {
        let mut assignments = Assignments::default();
        assigned_names(body, &mut assignments);
        let variables = self.names(assignments.variables);
        let roots = self.names(assignments.roots);
        self.scopes
            .forget_narrowings(|name| variables.contains(&name));
        self.scopes.forget_paths(|name| roots.contains(&name));
    }
}
