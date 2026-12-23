//! Scopes with their variables, type names and labels.

use typelua_syntax::Span;

use crate::checker::modules::ModuleId;
use crate::types::{AliasId, TypeId};

#[derive(Clone, Default)]
pub(crate) struct Known<'a> {
    pub(crate) narrowed: Option<TypeId>,
    pub(crate) paths: Vec<(Vec<&'a [u8]>, TypeId)>,
    pub(crate) is_unassigned: bool,
}

pub(crate) struct Variable<'a> {
    pub(crate) name: &'a [u8],
    pub(crate) span: Span,
    pub(crate) is_const: bool,
    pub(crate) ty: Option<TypeId>,
    pub(crate) is_inferred: bool,
    pub(crate) known: Known<'a>,
    pub(crate) is_shared: bool,
    pub(crate) is_empty_table: bool,
    pub(crate) missing: Vec<String>,
}

impl<'a> Variable<'a> {
    pub(crate) fn new(name: &'a [u8], span: Span, ty: Option<TypeId>) -> Self {
        Self {
            name,
            span,
            is_const: false,
            ty,
            is_inferred: false,
            known: Known::default(),
            is_shared: false,
            is_empty_table: false,
            missing: Vec::new(),
        }
    }

    pub(crate) fn current(&self) -> Option<TypeId> {
        self.known.narrowed.or(self.ty)
    }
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
    modules: Vec<(&'a [u8], Option<ModuleId>)>,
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

    pub(crate) fn pop(&mut self) -> Vec<(Span, Vec<String>)> {
        let Some(scope) = self.scopes.pop() else {
            return Vec::new();
        };
        let mut unfinished = Vec::new();
        for variable in scope.variables {
            if !variable.missing.is_empty() {
                unfinished.push((variable.span, variable.missing));
            }
        }
        unfinished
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

    fn variables_mut(&mut self) -> impl Iterator<Item = &mut Variable<'a>> {
        self.scopes
            .iter_mut()
            .flat_map(|scope| scope.variables.iter_mut())
    }

    pub(crate) fn snapshot(&mut self) -> Vec<Known<'a>> {
        self.variables_mut()
            .map(|variable| variable.known.clone())
            .collect()
    }

    pub(crate) fn restore(&mut self, snapshot: &[Known<'a>]) {
        for (variable, known) in self.variables_mut().zip(snapshot) {
            variable.known = known.clone();
        }
    }

    pub(crate) fn forget_narrowings(&mut self, applies: impl Fn(&[u8]) -> bool) {
        for variable in self.variables_mut() {
            if applies(variable.name) {
                variable.known = Known::default();
            }
        }
    }

    // A variable that a jump left unassigned stays so.
    pub(crate) fn enter_label(&mut self, jumps: &[Vec<Known<'a>>]) {
        for (index, variable) in self.variables_mut().enumerate() {
            let is_skipped = jumps
                .iter()
                .any(|known| known.get(index).is_some_and(|known| known.is_unassigned));
            variable.known = Known {
                is_unassigned: variable.known.is_unassigned || is_skipped,
                ..Known::default()
            };
        }
    }

    pub(crate) fn variable_at(&self, index: usize) -> Option<&'a [u8]> {
        let mut variables = self.scopes.iter().flat_map(|scope| &scope.variables);
        variables.nth(index).map(|variable| variable.name)
    }

    pub(crate) fn forget_paths(&mut self, applies: impl Fn(&[u8]) -> bool) {
        for variable in self.variables_mut() {
            if applies(variable.name) {
                variable.known.paths.clear();
            }
        }
    }

    pub(crate) fn forget_shared(&mut self) {
        for variable in self.variables_mut() {
            if variable.is_shared {
                variable.known.narrowed = None;
            }
        }
    }

    pub(crate) fn library(&self) -> Vec<(Span, TypeId)> {
        let mut names = Vec::new();
        for variable in self
            .scopes
            .first()
            .iter()
            .flat_map(|scope| &scope.variables)
        {
            if let Some(ty) = variable.ty {
                names.push((variable.span, ty));
            }
        }
        names
    }

    pub(crate) fn is_file_level(&self) -> bool {
        self.scopes.len() == 2
    }

    pub(crate) fn standard(&self, name: &[u8]) -> Option<TypeId> {
        let library = self.scopes.first()?;
        let variable = library
            .variables
            .iter()
            .find(|variable| variable.name == name);
        variable.and_then(|variable| variable.ty)
    }

    pub(crate) fn is_standard(&self, name: &[u8]) -> bool {
        let scope = self
            .scopes
            .iter()
            .rposition(|scope| scope.variables.iter().any(|variable| variable.name == name));
        scope == Some(0)
    }

    pub(crate) fn is_in_block(&self, name: &[u8]) -> bool {
        self.scopes
            .last()
            .is_some_and(|scope| scope.variables.iter().any(|variable| variable.name == name))
    }

    pub(crate) fn is_outer(&self, name: &[u8]) -> bool {
        let scope = self
            .scopes
            .iter()
            .rposition(|scope| scope.variables.iter().any(|variable| variable.name == name));
        scope.is_some_and(|scope| scope < self.function_start)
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

    pub(crate) fn declare_module(&mut self, name: &'a [u8], module: Option<ModuleId>) {
        self.current().modules.push((name, module));
    }

    pub(crate) fn module(&self, name: &[u8]) -> Option<Option<ModuleId>> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|scope| scope.modules.iter().rev())
            .find(|(declared, _)| *declared == name)
            .map(|&(_, module)| module)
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

    // The start of the label and the number of variables its block holds so far.
    pub(crate) fn label(&self, name: &[u8]) -> Option<(usize, usize)> {
        let scopes = self.scopes.iter().enumerate().skip(self.function_start);
        let (depth, start) = scopes.rev().find_map(|(depth, scope)| {
            let label = scope.labels.iter().find(|&&(label, _)| label == name);
            label.map(|&(_, start)| (depth, start))
        })?;
        let count = self.scopes[..=depth]
            .iter()
            .map(|scope| scope.variables.len())
            .sum();
        Some((start, count))
    }
}
