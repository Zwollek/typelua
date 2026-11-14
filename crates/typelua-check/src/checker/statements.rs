//! Statements, declarations and assignments.

use typelua_syntax::Span;
use typelua_syntax::ast::{
    AttributedName, Block, Expression, ExpressionKind, FunctionBody, Statement, StatementKind,
    TypeAnnotation,
};

use super::{Checker, UNTYPED};
use crate::error::CheckErrorKind;
use crate::relations::is_assignable;
use crate::scope::Variable;
use crate::types::TypeId;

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
    fn declare_labels(&mut self, block: &Block) {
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

    fn statements(&mut self, block: &Block) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    fn declare(&mut self, name: Span, is_const: bool, ty: TypeId) {
        self.scopes.declare(Variable {
            name: self.text(name),
            is_const,
            ty: Some(ty),
            is_inferred: false,
        });
    }

    pub(super) fn function(&mut self, function: &FunctionBody, is_method: bool) {
        let outer_start = self.scopes.enter_function();
        self.scopes.push();
        self.declare_labels(&function.body);
        let generics = self.fresh_parameters(&function.generics);
        self.declare_parameters(&function.generics, &generics);
        self.declare_aliases(&function.body);

        if is_method {
            self.scopes.declare(Variable {
                name: b"self",
                is_const: false,
                ty: Some(UNTYPED),
                is_inferred: false,
            });
        }
        for parameter in &function.parameters {
            let ty = self.parameter_type(&parameter.annotation, parameter.name.span);
            self.declare(parameter.name.span, false, ty);
        }
        if let Some(vararg) = &function.vararg {
            let span = match vararg.name {
                Some(name) => Span::new(vararg.span.start, name.span.end),
                None => vararg.span,
            };
            self.parameter_type(&vararg.annotation, span);
            if let Some(name) = vararg.name {
                self.declare(name.span, false, UNTYPED);
            }
        }

        self.statements(&function.body);
        self.scopes.pop();
        self.scopes.leave_function(outer_start);
    }

    fn parameter_type(&mut self, annotation: &Option<TypeAnnotation>, parameter: Span) -> TypeId {
        if let Some(annotation) = annotation {
            return self.resolve(&annotation.value);
        }
        let name = self.name(parameter);
        self.error_with_help(
            CheckErrorKind::ParameterNeedsType,
            parameter,
            format!("add a type like `{name}: number`, or `{name}: any` to accept any value"),
        );
        TypeId::ERROR
    }

    fn declaration(&mut self, variables: &[AttributedName], values: &[Expression]) {
        // A call or `...` at the end gives values to the names after it.
        let is_open = values.last().is_some_and(|value| {
            matches!(
                value.kind,
                ExpressionKind::Call { .. }
                    | ExpressionKind::MethodCall { .. }
                    | ExpressionKind::Vararg
            )
        });

        // Values first: in `local x = x` the right `x` is the outer one.
        let mut types = Vec::new();
        for (index, variable) in variables.iter().enumerate() {
            let annotated = variable
                .annotation
                .as_ref()
                .map(|annotation| self.resolve(&annotation.value));
            let ty = match (annotated, values.get(index)) {
                (Some(expected), Some(value)) => {
                    self.check(value, expected);
                    Some(expected)
                }
                (Some(expected), None) => Some(expected),
                (None, Some(value)) => {
                    let found = self.infer(value);
                    // `local x = nil` waits for its first assignment.
                    let waits = found == TypeId::NIL && variable.attribute.is_none();
                    if waits { None } else { Some(found) }
                }
                (None, None) if is_open => Some(UNTYPED),
                (None, None) if variable.attribute.is_some() => Some(TypeId::NIL),
                (None, None) => None,
            };
            types.push(ty);
        }
        for value in values.iter().skip(variables.len()) {
            self.infer(value);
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
        let mut first_types = Vec::new();
        for (index, target) in targets.iter().enumerate() {
            let value = values.get(index);
            if target.kind != ExpressionKind::Name {
                self.infer(target);
                if let Some(value) = value {
                    self.infer(value);
                }
                continue;
            }
            if let Some(found) = self.assign(target.span, value) {
                first_types.push((target.span, found));
            }
        }
        for value in values.iter().skip(targets.len()) {
            self.infer(value);
        }

        for (target, found) in first_types {
            if let Some(variable) = self.scopes.variable(self.text(target)) {
                variable.ty = Some(found);
            }
        }
    }

    fn assign(&mut self, target: Span, value: Option<&Expression>) -> Option<TypeId> {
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

        let value = value?;
        let Some(expected) = ty else {
            let found = self.infer(value);
            return (found != TypeId::NIL).then_some(found);
        };
        if let Some(found) = self.fits(value, expected) {
            let help = is_inferred.then(|| {
                let both = self.types.union(&[expected, found]);
                let name = self.name(target);
                format!(
                    "declare `{name}` with a type that accepts both: `{name}: {}`",
                    self.display(both)
                )
            });
            self.mismatch(value.span, expected, found, help);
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
                self.declare(name.span, false, UNTYPED);
                self.function(body, false);
            }
            StatementKind::Assign { targets, values } => self.assignment(targets, values),
            StatementKind::Call(call) => {
                self.infer(call);
            }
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
                    self.assign(variable, None);
                    if let Some(declared) = self.scopes.variable(self.text(variable))
                        && declared.ty.is_none()
                    {
                        declared.ty = Some(UNTYPED);
                    }
                } else {
                    // `function a.b()` changes a field of `a`.
                    self.read(variable);
                }
                self.function(body, name.method.is_some());
            }
            StatementKind::Goto { label } => {
                if !self.scopes.is_label(self.text(label.span)) {
                    self.error(
                        CheckErrorKind::UndefinedLabel(self.name(label.span)),
                        label.span,
                    );
                }
            }
            StatementKind::Return { values } => {
                for value in values {
                    self.infer(value);
                }
            }
            StatementKind::Break
            | StatementKind::Label { .. }
            | StatementKind::TypeAlias { .. }
            | StatementKind::Error => {}
        }
    }
}
