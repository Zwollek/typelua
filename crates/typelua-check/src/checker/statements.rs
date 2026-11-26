//! Statements, declarations and assignments.

use typelua_syntax::Span;
use typelua_syntax::ast::{
    AttributedName, Block, Expression, ExpressionKind, FunctionBody, IfBranch, Statement,
    StatementKind,
};

use super::narrow::{Flow, assigned_names, unparenthesized};
use super::{Checker, UNTYPED};
use crate::error::CheckErrorKind;
use crate::relations::is_assignable;
use crate::scope::Variable;
use crate::types::TypeId;

#[derive(Clone, Copy)]
enum Source<'e> {
    Value(&'e Expression),
    Spread(TypeId, Span),
}

impl Source<'_> {
    fn span(self) -> Span {
        match self {
            Source::Value(value) => value.span,
            Source::Spread(_, span) => span,
        }
    }
}

#[derive(Default)]
struct Assigned {
    first: Option<TypeId>,
    narrowed: Option<TypeId>,
}

// A `break` of this loop, not of an inner one.
fn has_break(block: &Block) -> bool {
    block
        .statements
        .iter()
        .any(|statement| match &statement.kind {
            StatementKind::Break => true,
            StatementKind::Do { body } => has_break(body),
            StatementKind::If {
                branches,
                else_body,
            } => {
                branches.iter().any(|branch| has_break(&branch.body))
                    || else_body.as_ref().is_some_and(has_break)
            }
            _ => false,
        })
}

impl<'a> Checker<'a> {
    pub(crate) fn chunk(&mut self, block: &Block) {
        let mut spans = Vec::new();
        assigned_names(block, &mut spans);
        self.assigned = spans.into_iter().map(|span| self.text(span)).collect();
        self.block(block);
    }

    pub(super) fn block(&mut self, block: &Block) -> Flow {
        self.enter(block);
        let flow = self.statements(block);
        self.scopes.pop();
        flow
    }

    fn enter(&mut self, block: &Block) {
        self.scopes.push();
        self.declare_labels(block);
        self.declare_aliases(block);
    }

    // Labels first, as `goto` can jump forward.
    pub(super) fn declare_labels(&mut self, block: &Block) {
        for statement in &block.statements {
            if let StatementKind::Label { name } = &statement.kind {
                let is_new = self
                    .scopes
                    .declare_label(self.text(name.span), name.span.start);
                if !is_new {
                    self.error(
                        CheckErrorKind::DuplicateLabel(self.name(name.span)),
                        name.span,
                    );
                }
            }
        }
    }

    pub(super) fn statements(&mut self, block: &Block) -> Flow {
        let mut flow = Flow::Next;
        for statement in &block.statements {
            if matches!(statement.kind, StatementKind::Label { .. }) {
                // A `goto` can come here with other narrowings.
                self.scopes.forget_narrowings(|_| true);
                flow = Flow::Next;
            } else if self.statement(statement) == Flow::Ends {
                flow = Flow::Ends;
            }
        }
        flow
    }

    pub(super) fn declare(&mut self, name: Span, is_const: bool, ty: TypeId) {
        self.scopes.declare(Variable {
            name: self.text(name),
            is_const,
            ty: Some(ty),
            is_inferred: false,
            narrowed: None,
            is_shared: false,
        });
    }

    fn sources<'e>(&mut self, values: &'e [Expression], count: usize) -> Vec<Option<Source<'e>>> {
        let (singles, spread) = match values.split_last() {
            Some((last, rest)) => match self.results_of(last) {
                Some(results) => (rest, Some((results, last.span))),
                None => (values, None),
            },
            None => (values, None),
        };
        let mut sources = Vec::new();
        for index in 0..count {
            let source = match (singles.get(index), &spread) {
                (Some(value), _) => Some(Source::Value(value)),
                (None, Some((results, span))) => {
                    Some(Source::Spread(results.at(index - singles.len()), *span))
                }
                (None, None) => None,
            };
            sources.push(source);
        }
        for value in singles.iter().skip(count) {
            self.infer(value);
        }
        sources
    }

    fn infer_source(&mut self, source: Source) -> TypeId {
        let found = match source {
            Source::Value(value) => self.infer(value),
            Source::Spread(ty, _) => ty,
        };
        self.types.widen(found)
    }

    fn check_source(
        &mut self,
        source: Source,
        expected: TypeId,
        help: impl FnOnce(&mut Self, TypeId) -> Option<String>,
    ) -> Option<TypeId> {
        let found = match source {
            Source::Value(value) => self.infer_expecting(value, expected),
            Source::Spread(ty, _) => ty,
        };
        if is_assignable(&self.types, found, expected) {
            return self.assigned(expected, found);
        }
        let help = help(self, found);
        self.mismatch(source.span(), expected, found, help);
        None
    }

    fn declaration(&mut self, variables: &[AttributedName], values: &[Expression]) {
        // Values first: in `local x = x` the right `x` is the outer one.
        let sources = self.sources(values, variables.len());
        let mut types = Vec::new();
        for (variable, source) in variables.iter().zip(sources) {
            let annotated = variable
                .annotation
                .as_ref()
                .map(|annotation| self.resolve(&annotation.value));
            let mut narrowed = None;
            let ty = match (annotated, source) {
                (Some(expected), Some(source)) => {
                    narrowed = self.check_source(source, expected, |_, _| None);
                    Some(expected)
                }
                (Some(expected), None) => Some(expected),
                (None, Some(source)) => {
                    let found = self.infer_source(source);
                    // `local x = nil` waits for its first assignment.
                    let waits = found == TypeId::NIL && variable.attribute.is_none();
                    if waits { None } else { Some(found) }
                }
                (None, None) if variable.attribute.is_some() => Some(TypeId::NIL),
                (None, None) => None,
            };
            types.push((ty, narrowed));
        }

        for (variable, (ty, narrowed)) in variables.iter().zip(types) {
            self.scopes.declare(Variable {
                name: self.text(variable.name.span),
                is_const: variable.attribute.is_some(),
                ty,
                is_inferred: variable.annotation.is_none(),
                narrowed,
                is_shared: false,
            });
        }
    }

    fn assignment(&mut self, targets: &[Expression], values: &[Expression]) {
        // Every value is read before any target changes.
        let sources = self.sources(values, targets.len());
        let mut changes = Vec::new();
        for (target, source) in targets.iter().zip(sources) {
            if target.kind != ExpressionKind::Name {
                self.infer(target);
                if let Some(source) = source {
                    self.infer_source(source);
                }
                continue;
            }
            changes.push((target.span, self.assign(target.span, source)));
        }

        for (target, assigned) in changes {
            if let Some(variable) = self.scopes.variable(self.text(target)) {
                variable.narrowed = assigned.narrowed.filter(|_| !variable.is_shared);
                if assigned.first.is_some() {
                    variable.ty = assigned.first;
                }
            }
        }
    }

    fn target(&mut self, target: Span) -> (Option<TypeId>, bool) {
        let name = self.text(target);
        let is_outer = self.scopes.is_outer(name);
        let (is_const, ty, is_inferred) = match self.scopes.variable(name) {
            Some(variable) => {
                // Assigned by an inner function, which can run at any time.
                if is_outer && !variable.is_shared {
                    variable.is_shared = true;
                    self.shared += 1;
                }
                (variable.is_const, variable.ty, variable.is_inferred)
            }
            None => (self.assignable_global(target), Some(TypeId::ANY), false),
        };
        if is_const {
            self.error(
                CheckErrorKind::AssignmentToConstant(self.name(target)),
                target,
            );
        }
        (ty, is_inferred)
    }

    fn assign(&mut self, target: Span, source: Option<Source>) -> Assigned {
        let (ty, is_inferred) = self.target(target);
        let Some(source) = source else {
            return Assigned::default();
        };
        let Some(expected) = ty else {
            let found = self.infer_source(source);
            return Assigned {
                first: (found != TypeId::NIL).then_some(found),
                narrowed: None,
            };
        };
        let narrowed = self.check_source(source, expected, |checker, found| {
            if !is_inferred {
                return None;
            }
            let found = checker.types.widen(found);
            let both = checker.types.union(&[expected, found]);
            let name = checker.name(target);
            Some(format!(
                "declare `{name}` with a type that accepts both: `{name}: {}`",
                checker.display(both)
            ))
        });
        Assigned {
            first: None,
            narrowed,
        }
    }

    fn assignable_global(&mut self, target: Span) -> bool {
        match self.undeclared_global(self.text(target)) {
            Some(is_const) => is_const,
            None => {
                self.error(CheckErrorKind::UndefinedVariable(self.name(target)), target);
                false
            }
        }
    }

    fn function_assignment(&mut self, name: Span, body: &FunctionBody) {
        let (ty, _) = self.target(name);
        let found = self.function(body, false, ty, None);
        let mut narrowed = None;
        match ty {
            Some(expected) if is_assignable(&self.types, found, expected) => {
                narrowed = self.assigned(expected, found);
            }
            Some(expected) => self.mismatch(name, expected, found, None),
            None => {}
        }
        if let Some(variable) = self.scopes.variable(self.text(name)) {
            variable.narrowed = narrowed.filter(|_| !variable.is_shared);
            if ty.is_none() {
                variable.ty = Some(found);
            }
        }
    }

    // Lua counts in integers when the start and the step are integers.
    fn loop_counter(
        &mut self,
        start: &Expression,
        limit: &Expression,
        step: Option<&Expression>,
    ) -> TypeId {
        let mut is_integer = true;
        for bound in [Some(start), step].into_iter().flatten() {
            let found = self.infer(bound);
            if !is_assignable(&self.types, found, TypeId::NUMBER) {
                self.mismatch(bound.span, TypeId::NUMBER, found, None);
            } else if self.types.expand(found) != TypeId::INTEGER {
                is_integer = false;
            }
        }
        self.check(limit, TypeId::NUMBER);
        if is_integer {
            TypeId::INTEGER
        } else {
            TypeId::NUMBER
        }
    }

    fn statement(&mut self, statement: &Statement) -> Flow {
        match &statement.kind {
            StatementKind::Local { variables, values }
            | StatementKind::Global { variables, values } => self.declaration(variables, values),
            StatementKind::GlobalAll { attribute } => {
                self.scopes.set_global_star(attribute.is_some());
            }
            StatementKind::GlobalFunction { name, body }
            | StatementKind::LocalFunction { name, body } => {
                self.declare(name.span, false, TypeId::ERROR);
                let ty = self.function(body, false, None, Some(name.span));
                if let Some(variable) = self.scopes.variable(self.text(name.span)) {
                    variable.ty = Some(ty);
                }
            }
            StatementKind::Assign { targets, values } => self.assignment(targets, values),
            StatementKind::Call(call) => {
                let ExpressionKind::Call { callee, arguments } = &call.kind else {
                    self.infer(call);
                    return Flow::Next;
                };
                let results = self.call(callee, arguments, call.span, false);
                // `error(...)` does not come back.
                if results.types.first() == Some(&TypeId::NEVER) {
                    return Flow::Ends;
                }
            }
            StatementKind::Do { body } => return self.block(body),
            StatementKind::While { condition, body } => {
                let before = self.enter_loop(body);
                let always = unparenthesized(condition).kind == ExpressionKind::True;
                let condition = self.condition(condition, None);
                self.apply(&condition.when_true);
                self.block(body);
                self.scopes.restore(&before);
                if always && !has_break(body) {
                    return Flow::Ends;
                }
            }
            StatementKind::Repeat { body, condition } => {
                let before = self.enter_loop(body);
                self.enter(body);
                self.statements(body);
                self.infer(condition);
                self.scopes.pop();
                self.scopes.restore(&before);
            }
            StatementKind::If {
                branches,
                else_body,
            } => return self.branches(branches, else_body.as_ref()),
            StatementKind::NumericFor {
                variable,
                start,
                limit,
                step,
                body,
            } => {
                let counter = self.loop_counter(start, limit, step.as_ref());
                let before = self.enter_loop(body);
                self.enter(body);
                self.declare(variable.span, true, counter);
                self.statements(body);
                self.scopes.pop();
                self.scopes.restore(&before);
            }
            StatementKind::GenericFor {
                variables,
                values,
                body,
            } => {
                for value in values {
                    self.infer(value);
                }
                let before = self.enter_loop(body);
                self.enter(body);
                // Only the first one is read-only.
                for (index, variable) in variables.iter().enumerate() {
                    self.declare(variable.span, index == 0, UNTYPED);
                }
                self.statements(body);
                self.scopes.pop();
                self.scopes.restore(&before);
            }
            StatementKind::Function { name, body } => {
                let variable = name.path[0].span;
                if name.path.len() == 1 && name.method.is_none() {
                    self.function_assignment(variable, body);
                } else {
                    // `function a.b()` changes a field of `a`.
                    self.read(variable);
                    self.function(body, name.method.is_some(), None, None);
                }
            }
            StatementKind::Goto { label } => {
                if !self.scopes.is_label(self.text(label.span)) {
                    self.error(
                        CheckErrorKind::UndefinedLabel(self.name(label.span)),
                        label.span,
                    );
                }
                return Flow::Ends;
            }
            StatementKind::Return { values } => {
                self.returns(values, statement.span);
                return Flow::Ends;
            }
            StatementKind::Break => return Flow::Ends,
            StatementKind::Label { .. }
            | StatementKind::TypeAlias { .. }
            | StatementKind::Error => {}
        }
        Flow::Next
    }

    // The body can run again, or not at all.
    fn enter_loop(&mut self, body: &Block) -> Vec<Option<TypeId>> {
        self.forget_assigned(body);
        self.scopes.snapshot()
    }

    fn branches(&mut self, branches: &[IfBranch], else_body: Option<&Block>) -> Flow {
        // One state for each branch that goes on.
        let mut exits = Vec::new();
        for branch in branches {
            let condition = self.condition(&branch.condition, None);
            let entry = self.scopes.snapshot();
            self.apply(&condition.when_true);
            if self.block(&branch.body) == Flow::Next {
                exits.push(self.scopes.snapshot());
            }
            self.scopes.restore(&entry);
            self.apply(&condition.when_false);
        }
        let last = match else_body {
            Some(body) => self.block(body),
            None => Flow::Next,
        };
        if last == Flow::Next {
            exits.push(self.scopes.snapshot());
        }

        let mut exits = exits.into_iter();
        let Some(mut merged) = exits.next() else {
            return Flow::Ends;
        };
        for exit in exits {
            merged = self.merge(merged, &exit);
        }
        self.scopes.restore(&merged);
        Flow::Next
    }
}
