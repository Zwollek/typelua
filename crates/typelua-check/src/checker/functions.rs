//! Functions, calls and lists of values.

use typelua_syntax::Span;
use typelua_syntax::ast::{Expression, ExpressionKind, FunctionBody, TypeAnnotation};

use super::Checker;
use super::narrow::Flow;
use crate::error::CheckErrorKind;
use crate::relations::is_assignable;
use crate::scope::Variable;
use crate::types::{AliasId, FunctionType, TableType, TypeData, TypeId, TypeList};

/// The function whose body is being checked.
pub(super) struct FunctionState {
    /// The results it has to return, when they are known before the body.
    declared: Option<TypeList>,
    /// The values of every `return` seen so far.
    returns: Vec<TypeList>,
    /// The type of `...`, when the function takes it.
    vararg: Option<TypeId>,
}

impl FunctionState {
    // A file takes `...`.
    pub(super) fn chunk() -> Self {
        Self {
            declared: None,
            returns: Vec::new(),
            vararg: Some(TypeId::ANY),
        }
    }
}

pub(super) fn rest_of(ty: TypeId) -> TypeList {
    TypeList {
        types: Vec::new(),
        rest: Some(ty),
    }
}

/// What the caller does with the results of a call.
#[derive(Clone, Copy)]
pub(super) enum Usage {
    /// Nothing: the call is a statement.
    Statement,
    /// Reads them, with no type expected.
    Value,
    /// Reads them where this type is expected.
    Expected(TypeId),
}

/// Where a function is kept, so that its body can call it.
#[derive(Clone, Copy)]
pub(super) enum Own<'s> {
    /// Nowhere the body can name.
    Nothing,
    /// In a variable, like `local function f`.
    Variable(Span),
    /// In a field of a class, like `function Vector.new`.
    Field(AliasId, &'s str),
}

impl Checker<'_> {
    // `receiver` is the type of `self` in a method.
    pub(super) fn function(
        &mut self,
        function: &FunctionBody,
        receiver: Option<TypeId>,
        expected: Option<TypeId>,
        own: Own,
    ) -> TypeId {
        let hint = self.function_hint(expected);
        // `self` comes before the written parameters.
        let first = usize::from(receiver.is_some());
        // The body runs later.
        let outer = self.scopes.snapshot();
        let shared = self.shared;
        let (assigned, roots) = (&self.assigned, &self.assigned_roots);
        self.scopes
            .forget_narrowings(|name| assigned.contains(&name));
        self.scopes.forget_paths(|name| roots.contains(&name));
        let outer_start = self.scopes.enter_function();
        self.scopes.push();
        self.declare_labels(&function.body);
        let generics = self.fresh_parameters(&function.generics);
        self.declare_parameters(&function.generics, &generics);
        self.resolve_constraints(&function.generics, &generics);
        self.declare_aliases(&function.body);

        let mut types = Vec::new();
        types.extend(receiver);
        for (index, parameter) in function.parameters.iter().enumerate() {
            let expected = hint
                .as_ref()
                .and_then(|hint| hint.parameters.get(first + index))
                // Still open in a generic call.
                .filter(|ty| !self.types.mentions(*ty, &self.inferring));
            types.push(self.parameter_type(&parameter.annotation, parameter.name.span, expected));
        }
        let mut rest = None;
        if let Some(vararg) = &function.vararg {
            let span = match vararg.name {
                Some(name) => Span::new(vararg.span.start, name.span.end),
                None => vararg.span,
            };
            let expected = hint
                .as_ref()
                .and_then(|hint| hint.parameters.rest)
                .filter(|ty| !self.types.mentions(*ty, &self.inferring));
            rest = Some(self.parameter_type(&vararg.annotation, span, expected));
        }
        let parameters = TypeList { types, rest };
        let declared = match &function.results {
            Some(results) => Some(self.resolve_results(&results.value)),
            None => hint.map(|hint| hint.results).filter(|results| {
                let mut all = results.types.iter().chain(&results.rest);
                all.all(|ty| !self.types.mentions(*ty, &self.inferring))
            }),
        };

        let mut is_pending = false;
        if !matches!(own, Own::Nothing) {
            // The results are not known inside the body.
            let results = declared.clone().unwrap_or_else(|| rest_of(TypeId::ERROR));
            let provisional = self.types.function(FunctionType {
                generics: generics.clone(),
                parameters: parameters.clone(),
                results,
            });
            match own {
                Own::Variable(name) => {
                    if let Some(variable) = self.scopes.variable(self.text(name)) {
                        variable.ty = Some(provisional);
                    }
                }
                Own::Field(alias, field) => self.set_alias_field(alias, field, provisional),
                Own::Nothing => {}
            }
            if declared.is_none() {
                self.pending.push(provisional);
                is_pending = true;
            }
        }

        if let Some(receiver) = receiver {
            // `self` has no span of its own.
            let nowhere = Span::new(0, 0);
            self.scopes
                .declare(Variable::new(b"self", nowhere, Some(receiver)));
        }
        for (parameter, &ty) in function.parameters.iter().zip(&parameters.types[first..]) {
            self.declare(parameter.name.span, false, ty);
        }
        if let Some(name) = function.vararg.as_ref().and_then(|vararg| vararg.name) {
            let pack = self.types.table(TableType {
                fields: vec![("n".to_string(), TypeId::INTEGER)],
                indexer: Some((TypeId::INTEGER, rest.unwrap_or(TypeId::ERROR))),
            });
            self.declare(name.span, false, pack);
        }

        self.functions.push(FunctionState {
            declared: declared.clone(),
            returns: Vec::new(),
            vararg: rest,
        });
        let flow = self.statements(&function.body);
        let returns = match self.functions.pop() {
            Some(state) => state.returns,
            None => Vec::new(),
        };
        self.leave();
        self.scopes.leave_function(outer_start);
        self.scopes.restore(&outer);
        if self.shared != shared {
            self.scopes.forget_shared();
        }
        if is_pending {
            self.pending.pop();
        }

        let results = match declared {
            Some(declared) if flow == Flow::Next => self.open_end(function, declared),
            Some(declared) => declared,
            None => self.inferred_results(returns, flow),
        };
        self.types.function(FunctionType {
            generics,
            parameters,
            results,
        })
    }

    fn function_hint(&self, expected: Option<TypeId>) -> Option<FunctionType> {
        let expected = self.types.expand(expected?);
        let function = match self.types.get(expected) {
            TypeData::Function(function) => function,
            TypeData::Union(members) => {
                let mut functions = members.iter().filter_map(|&member| {
                    match self.types.get(self.types.expand(member)) {
                        TypeData::Function(function) => Some(function),
                        _ => None,
                    }
                });
                let only = functions.next()?;
                if functions.next().is_some() {
                    return None;
                }
                only
            }
            _ => return None,
        };
        function.generics.is_empty().then(|| function.clone())
    }

    fn parameter_type(
        &mut self,
        annotation: &Option<TypeAnnotation>,
        parameter: Span,
        expected: Option<TypeId>,
    ) -> TypeId {
        if let Some(annotation) = annotation {
            return self.resolve(&annotation.value);
        }
        if let Some(expected) = expected {
            return expected;
        }
        let name = self.name(parameter);
        self.error_with_help(
            CheckErrorKind::ParameterNeedsType,
            parameter,
            format!("add a type like `{name}: number`, or `{name}: any` to accept any value"),
        );
        TypeId::ERROR
    }

    fn open_end(&mut self, function: &FunctionBody, declared: TypeList) -> TypeList {
        let needs_value = declared
            .types
            .iter()
            .any(|&ty| !is_assignable(self.types, TypeId::NIL, ty));
        if !needs_value {
            return declared;
        }
        match &function.results {
            Some(annotation) => {
                self.error_with_help(
                    CheckErrorKind::MissingReturn,
                    annotation.span,
                    "add a `return` at the end of the function".to_string(),
                );
                declared
            }
            None => {
                let mut types = Vec::new();
                for ty in declared.types {
                    types.push(self.types.optional(ty));
                }
                TypeList {
                    types,
                    rest: declared.rest,
                }
            }
        }
    }

    fn inferred_results(&mut self, mut returns: Vec<TypeList>, flow: Flow) -> TypeList {
        // Reaching the end of the body returns nothing.
        if !returns.is_empty() && flow == Flow::Next {
            returns.push(TypeList::default());
        }
        let count = returns
            .iter()
            .map(|list| list.types.len())
            .max()
            .unwrap_or(0);
        let mut types = Vec::new();
        for index in 0..count {
            let members: Vec<TypeId> = returns.iter().map(|list| list.at(index)).collect();
            let result = self.types.union(&members);
            types.push(self.types.widen(result));
        }
        let rests: Vec<TypeId> = returns.iter().filter_map(|list| list.rest).collect();
        let rest = if rests.is_empty() {
            None
        } else {
            Some(self.types.union(&rests))
        };
        TypeList { types, rest }
    }

    pub(super) fn chunk_result(&mut self, flow: Flow) -> TypeId {
        let returns = match self.functions.first_mut() {
            Some(state) => std::mem::take(&mut state.returns),
            None => Vec::new(),
        };
        // A file without `return` gives `true`.
        if returns.is_empty() {
            return TypeId::BOOLEAN;
        }
        self.inferred_results(returns, flow).at(0)
    }

    pub(super) fn returns(&mut self, values: &[Expression], span: Span) {
        let declared = self
            .functions
            .last()
            .and_then(|state| state.declared.clone());
        match declared {
            Some(declared) => self.check_list(values, &declared, "result", span),
            None => {
                let list = self.infer_list(values);
                if let Some(state) = self.functions.last_mut() {
                    state.returns.push(list);
                }
            }
        }
    }

    pub(super) fn vararg(&self) -> TypeId {
        self.functions
            .last()
            .and_then(|state| state.vararg)
            .unwrap_or(TypeId::ERROR)
    }

    pub(super) fn call(
        &mut self,
        callee: &Expression,
        arguments: &[Expression],
        span: Span,
        usage: Usage,
    ) -> TypeList {
        if let Some(builtin) = self.builtin(callee)
            && let Some(results) = self.call_builtin(builtin, arguments, span, usage)
        {
            return results;
        }
        let callee_type = self.infer(callee);
        self.call_type(callee_type, callee.span, None, arguments, span, usage)
    }

    // `receiver` is the object of a method call.
    pub(super) fn call_type(
        &mut self,
        callee_type: TypeId,
        callee: Span,
        receiver: Option<(TypeId, Span)>,
        arguments: &[Expression],
        span: Span,
        usage: Usage,
    ) -> TypeList {
        let expanded = self.types.bound(callee_type);
        let function = match self.types.get(expanded) {
            TypeData::Function(function) => function.clone(),
            TypeData::Any | TypeData::Error => {
                // An empty table keeps waiting for its type.
                for argument in arguments {
                    self.infer_expecting(argument, expanded);
                }
                return rest_of(expanded);
            }
            _ => {
                if receiver.is_none()
                    && let Some(method) = self.call_method(callee_type)
                {
                    let object = Some((callee_type, callee));
                    return self.call_type(method, callee, object, arguments, span, usage);
                }
                self.infer_all(arguments);
                let kind = CheckErrorKind::NotCallable(self.display(callee_type));
                let is_optional = is_assignable(self.types, TypeId::NIL, callee_type);
                if is_optional && callee_type != TypeId::NIL {
                    let help = "this value can be `nil`; check for `nil` first".to_string();
                    self.error_with_help(kind, callee, help);
                } else {
                    self.error(kind, callee);
                }
                return rest_of(TypeId::ERROR);
            }
        };
        let is_recursive = self.pending.contains(&callee_type);
        if is_recursive && !matches!(usage, Usage::Statement) {
            self.error_with_help(
                CheckErrorKind::RecursiveFunction,
                span,
                "write the result type after the parameters, like `): number`".to_string(),
            );
        }
        if !function.generics.is_empty() {
            let expected = match usage {
                Usage::Expected(expected) => Some(expected),
                _ => None,
            };
            let results = self.generic_call(&function, receiver, arguments, span, expected);
            return if is_recursive {
                rest_of(TypeId::ERROR)
            } else {
                results
            };
        }

        let mut parameters = function.parameters;
        if let Some((object_type, object)) = receiver {
            match parameters.get(0) {
                Some(wanted) if !is_assignable(self.types, object_type, wanted) => {
                    self.mismatch(object, wanted, object_type, None);
                }
                Some(_) => {}
                None => {
                    self.infer_all(arguments);
                    let kind = CheckErrorKind::Count {
                        expected: "0 arguments".to_string(),
                        found: arguments.len() + 1,
                    };
                    let help = "a call with `:` passes the object as the first argument";
                    self.error_with_help(kind, span, help.to_string());
                    return function.results;
                }
            }
            if !parameters.types.is_empty() {
                parameters.types.remove(0);
            }
        }
        self.check_list(arguments, &parameters, "argument", span);
        if is_recursive {
            return rest_of(TypeId::ERROR);
        }
        function.results
    }

    fn call_method(&self, ty: TypeId) -> Option<TypeId> {
        let TypeData::Table(table) = self.types.get(self.types.bound(ty)) else {
            return None;
        };
        let method = table.field("__call")?;
        let is_function = matches!(
            self.types.get(self.types.expand(method)),
            TypeData::Function(_)
        );
        is_function.then_some(method)
    }

    pub(super) fn results_of(
        &mut self,
        expression: &Expression,
        expected: Option<TypeId>,
    ) -> Option<TypeList> {
        let usage = expected.map_or(Usage::Value, Usage::Expected);
        match &expression.kind {
            ExpressionKind::Call { callee, arguments } => {
                Some(self.call(callee, arguments, expression.span, usage))
            }
            ExpressionKind::MethodCall {
                object,
                method,
                arguments,
            } => Some(self.method_call(object, *method, arguments, expression.span, usage)),
            ExpressionKind::Vararg => Some(rest_of(self.vararg())),
            _ => None,
        }
    }

    // A call or `...` at the end of a list gives all its values.
    pub(super) fn infer_list(&mut self, values: &[Expression]) -> TypeList {
        let mut list = TypeList::default();
        for (index, value) in values.iter().enumerate() {
            let is_last = index + 1 == values.len();
            if is_last && let Some(spread) = self.results_of(value, None) {
                list.types.extend(spread.types);
                list.rest = spread.rest;
            } else {
                list.types.push(self.infer(value));
            }
        }
        list
    }

    pub(super) fn check_list(
        &mut self,
        values: &[Expression],
        expected: &TypeList,
        what: &'static str,
        whole: Span,
    ) {
        let mut found = values.len();
        let mut is_open = false;
        let mut first_extra = None;
        for (index, value) in values.iter().enumerate() {
            let is_last = index + 1 == values.len();
            if is_last && let Some(spread) = self.results_of(value, expected.get(index)) {
                found = index + spread.types.len();
                is_open = spread.rest.is_some();
                // Values a call gives past the end of the list are dropped.
                for (offset, &ty) in spread.types.iter().enumerate() {
                    if let Some(expected) = expected.get(index + offset)
                        && !is_assignable(self.types, ty, expected)
                    {
                        self.mismatch(value.span, expected, ty, None);
                    }
                }
                if let Some(rest) = spread.rest {
                    for &expected in expected.types.iter().skip(found) {
                        if !is_assignable(self.types, rest, expected) {
                            self.mismatch(value.span, expected, rest, None);
                        }
                    }
                }
                continue;
            }
            match expected.get(index) {
                Some(expected) => self.check(value, expected),
                None => {
                    self.infer(value);
                    first_extra.get_or_insert(value.span);
                }
            }
        }

        self.check_count(found, is_open, first_extra, expected, what, whole);
    }

    pub(super) fn check_count(
        &mut self,
        found: usize,
        is_open: bool,
        first_extra: Option<Span>,
        expected: &TypeList,
        what: &'static str,
        whole: Span,
    ) {
        // Trailing positions that take `nil` are optional.
        let required = expected
            .types
            .iter()
            .rposition(|&ty| !is_assignable(self.types, TypeId::NIL, ty))
            .map_or(0, |index| index + 1);
        let is_short = !is_open && found < required;
        if first_extra.is_none() && !is_short {
            return;
        }
        let total = expected.types.len();
        let (count, most) = if expected.rest.is_some() {
            (format!("at least {required}"), required)
        } else if required == total {
            (total.to_string(), total)
        } else {
            (format!("{required} to {total}"), total)
        };
        let plural = if most == 1 { "" } else { "s" };
        let kind = CheckErrorKind::Count {
            expected: format!("{count} {what}{plural}"),
            found,
        };
        self.error(kind, first_extra.unwrap_or(whole));
    }
}
