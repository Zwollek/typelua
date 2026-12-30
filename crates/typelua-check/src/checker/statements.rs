//! Statements, declarations and assignments.

use typelua_syntax::Span;
use typelua_syntax::ast::{
    AttributedName, Block, Expression, ExpressionKind, FunctionBody, IfBranch, Statement,
    StatementKind,
};

use super::functions::{Own, Usage, rest_of};
use super::narrow::{Assignments, Flow, Path, assigned_names, unparenthesized};
use super::{Checker, Jump};
use crate::error::CheckErrorKind;
use crate::relations::is_assignable;
use crate::scope::{Known, Variable};
use crate::types::{TypeData, TypeId, TypeList};

/// Where the value of a declaration or an assignment comes from.
#[derive(Clone, Copy)]
enum Source<'e> {
    /// A written expression.
    Value(&'e Expression),
    /// A further result of the last call, with the span of that call.
    Spread(TypeId, Span),
}

impl Source<'_> {
    fn span(self) -> Span {
        match self {
            Source::Value(value) => value.span,
            Source::Spread(_, span) => span,
        }
    }

    fn is_nil(self) -> bool {
        matches!(self, Source::Value(value) if unparenthesized(value).kind == ExpressionKind::Nil)
    }

    fn is_empty_table(self) -> bool {
        match self {
            Source::Value(value) => {
                matches!(&value.kind, ExpressionKind::Table { fields } if fields.is_empty())
            }
            Source::Spread(..) => false,
        }
    }
}

/// What an assignment tells about a variable.
#[derive(Default)]
struct Assigned {
    /// The type for a variable that had none.
    first: Option<TypeId>,
    /// The type it holds from now on.
    narrowed: Option<TypeId>,
}

/// The effect of one target of an assignment, applied after all values are checked.
enum Change<'a> {
    /// `x = value`.
    Variable(Span, Assigned),
    /// `x.a = value`, with the type the field holds from now on.
    Field(Path<'a>, Option<TypeId>),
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
    pub(super) fn chunk(&mut self, block: &Block) -> Flow {
        let mut assignments = Assignments::default();
        assigned_names(block, &mut assignments);
        self.assigned = self.names(assignments.variables);
        self.assigned_roots = self.names(assignments.roots);
        self.block(block)
    }

    pub(super) fn block(&mut self, block: &Block) -> Flow {
        self.enter(block);
        let flow = self.statements(block);
        self.leave();
        flow
    }

    fn enter(&mut self, block: &Block) {
        self.scopes.push();
        self.declare_labels(block);
        self.declare_modules(block);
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
        self.run(block, false)
    }

    // The condition of `repeat` still sees the variables of the body.
    fn run(&mut self, block: &Block, has_condition: bool) -> Flow {
        let mut flow = Flow::Next;
        for (index, statement) in block.statements.iter().enumerate() {
            if let StatementKind::Label { name } = &statement.kind {
                let mut rest = block.statements[index + 1..].iter();
                let is_last = !has_condition
                    && rest.all(|next| matches!(next.kind, StatementKind::Label { .. }));
                self.label(name.span, is_last);
                flow = Flow::Next;
            } else if self.statement(statement) == Flow::Ends {
                flow = Flow::Ends;
            }
        }
        flow
    }

    fn label(&mut self, name: Span, is_last: bool) {
        let (here, waiting) = std::mem::take(&mut self.jumps)
            .into_iter()
            .partition(|jump| jump.label == name.start);
        self.jumps = waiting;
        let mut jumps = Vec::new();
        for jump in here {
            // Scopes end before the labels that close a block.
            if !is_last && let Some(variable) = self.scopes.variable_at(jump.known.len()) {
                let variable = String::from_utf8_lossy(variable).into_owned();
                let help = format!("declare `{variable}` before the `goto`");
                let kind = CheckErrorKind::JumpIntoScope {
                    label: self.name(name),
                    variable,
                };
                self.error_with_help(kind, jump.span, help);
            }
            jumps.push(jump.known);
        }
        // A `goto` can come here with other narrowings.
        self.scopes.enter_label(&jumps);
    }

    pub(super) fn declare(&mut self, name: Span, is_const: bool, ty: TypeId) {
        self.scopes.declare(Variable {
            is_const,
            ..Variable::new(self.text(name), name, Some(ty))
        });
    }

    fn sources<'e>(
        &mut self,
        values: &'e [Expression],
        count: usize,
        expected: impl Fn(&mut Self, usize) -> Option<TypeId>,
    ) -> Vec<Option<Source<'e>>> {
        let mut spread = None;
        let mut singles = values;
        if let Some((last, rest)) = values.split_last() {
            let expected = expected(self, rest.len());
            if let Some(results) = self.results_of(last, expected) {
                spread = Some((results, last.span));
                singles = rest;
            }
        }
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
        if is_assignable(self.types, found, expected) {
            return self.assigned(expected, found);
        }
        let help = help(self, found);
        self.mismatch(source.span(), expected, found, help);
        None
    }

    fn declaration(&mut self, variables: &[AttributedName], values: &[Expression], is_local: bool) {
        let mut annotations = Vec::new();
        for name in variables {
            let annotation = name.annotation.as_ref();
            annotations.push(annotation.map(|annotation| self.resolve(&annotation.value)));
        }
        // Values first: in `local x = x` the right `x` is the outer one.
        let sources = self.sources(values, variables.len(), |_, index| {
            annotations.get(index).copied().flatten()
        });
        // A global or a declaration file only says that the value exists.
        let is_tracked = is_local && !self.is_declaration;
        let mut declared = Vec::new();
        for ((name, source), &annotated) in variables.iter().zip(sources).zip(&annotations) {
            let mut variable = Variable::new(self.text(name.name.span), name.name.span, annotated);
            variable.is_const = name.attribute.is_some();
            variable.is_inferred = annotated.is_none();
            match (annotated, source) {
                (Some(expected), Some(source)) => {
                    let (narrowed, missing) = self.initial(source, expected);
                    variable.known.narrowed = narrowed;
                    variable.missing = missing;
                }
                (Some(expected), None) => {
                    variable.known.is_unassigned =
                        is_tracked && !is_assignable(self.types, TypeId::NIL, expected);
                }
                (None, Some(source)) if source.is_empty_table() => variable.is_empty_table = true,
                (None, Some(source)) => {
                    let found = self.infer_source(source);
                    // `local x = nil` waits for its first assignment.
                    let waits = found == TypeId::NIL && name.attribute.is_none();
                    variable.ty = (!waits).then_some(found);
                    variable.known.is_unassigned = waits && is_tracked;
                }
                (None, None) if name.attribute.is_some() => variable.ty = Some(TypeId::NIL),
                (None, None) => variable.known.is_unassigned = is_tracked,
            }
            declared.push(variable);
        }
        for variable in declared {
            self.scopes.declare(variable);
        }
    }

    fn initial(&mut self, source: Source, expected: TypeId) -> (Option<TypeId>, Vec<String>) {
        if let Source::Value(value) = source
            && let ExpressionKind::Table { fields } = &value.kind
        {
            let (found, missing) = self.table_expecting(fields, expected);
            if !is_assignable(self.types, found, expected) {
                self.mismatch(value.span, expected, found, None);
                return (None, Vec::new());
            }
            return (self.assigned(expected, found), missing);
        }
        (self.check_source(source, expected, |_, _| None), Vec::new())
    }

    fn assignment(&mut self, targets: &[Expression], values: &[Expression]) {
        // Every value is read before any target changes.
        let sources = self.sources(values, targets.len(), |checker, index| {
            let target = targets.get(index)?;
            if target.kind != ExpressionKind::Name {
                return None;
            }
            checker.scopes.variable(checker.text(target.span))?.ty
        });
        let mut changes = Vec::new();
        for (target, source) in targets.iter().zip(sources) {
            if target.kind == ExpressionKind::Name {
                let assigned = self.assign(target.span, source);
                changes.push(Change::Variable(target.span, assigned));
            } else if let Some((path, known)) = self.assign_place(target, source) {
                changes.push(Change::Field(path, known));
            }
        }

        for change in changes {
            match change {
                Change::Variable(target, assigned) => {
                    if let Some(variable) = self.scopes.variable(self.text(target)) {
                        variable.known = Known {
                            narrowed: assigned.narrowed.filter(|_| !variable.is_shared),
                            ..Known::default()
                        };
                        if assigned.first.is_some() {
                            variable.ty = assigned.first;
                        }
                    }
                }
                Change::Field(path, known) => {
                    // A new `a.b` forgets `a.b.c`.
                    self.set_known(&path, None);
                    if known.is_some() {
                        self.set_known(&path, known);
                    }
                }
            }
        }
    }

    fn assign_place(
        &mut self,
        target: &Expression,
        source: Option<Source>,
    ) -> Option<(Path<'a>, Option<TypeId>)> {
        if let ExpressionKind::Index { object, .. } = &target.kind
            && self.empty_table(object).is_some()
        {
            let value = source.map(|source| self.infer_source(source));
            self.fill_empty_table(target, value);
            return None;
        }
        let expected = self.place_type(target);
        let source = source?;
        // `t[k] = nil` removes an entry.
        let removes = matches!(target.kind, ExpressionKind::Index { .. }) && source.is_nil();
        let known = match expected {
            Some(expected) if !removes => self.check_source(source, expected, |checker, found| {
                // A field that started as `0` holds integers.
                let types = &checker.types;
                let is_float = types.expand(expected) == TypeId::INTEGER
                    && types.expand(found) == TypeId::NUMBER;
                let help = "declare it as `number` in the type of the table, \
                            or give it a float like `0.0` first";
                is_float.then(|| help.to_string())
            }),
            _ => {
                self.infer_source(source);
                None
            }
        };
        Some((self.path(target)?, known))
    }

    fn target(&mut self, target: Span) -> (Option<TypeId>, bool) {
        let name = self.text(target);
        let is_outer = self.scopes.is_outer(name);
        // `global <const> *` also covers the standard library.
        let is_frozen = self.scopes.is_standard(name) && self.scopes.global_star() == Some(true);
        let (is_const, ty, is_inferred) = match self.scopes.variable(name) {
            Some(variable) => {
                // Assigned by an inner function, which can run at any time.
                if is_outer && !variable.is_shared {
                    variable.is_shared = true;
                    self.shared += 1;
                }
                let is_const = variable.is_const || is_frozen;
                (is_const, variable.ty, variable.is_inferred)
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
        match self.undeclared_global() {
            Some(is_const) => is_const,
            None => {
                self.error(CheckErrorKind::UndefinedVariable(self.name(target)), target);
                false
            }
        }
    }

    fn function_assignment(&mut self, name: Span, body: &FunctionBody) {
        let (ty, _) = self.target(name);
        let found = self.function(body, None, ty, Own::Nothing);
        let mut narrowed = None;
        match ty {
            Some(expected) if is_assignable(self.types, found, expected) => {
                narrowed = self.assigned(expected, found);
            }
            Some(expected) => self.mismatch(name, expected, found, None),
            None => {}
        }
        if let Some(variable) = self.scopes.variable(self.text(name)) {
            variable.known = Known {
                narrowed: narrowed.filter(|_| !variable.is_shared),
                ..Known::default()
            };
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
            if !is_assignable(self.types, found, TypeId::NUMBER) {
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
            StatementKind::Local { variables, values } => {
                self.declaration(variables, values, true);
            }
            StatementKind::Global { variables, values } => {
                self.declaration(variables, values, false);
            }
            StatementKind::GlobalAll { attribute } => {
                self.scopes.set_global_star(attribute.is_some());
            }
            StatementKind::GlobalFunction { name, body }
            | StatementKind::LocalFunction { name, body } => {
                self.declare(name.span, false, TypeId::ERROR);
                let ty = self.function(body, None, None, Own::Variable(name.span));
                if let Some(variable) = self.scopes.variable(self.text(name.span)) {
                    variable.ty = Some(ty);
                }
            }
            StatementKind::Assign { targets, values } => self.assignment(targets, values),
            StatementKind::Call(call) => {
                let results = match &call.kind {
                    ExpressionKind::Call { callee, arguments } => {
                        self.call(callee, arguments, call.span, Usage::Statement)
                    }
                    ExpressionKind::MethodCall {
                        object,
                        method,
                        arguments,
                    } => self.method_call(object, *method, arguments, call.span, Usage::Statement),
                    _ => {
                        self.infer(call);
                        return Flow::Next;
                    }
                };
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
                self.run(body, true);
                self.infer(condition);
                self.leave();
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
                self.leave();
                self.scopes.restore(&before);
            }
            StatementKind::GenericFor {
                variables,
                values,
                body,
            } => {
                let results = self.iterator_results(values);
                let before = self.enter_loop(body);
                self.enter(body);
                for (index, variable) in variables.iter().enumerate() {
                    let mut ty = results.at(index);
                    // The loop ends when the first value is `nil`.
                    if index == 0 {
                        ty = self.types.without_nil(ty);
                    }
                    // Only the first one is read-only.
                    self.declare(variable.span, index == 0, ty);
                }
                self.statements(body);
                self.leave();
                self.scopes.restore(&before);
            }
            StatementKind::Function { name, body } => {
                if name.path.len() == 1 && name.method.is_none() {
                    self.function_assignment(name.path[0].span, body);
                } else {
                    self.function_field(name, body);
                }
            }
            StatementKind::Goto { label } => {
                match self.scopes.label(self.text(label.span)) {
                    Some((start, count)) if start > label.span.start => {
                        let mut known = self.scopes.snapshot();
                        known.truncate(count);
                        self.jumps.push(Jump {
                            label: start,
                            span: label.span,
                            known,
                        });
                    }
                    Some(_) => {}
                    None => self.error(
                        CheckErrorKind::UndefinedLabel(self.name(label.span)),
                        label.span,
                    ),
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

    fn iterator_results(&mut self, values: &[Expression]) -> TypeList {
        let list = self.infer_list(values);
        let iterator = list.at(0);
        let span = values.first().map_or(Span::new(0, 0), |value| value.span);
        match self.types.get(self.types.bound(iterator)) {
            TypeData::Function(function) => {
                let function = function.clone();
                // The iterator is called with the state and the control value.
                let mut given = Vec::new();
                for index in 1..3 {
                    let span = values.get(index).map_or(span, |value| value.span);
                    given.push((list.at(index), span));
                }
                self.results_for(&function, &given)
            }
            TypeData::Any | TypeData::Error => rest_of(iterator),
            _ => {
                self.error(CheckErrorKind::NotCallable(self.display(iterator)), span);
                rest_of(TypeId::ERROR)
            }
        }
    }

    // The body can run again, or not at all.
    fn enter_loop(&mut self, body: &Block) -> Vec<Known<'a>> {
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
