//! Generic functions: the types that stand for type parameters in a call.

use typelua_syntax::Span;
use typelua_syntax::ast::{Expression, ExpressionKind, Generics};

use super::Checker;
use super::functions::{Own, rest_of};
use crate::relations::is_assignable;
use crate::types::{FunctionType, TypeData, TypeId, TypeList};

/// A type that an argument suggests for a type parameter.
struct Candidate {
    parameter: TypeId,
    ty: TypeId,
}

/// An argument to check again once the type parameters are chosen.
struct Given {
    wanted: TypeId,
    found: TypeId,
    span: Span,
}

/// What the arguments of one call say about its type parameters.
#[derive(Default)]
struct Inference {
    candidates: Vec<Candidate>,
    given: Vec<Given>,
    /// An argument did not have the shape of its parameter.
    has_failed: bool,
}

impl Checker<'_> {
    pub(super) fn resolve_constraints(&mut self, generics: &Option<Generics>, ids: &[TypeId]) {
        let Some(generics) = generics else {
            return;
        };
        for (parameter, &id) in generics.parameters.iter().zip(ids) {
            if let Some(constraint) = &parameter.constraint {
                let constraint = self.resolve(constraint);
                self.types.set_constraint(id, constraint);
            }
        }
    }

    pub(super) fn generic_call(
        &mut self,
        function: &FunctionType,
        receiver: Option<(TypeId, Span)>,
        arguments: &[Expression],
        span: Span,
        expected: Option<TypeId>,
    ) -> TypeList {
        let generics = &function.generics;
        let mut parameters = function.parameters.clone();
        let mut inference = Inference::default();
        if let Some((found, object)) = receiver
            && !parameters.types.is_empty()
        {
            let wanted = parameters.types.remove(0);
            self.give(&mut inference, generics, wanted, found, object);
        }

        let mut count = arguments.len();
        let mut is_open = false;
        let mut first_extra = None;
        // Functions and empty tables wait for the other arguments.
        let mut waiting = Vec::new();
        for (index, argument) in arguments.iter().enumerate() {
            let is_last = index + 1 == arguments.len();
            let place = parameters
                .get(index)
                .filter(|&ty| !self.types.mentions(ty, generics));
            if is_last && let Some(spread) = self.results_of(argument, place) {
                count = index + spread.types.len();
                is_open = spread.rest.is_some();
                for (offset, &found) in spread.types.iter().enumerate() {
                    if let Some(wanted) = parameters.get(index + offset) {
                        self.give(&mut inference, generics, wanted, found, argument.span);
                    }
                }
                continue;
            }
            let Some(wanted) = parameters.get(index) else {
                self.infer(argument);
                first_extra.get_or_insert(argument.span);
                continue;
            };
            if !self.types.mentions(wanted, generics) {
                self.check(argument, wanted);
            } else if self.takes_its_type(argument) {
                waiting.push((argument, wanted));
            } else if let ExpressionKind::Table { fields } = &argument.kind {
                let known = self.chosen(generics, &inference.candidates, None);
                let partial = self.types.substitute(wanted, &known);
                if self.types.mentions(partial, generics) {
                    let found = self.table(fields);
                    self.give(&mut inference, generics, wanted, found, argument.span);
                } else {
                    self.check(argument, partial);
                }
            } else {
                let found = self.infer(argument);
                self.give(&mut inference, generics, wanted, found, argument.span);
            }
        }

        for (argument, wanted) in waiting {
            // No more errors after a failed argument.
            let open = inference.has_failed.then_some(TypeId::ERROR);
            let known = self.chosen(generics, &inference.candidates, open);
            let partial = self.types.substitute(wanted, &known);
            if !self.types.mentions(partial, generics) {
                self.check(argument, partial);
                continue;
            }
            let ExpressionKind::Function(body) = &argument.kind else {
                // An empty table keeps waiting.
                self.infer_expecting(argument, TypeId::ANY);
                continue;
            };
            let outer = self.inferring.len();
            self.inferring.extend(generics);
            let found = self.function(body, None, Some(partial), Own::Nothing);
            self.inferring.truncate(outer);
            self.give(&mut inference, generics, wanted, found, argument.span);
        }

        // The expected type fills what the arguments left open.
        let is_plain = |ty: TypeId| ![TypeId::ANY, TypeId::UNKNOWN, TypeId::ERROR].contains(&ty);
        if let Some(expected) = expected.filter(|&ty| is_plain(ty))
            && let Some(&result) = function.results.types.first()
        {
            let mut from_place = Vec::new();
            self.collect(result, expected, generics, &mut from_place);
            for candidate in from_place {
                let is_open = !inference
                    .candidates
                    .iter()
                    .any(|known| known.parameter == candidate.parameter);
                if is_open {
                    inference.candidates.push(candidate);
                }
            }
        }

        let has_failed = inference.has_failed;
        let chosen = self.settle(generics, inference);
        self.check_count(count, is_open, first_extra, &parameters, "argument", span);
        if has_failed {
            return rest_of(TypeId::ERROR);
        }
        self.types.substitute_list(&function.results, &chosen)
    }

    pub(super) fn results_for(
        &mut self,
        function: &FunctionType,
        given: &[(TypeId, Span)],
    ) -> TypeList {
        let generics = &function.generics;
        let mut inference = Inference::default();
        for (index, &(found, span)) in given.iter().enumerate() {
            let Some(wanted) = function.parameters.get(index) else {
                break;
            };
            self.give(&mut inference, generics, wanted, found, span);
            if inference.has_failed {
                return rest_of(TypeId::ERROR);
            }
        }
        let chosen = self.settle(generics, inference);
        self.types.substitute_list(&function.results, &chosen)
    }

    fn settle(&mut self, generics: &[TypeId], inference: Inference) -> Vec<(TypeId, TypeId)> {
        let open = if inference.has_failed {
            TypeId::ERROR
        } else {
            TypeId::UNKNOWN
        };
        let chosen = self.chosen(generics, &inference.candidates, Some(open));
        for given in inference.given {
            let wanted = self.types.substitute(given.wanted, &chosen);
            if !is_assignable(self.types, given.found, wanted) {
                self.mismatch(given.span, wanted, given.found, None);
            }
        }
        chosen
    }

    fn give(
        &mut self,
        inference: &mut Inference,
        generics: &[TypeId],
        wanted: TypeId,
        found: TypeId,
        span: Span,
    ) {
        // `{T}` as `{any}`.
        let any: Vec<(TypeId, TypeId)> = generics.iter().map(|&ty| (ty, TypeId::ANY)).collect();
        let shape = self.types.substitute(wanted, &any);
        if !is_assignable(self.types, found, shape) {
            self.mismatch(span, wanted, found, None);
            inference.has_failed = true;
            return;
        }
        self.collect(wanted, found, generics, &mut inference.candidates);
        inference.given.push(Given {
            wanted,
            found,
            span,
        });
    }

    fn takes_its_type(&mut self, argument: &Expression) -> bool {
        matches!(argument.kind, ExpressionKind::Function(_)) || self.empty_table(argument).is_some()
    }

    // The candidate that all the others fit, or the first one.
    fn chosen(
        &mut self,
        generics: &[TypeId],
        candidates: &[Candidate],
        open: Option<TypeId>,
    ) -> Vec<(TypeId, TypeId)> {
        let mut chosen = Vec::new();
        for &parameter in generics {
            let own: Vec<TypeId> = candidates
                .iter()
                .filter(|candidate| candidate.parameter == parameter)
                .map(|candidate| candidate.ty)
                .collect();
            let widest = own.iter().copied().find(|&candidate| {
                own.iter()
                    .all(|&other| is_assignable(self.types, other, candidate))
            });
            let constraint = self.types.constraint(parameter);
            let ty = match (widest.or(own.first().copied()), constraint) {
                (Some(ty), Some(constraint)) if !is_assignable(self.types, ty, constraint) => {
                    Some(constraint)
                }
                (Some(ty), _) => Some(ty),
                (None, _) => open.map(|open| constraint.unwrap_or(open)),
            };
            chosen.extend(ty.map(|ty| (parameter, ty)));
        }
        chosen
    }

    fn collect(
        &mut self,
        wanted: TypeId,
        found: TypeId,
        generics: &[TypeId],
        candidates: &mut Vec<Candidate>,
    ) {
        if !self.types.mentions(wanted, generics) {
            return;
        }
        match self.types.get(wanted).clone() {
            TypeData::Parameter { .. } => candidates.push(Candidate {
                parameter: wanted,
                ty: self.types.widen(found),
            }),
            TypeData::Union(members) => {
                // `nil` given to `T?` is not `T`.
                let (open, fixed): (Vec<TypeId>, Vec<TypeId>) = members
                    .iter()
                    .partition(|&&member| self.types.mentions(member, generics));
                let [open] = open[..] else {
                    return;
                };
                if let Some(rest) = self.without(found, &fixed) {
                    self.collect(open, rest, generics, candidates);
                }
            }
            TypeData::Named { alias, arguments } => {
                let same = match self.types.get(found) {
                    TypeData::Named {
                        alias: other,
                        arguments: given,
                    } if *other == alias => Some(given.clone()),
                    _ => None,
                };
                match same {
                    Some(given) => {
                        for (wanted, found) in arguments.into_iter().zip(given) {
                            self.collect(wanted, found, generics, candidates);
                        }
                    }
                    None => {
                        let behind = self.types.expand(wanted);
                        if behind != wanted {
                            self.collect(behind, found, generics, candidates);
                        }
                    }
                }
            }
            TypeData::Table(wanted) => {
                let TypeData::Table(found) = self.types.get(self.types.expand(found)).clone()
                else {
                    return;
                };
                for (name, wanted) in wanted.fields {
                    if let Some(found) = found.field(&name) {
                        self.collect(wanted, found, generics, candidates);
                    }
                }
                let Some((wanted_key, wanted_value)) = wanted.indexer else {
                    return;
                };
                match found.indexer {
                    Some((key, value)) => {
                        self.collect(wanted_key, key, generics, candidates);
                        self.collect(wanted_value, value, generics, candidates);
                    }
                    // `{ a = 1 }` for `{ [K]: V }`.
                    None if !found.fields.is_empty() => {
                        let values: Vec<TypeId> = found.fields.iter().map(|&(_, ty)| ty).collect();
                        let value = self.types.union(&values);
                        self.collect(wanted_key, TypeId::STRING, generics, candidates);
                        self.collect(wanted_value, value, generics, candidates);
                    }
                    None => {}
                }
            }
            TypeData::Function(wanted) => {
                let TypeData::Function(found) = self.types.get(self.types.expand(found)).clone()
                else {
                    return;
                };
                let lists = [
                    (&wanted.parameters, &found.parameters),
                    (&wanted.results, &found.results),
                ];
                for (wanted, found) in lists {
                    for (index, &wanted) in wanted.types.iter().enumerate() {
                        if let Some(found) = found.get(index) {
                            self.collect(wanted, found, generics, candidates);
                        }
                    }
                    if let (Some(wanted), Some(found)) = (wanted.rest, found.rest) {
                        self.collect(wanted, found, generics, candidates);
                    }
                }
            }
            _ => {}
        }
    }

    fn without(&mut self, ty: TypeId, taken: &[TypeId]) -> Option<TypeId> {
        let members = match self.types.get(self.types.expand(ty)) {
            TypeData::Union(members) => members.clone(),
            _ => vec![ty],
        };
        let mut kept = Vec::new();
        for member in members {
            let is_taken = taken
                .iter()
                .any(|&taken| is_assignable(self.types, member, taken));
            if !is_taken {
                kept.push(member);
            }
        }
        (!kept.is_empty()).then(|| self.types.union(&kept))
    }
}
