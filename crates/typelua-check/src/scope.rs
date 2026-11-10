//! Scopes with their variables, type names and labels.

use crate::types::{AliasId, TypeId};

pub(crate) struct Variable<'a> {
    pub(crate) name: &'a [u8],
    pub(crate) is_const: bool,
    pub(crate) ty: Option<TypeId>,
    pub(crate) is_inferred: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum TypeName {
    Alias(AliasId),
    Parameter(TypeId),
}

#[derive(Default)]
struct Scope<'a> {
    variables: Vec<Variable<'a>>,
    types: Vec<(&'a [u8], TypeName)>,
    global_star: Option<bool>,
    labels: Vec<(&'a [u8], usize)>,
}

#[derive(Default)]
pub(crate) struct Scopes<'a> {
    scopes: Vec<Scope<'a>>,
    function_start: usize,
}

impl<'a> Scopes<'a> {
    pub(crate) fn push(&mut self) {
        self.scopes.push(Scope::default());
    }

    pub(crate) fn pop(&mut self) {
        self.scopes.pop();
    }

    // Labels are visible only inside their function.
    pub(crate) fn enter_function(&mut self) -> usize {
        std::mem::replace(&mut self.function_start, self.scopes.len())
    }

    pub(crate) fn leave_function(&mut self, outer_start: usize) {
        self.function_start = outer_start;
    }

    fn current(&mut self) -> &mut Scope<'a> {
        self.scopes.last_mut().expect("declared inside a block")
    }

    pub(crate) fn declare(&mut self, variable: Variable<'a>) {
        self.current().variables.push(variable);
    }

    pub(crate) fn variable(&mut self, name: &[u8]) -> Option<&mut Variable<'a>> {
        self.scopes
            .iter_mut()
            .rev()
            .flat_map(|scope| scope.variables.iter_mut().rev())
            .find(|variable| variable.name == name)
    }

    pub(crate) fn set_global_star(&mut self, is_const: bool) {
        self.current().global_star = Some(is_const);
    }

    pub(crate) fn global_star(&self) -> Option<bool> {
        self.scopes.iter().rev().find_map(|scope| scope.global_star)
    }

    pub(crate) fn declare_type(&mut self, name: &'a [u8], type_name: TypeName) {
        self.current().types.push((name, type_name));
    }

    pub(crate) fn type_name(&self, name: &[u8]) -> Option<TypeName> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.types.iter().rev())
            .find(|(declared, _)| *declared == name)
            .map(|&(_, type_name)| type_name)
    }

    pub(crate) fn is_type_in_block(&self, name: &[u8]) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.types.iter().any(|(declared, _)| *declared == name))
    }

    // Only an earlier label makes a duplicate.
    pub(crate) fn declare_label(&mut self, name: &'a [u8], start: usize) -> bool {
        let is_duplicate = self.scopes[self.function_start..]
            .iter()
            .flat_map(|scope| &scope.labels)
            .any(|&(label, at)| label == name && at < start);
        self.current().labels.push((name, start));
        !is_duplicate
    }

    pub(crate) fn is_label(&self, name: &[u8]) -> bool {
        self.scopes[self.function_start..]
            .iter()
            .flat_map(|scope| &scope.labels)
            .any(|&(label, _)| label == name)
    }
}
