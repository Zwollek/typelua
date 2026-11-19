//! Statements, declarations and assignments.

use typelua_syntax::Span;
use typelua_syntax::ast::{
    AttributedName, Block, Expression, ExpressionKind, FunctionBody, Statement, StatementKind,
};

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

impl<'a> Checker<'a> {
    pub(crate) fn block(&mut self, block: &Block) {
        self.enter(block);
        self.statements(block);
        self.scopes.pop();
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

    pub(super) fn statements(&mut self, block: &Block) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    pub(super) fn declare(&mut self, name: Span, is_const: bool, ty: TypeId) {
        self.scopes.declare(Variable {
            name: self.text(name),
            is_const,
            ty: Some(ty),
            is_inferred: false,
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
        match source {
            Source::Value(value) => self.infer(value),
            Source::Spread(ty, _) => ty,
        }
    }

    fn source_fits(&mut self, source: Source, expected: TypeId) -> Option<TypeId> {
        match source {
            Source::Value(value) => self.fits(value, expected),
            Source::Spread(ty, _) => (!is_assignable(&self.types, ty, expected)).then_some(ty),
        }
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
            let ty = match (annotated, source) {
                (Some(expected), Some(source)) => {
                    if let Some(found) = self.source_fits(source, expected) {
                        self.mismatch(source.span(), expected, found, None);
                    }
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
            types.push(ty);
        }

        for (variable, ty) in variables.iter().zip(types) {
            self.scopes.declare(Variable {
                name: self.text(variable.name.span),
                is_const: variable.attribute.is_some(),
                ty,
                is_inferred: variable.annotation.is_none(),
            });
        }
    }

    fn assignment(&mut self, targets: &[Expression], values: &[Expression]) {
        // Every value is read before any target changes.
        let sources = self.sources(values, targets.len());
        let mut first_types = Vec::new();
        for (target, source) in targets.iter().zip(sources) {
            if target.kind != ExpressionKind::Name {
                self.infer(target);
                if let Some(source) = source {
                    self.infer_source(source);
                }
                continue;
            }
            if let Some(found) = self.assign(target.span, source) {
                first_types.push((target.span, found));
            }
        }

        for (target, found) in first_types {
            if let Some(variable) = self.scopes.variable(self.text(target)) {
                variable.ty = Some(found);
            }
        }
    }

    fn target(&mut self, target: Span) -> (Option<TypeId>, bool) {
        let name = self.text(target);
        let (is_const, ty, is_inferred) = match self.scopes.variable(name) {
            Some(variable) => (variable.is_const, variable.ty, variable.is_inferred),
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

    fn assign(&mut self, target: Span, source: Option<Source>) -> Option<TypeId> {
        let (ty, is_inferred) = self.target(target);
        let source = source?;
        let Some(expected) = ty else {
            let found = self.infer_source(source);
            return (found != TypeId::NIL).then_some(found);
        };
        if let Some(found) = self.source_fits(source, expected) {
            let help = is_inferred.then(|| {
                let both = self.types.union(&[expected, found]);
                let name = self.name(target);
                format!(
                    "declare `{name}` with a type that accepts both: `{name}: {}`",
                    self.display(both)
                )
            });
            self.mismatch(source.span(), expected, found, help);
        }
        None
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
        match ty {
            Some(expected) => {
                if !is_assignable(&self.types, found, expected) {
                    self.mismatch(name, expected, found, None);
                }
            }
            None => {
                if let Some(variable) = self.scopes.variable(self.text(name)) {
                    variable.ty = Some(found);
                }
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

    fn statement(&mut self, statement: &Statement) {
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
            StatementKind::Call(call) => match &call.kind {
                ExpressionKind::Call { callee, arguments } => {
                    self.call(callee, arguments, call.span, false);
                }
                _ => {
                    self.infer(call);
                }
            },
            StatementKind::Do { body } => self.block(body),
            StatementKind::While { condition, body } => {
                self.infer(condition);
                self.block(body);
            }
            StatementKind::Repeat { body, condition } => {
                self.enter(body);
                self.statements(body);
                self.infer(condition);
                self.scopes.pop();
            }
            StatementKind::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    self.infer(&branch.condition);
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
                let counter = self.loop_counter(start, limit, step.as_ref());
                self.enter(body);
                self.declare(variable.span, true, counter);
                self.statements(body);
                self.scopes.pop();
            }
            StatementKind::GenericFor {
                variables,
                values,
                body,
            } => {
                for value in values {
                    self.infer(value);
                }
                self.enter(body);
                // Only the first one is read-only.
                for (index, variable) in variables.iter().enumerate() {
                    self.declare(variable.span, index == 0, UNTYPED);
                }
                self.statements(body);
                self.scopes.pop();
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
            }
            StatementKind::Return { values } => self.returns(values, statement.span),
            StatementKind::Break
            | StatementKind::Label { .. }
            | StatementKind::TypeAlias { .. }
            | StatementKind::Error => {}
        }
    }
}
