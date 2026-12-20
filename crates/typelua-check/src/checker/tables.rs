//! Table values, fields, elements and methods.

use typelua_syntax::Span;
use typelua_syntax::ast::{
    Expression, ExpressionKind, FunctionBody, FunctionName, Name, TableField, TableFieldKind,
};

use super::annotations::string_value;
use super::functions::{Own, Usage, rest_of};
use super::narrow::{Path, unparenthesized};
use super::{Checker, UNTYPED};
use crate::error::CheckErrorKind;
use crate::relations::is_assignable;
use crate::scope::TypeName;
use crate::types::{AliasId, TableType, TypeData, TypeId, TypeList};

// The number of single-character edits between two names.
fn distance(left: &str, right: &str) -> usize {
    let right: Vec<char> = right.chars().collect();
    let mut row: Vec<usize> = (0..=right.len()).collect();
    for (i, a) in left.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, &b) in right.iter().enumerate() {
            let replaced = diagonal + usize::from(a != b);
            diagonal = row[j + 1];
            row[j + 1] = replaced.min(row[j] + 1).min(diagonal + 1);
        }
    }
    row[right.len()]
}

impl<'a> Checker<'a> {
    pub(super) fn field_type(&mut self, ty: TypeId, name: &str) -> Option<TypeId> {
        let expanded = self.types.bound(ty);
        match self.types.get(expanded) {
            TypeData::Any | TypeData::Error => Some(expanded),
            TypeData::Table(table) => table.field(name).or(match table.indexer {
                Some((key, value)) if is_assignable(self.types, TypeId::STRING, key) => Some(value),
                _ => None,
            }),
            // Every member must have the field.
            TypeData::Union(members) => {
                let mut found = Vec::new();
                for member in members.clone() {
                    found.push(self.field_type(member, name)?);
                }
                Some(self.types.union(&found))
            }
            // `s:upper()` is `string.upper(s)`.
            TypeData::String | TypeData::Literal(_) => {
                let library = self.scopes.standard(b"string")?;
                self.field_type(library, name)
            }
            TypeData::Named { .. } => Some(UNTYPED),
            _ => None,
        }
    }

    fn element_type(&mut self, ty: TypeId, key: TypeId) -> Option<TypeId> {
        let expanded = self.types.bound(ty);
        match self.types.get(expanded) {
            TypeData::Any | TypeData::Error => Some(expanded),
            TypeData::Table(table) => match table.indexer {
                Some((wanted, value)) if is_assignable(self.types, key, wanted) => Some(value),
                _ => None,
            },
            TypeData::Union(members) => {
                let mut found = Vec::new();
                for member in members.clone() {
                    found.push(self.element_type(member, key)?);
                }
                Some(self.types.union(&found))
            }
            TypeData::Named { .. } => Some(UNTYPED),
            _ => None,
        }
    }

    fn field_names(&self, ty: TypeId) -> Option<Vec<String>> {
        match self.types.get(self.types.bound(ty)) {
            TypeData::Table(table) => {
                Some(table.fields.iter().map(|(name, _)| name.clone()).collect())
            }
            TypeData::Union(members) => {
                let mut names = Vec::new();
                for &member in members {
                    names.extend(self.field_names(member)?);
                }
                Some(names)
            }
            TypeData::String | TypeData::Literal(_) => {
                self.field_names(self.scopes.standard(b"string")?)
            }
            _ => None,
        }
    }

    fn not_indexable(&mut self, ty: TypeId, object: Span) {
        let kind = CheckErrorKind::NotIndexable(self.display(ty));
        let is_optional = ty != TypeId::NIL && is_assignable(self.types, TypeId::NIL, ty);
        if is_optional {
            let help = "this value can be `nil`; check for `nil` first".to_string();
            self.error_with_help(kind, object, help);
        } else {
            self.error(kind, object);
        }
    }

    fn unknown_field(&mut self, ty: TypeId, field: &str, span: Span, object: Span, help: &str) {
        let Some(names) = self.field_names(ty) else {
            self.not_indexable(ty, object);
            return;
        };
        let kind = CheckErrorKind::UnknownField {
            field: field.to_string(),
            ty: self.display(ty),
        };
        let similar = names
            .iter()
            .filter(|name| distance(name, field) < name.len().min(3))
            .min_by_key(|name| distance(name, field));
        match similar {
            Some(similar) => {
                self.error_with_help(kind, span, format!("there is a field `{similar}`"));
            }
            None if help.is_empty() => self.error(kind, span),
            None => self.error_with_help(kind, span, help.to_string()),
        }
    }

    pub(super) fn field(
        &mut self,
        expression: &Expression,
        object: &Expression,
        name: Name,
    ) -> TypeId {
        if let Some(path) = self.path(expression)
            && let Some(known) = self.known(&path)
        {
            return known;
        }
        let object_type = self.infer(object);
        let field = self.name(name.span);
        match self.field_type(object_type, &field) {
            Some(ty) => ty,
            None => {
                self.unknown_field(object_type, &field, name.span, object.span, "");
                TypeId::ERROR
            }
        }
    }

    pub(super) fn index(&mut self, object: &Expression, key: &Expression) -> TypeId {
        let object_type = self.infer(object);
        self.element(object_type, key, object)
            .unwrap_or(TypeId::ERROR)
    }

    fn element(
        &mut self,
        object_type: TypeId,
        key: &Expression,
        object: &Expression,
    ) -> Option<TypeId> {
        // `t["name"]` is `t.name`.
        let name = match unparenthesized(key).kind {
            ExpressionKind::String => Some(string_value(self.text(key.span))),
            _ => None,
        };
        if let Some(name) = &name
            && let Some(ty) = self.field_type(object_type, name)
        {
            return Some(ty);
        }
        let key_type = self.infer(key);
        if let Some(ty) = self.element_type(object_type, key_type) {
            return Some(ty);
        }
        let bound = self.types.bound(object_type);
        let is_string = matches!(
            self.types.get(bound),
            TypeData::String | TypeData::Literal(_)
        );
        if is_string || self.field_names(object_type).is_none() {
            self.not_indexable(object_type, object.span);
        } else if let Some(name) = name {
            self.unknown_field(object_type, &name, key.span, object.span, "");
        } else {
            let key_type = self.types.widen(key_type);
            let kind = CheckErrorKind::Index {
                ty: self.display(object_type),
                key: self.display(key_type),
            };
            let help = match &unparenthesized(object).kind {
                ExpressionKind::Field {
                    object: owner,
                    name,
                } if object_type == TypeId::EMPTY_TABLE => {
                    format!(
                        "declare the type of `{}` with a field like `{}: {{string}}`",
                        self.name(owner.span),
                        self.name(name.span)
                    )
                }
                _ => "give the table an indexer, like `{string}` or `{ [string]: number }`"
                    .to_string(),
            };
            self.error_with_help(kind, key.span, help);
        }
        None
    }

    pub(super) fn method_call(
        &mut self,
        object: &Expression,
        method: Name,
        arguments: &[Expression],
        span: Span,
        usage: Usage,
    ) -> TypeList {
        let object_type = self.infer(object);
        let name = self.name(method.span);
        let Some(callee) = self.field_type(object_type, &name) else {
            self.unknown_field(object_type, &name, method.span, object.span, "");
            self.infer_all(arguments);
            return rest_of(TypeId::ERROR);
        };
        let receiver = Some((object_type, object.span));
        let results = self.call_type(callee, method.span, receiver, arguments, span, usage);
        self.file_results(object_type, &name, arguments)
            .unwrap_or(results)
    }

    // Names give fields, the other entries give the indexer.
    pub(super) fn table(&mut self, fields: &[TableField]) -> TypeId {
        let mut named: Vec<(String, TypeId)> = Vec::new();
        let (mut keys, mut values) = (Vec::new(), Vec::new());
        for (index, field) in fields.iter().enumerate() {
            match &field.kind {
                TableFieldKind::Named { name, value } => {
                    let ty = self.infer(value);
                    let ty = self.types.widen(ty);
                    let name = self.name(name.span);
                    // Lua keeps the last value of a repeated name.
                    named.retain(|(earlier, _)| *earlier != name);
                    named.push((name, ty));
                }
                TableFieldKind::Positional(value) => {
                    keys.push(TypeId::INTEGER);
                    let is_last = index + 1 == fields.len();
                    if is_last && let Some(spread) = self.results_of(value, None) {
                        values.extend(spread.types);
                        values.extend(spread.rest);
                    } else {
                        values.push(self.infer(value));
                    }
                }
                TableFieldKind::Keyed { key, value } => {
                    keys.push(self.infer(key));
                    values.push(self.infer(value));
                }
            }
        }
        let indexer = if keys.is_empty() {
            None
        } else {
            let (key, value) = (self.types.union(&keys), self.types.union(&values));
            Some((self.types.widen(key), self.types.widen(value)))
        };
        self.types.table(TableType {
            fields: named,
            indexer,
        })
    }

    pub(super) fn table_expecting(
        &mut self,
        fields: &[TableField],
        expected: TypeId,
    ) -> (TypeId, Vec<String>) {
        let Some(target) = self.table_target(fields, expected) else {
            return (self.table(fields), Vec::new());
        };
        let TypeData::Table(table) = self.types.get(self.types.expand(target)) else {
            return (self.table(fields), Vec::new());
        };
        let table = table.clone();
        let (key_type, element) = table.indexer.unwrap_or((TypeId::ERROR, TypeId::ERROR));

        let mut given = Vec::new();
        let mut has_unknown = false;
        for (index, field) in fields.iter().enumerate() {
            match &field.kind {
                TableFieldKind::Named { name, value } => {
                    let text = self.name(name.span);
                    match self.field_type(target, &text) {
                        Some(ty) => self.check(value, ty),
                        None => {
                            self.infer(value);
                            self.unknown_field(target, &text, name.span, name.span, "");
                            has_unknown = true;
                        }
                    }
                    given.push(text);
                }
                TableFieldKind::Positional(value) => {
                    let is_last = index + 1 == fields.len();
                    if is_last && let Some(spread) = self.results_of(value, Some(element)) {
                        for ty in spread.types.into_iter().chain(spread.rest) {
                            if !is_assignable(self.types, ty, element) {
                                self.mismatch(value.span, element, ty, None);
                            }
                        }
                    } else {
                        self.check(value, element);
                    }
                }
                TableFieldKind::Keyed { key, value } => {
                    self.check(key, key_type);
                    self.check(value, element);
                }
            }
        }

        let mut missing = Vec::new();
        // A misspelled name is not also a missing field.
        if has_unknown {
            return (target, missing);
        }
        for (name, ty) in table.fields {
            // A field that takes `nil` can be left out.
            if !given.contains(&name) && !is_assignable(self.types, TypeId::NIL, ty) {
                missing.push(name);
            }
        }
        (target, missing)
    }

    fn table_target(&mut self, fields: &[TableField], expected: TypeId) -> Option<TypeId> {
        let is_table =
            |id: TypeId| matches!(self.types.get(self.types.expand(id)), TypeData::Table(_));
        let candidates: Vec<TypeId> = match self.types.get(self.types.expand(expected)) {
            TypeData::Table(_) => vec![expected],
            TypeData::Union(members) => {
                members.iter().copied().filter(|&id| is_table(id)).collect()
            }
            _ => Vec::new(),
        };
        if let [only] = candidates[..] {
            // With one choice, unknown names are reported against it.
            return self.has_place(only, fields, false).then_some(only);
        }
        candidates
            .into_iter()
            .find(|&candidate| self.has_place(candidate, fields, true))
    }

    fn has_place(&mut self, target: TypeId, fields: &[TableField], names: bool) -> bool {
        let TypeData::Table(table) = self.types.get(self.types.expand(target)) else {
            return false;
        };
        let table = table.clone();
        let takes = |key: TypeId| match table.indexer {
            Some((wanted, _)) => is_assignable(self.types, key, wanted),
            None => false,
        };
        let (takes_integer, takes_any) = (takes(TypeId::INTEGER), table.indexer.is_some());
        for field in fields {
            let has_place = match &field.kind {
                TableFieldKind::Positional(_) => takes_integer,
                TableFieldKind::Keyed { .. } => takes_any,
                TableFieldKind::Named { .. } if !names => true,
                TableFieldKind::Named { name, value } => {
                    let text = self.name(name.span);
                    match self.field_type(target, &text) {
                        Some(ty) => self.is_possible(value, ty),
                        None => false,
                    }
                }
            };
            if !has_place {
                return false;
            }
        }
        true
    }

    // `kind = "rect"` rules out a member with `kind: "circle"`.
    fn is_possible(&mut self, value: &Expression, ty: TypeId) -> bool {
        let value = unparenthesized(value);
        let found = match value.kind {
            ExpressionKind::String if self.expects_literal(ty) => {
                self.types.literal(string_value(self.text(value.span)))
            }
            ExpressionKind::True if self.expects_half(ty) => TypeId::TRUE,
            ExpressionKind::False if self.expects_half(ty) => TypeId::FALSE,
            _ => return true,
        };
        is_assignable(self.types, found, ty)
    }

    pub(super) fn empty_table(&mut self, expression: &Expression) -> Option<&'a [u8]> {
        let expression = unparenthesized(expression);
        if expression.kind != ExpressionKind::Name {
            return None;
        }
        let name = self.text(expression.span);
        let variable = self.scopes.variable(name)?;
        variable.is_empty_table.then_some(name)
    }

    pub(super) fn set_table_type(&mut self, name: &[u8], ty: TypeId) {
        if let Some(variable) = self.scopes.variable(name) {
            variable.ty = Some(ty);
            variable.is_empty_table = false;
        }
    }

    pub(super) fn fill_empty_table(&mut self, target: &Expression, value: Option<TypeId>) -> bool {
        let ExpressionKind::Index { object, key } = &target.kind else {
            return false;
        };
        let Some(name) = self.empty_table(object) else {
            return false;
        };
        let key = self.infer(key);
        let key = self.types.widen(key);
        // `t[k] = nil` says nothing.
        if let Some(value) = value.filter(|&value| value != TypeId::NIL) {
            let ty = self.types.table(TableType {
                fields: Vec::new(),
                indexer: Some((key, value)),
            });
            self.set_table_type(name, ty);
        }
        true
    }

    pub(super) fn place_type(&mut self, target: &Expression) -> Option<TypeId> {
        match &target.kind {
            ExpressionKind::Field { object, name } => {
                let object_type = self.infer(object);
                let field = self.name(name.span);
                self.provide(object, &field);
                let ty = self.field_type(object_type, &field);
                if ty.is_none() {
                    let help = "declare the field in the type of the table first";
                    self.unknown_field(object_type, &field, name.span, object.span, help);
                }
                ty
            }
            ExpressionKind::Index { object, key } => {
                let object_type = self.infer(object);
                self.element(object_type, key, object)
            }
            _ => {
                self.infer(target);
                None
            }
        }
    }

    // A field assigned later no longer counts as left out.
    fn provide(&mut self, object: &Expression, field: &str) {
        if object.kind != ExpressionKind::Name {
            return;
        }
        if let Some(variable) = self.scopes.variable(self.text(object.span)) {
            variable.missing.retain(|missing| missing != field);
        }
    }

    pub(super) fn function_field(&mut self, name: &FunctionName, body: &FunctionBody) {
        let (objects, field) = match (name.method, name.path.split_last()) {
            (Some(method), _) => (name.path.as_slice(), method),
            (None, Some((last, objects))) => (objects, *last),
            (None, None) => return,
        };
        let Some((root, between)) = objects.split_first() else {
            return;
        };
        let mut object_type = self.read(root.span);
        let mut object = root.span;
        for step in between {
            let text = self.name(step.span);
            object_type = match self.field_type(object_type, &text) {
                Some(ty) => ty,
                None => {
                    self.unknown_field(object_type, &text, step.span, object, "");
                    TypeId::ERROR
                }
            };
            object = Span::new(root.span.start, step.span.end);
        }

        let text = self.name(field.span);
        let receiver = name.method.map(|_| object_type);
        if between.is_empty()
            && let Some(variable) = self.scopes.variable(self.text(root.span))
        {
            variable.missing.retain(|missing| *missing != text);
        }
        match self.field_type(object_type, &text) {
            Some(expected) => {
                let found = self.function(body, receiver, Some(expected), Own::Nothing);
                if !is_assignable(self.types, found, expected) {
                    self.mismatch(field.span, expected, found, None);
                }
            }
            None => match self.open_alias(objects) {
                Some(alias) => {
                    let found = self.function(body, receiver, None, Own::Field(alias, &text));
                    self.set_alias_field(alias, &text, found);
                }
                None => {
                    let help = "name the type of the table with `type` and declare the table \
                                in the same block, so that functions can be added to it";
                    self.unknown_field(object_type, &text, field.span, object, help);
                    self.function(body, receiver, None, Own::Nothing);
                }
            },
        }

        let mut fields: Vec<&[u8]> = between.iter().map(|step| self.text(step.span)).collect();
        fields.push(self.text(field.span));
        let path = Path {
            root: self.text(root.span),
            fields,
        };
        self.set_known(&path, None);
    }

    // The alias of `M`, when both are declared in this block.
    fn open_alias(&mut self, objects: &[Name]) -> Option<AliasId> {
        let [root] = objects else {
            return None;
        };
        let name = self.text(root.span);
        if !self.scopes.is_in_block(name) {
            return None;
        }
        let ty = self.scopes.variable(name)?.ty?;
        let TypeData::Named { alias, arguments } = self.types.get(ty) else {
            return None;
        };
        let alias = *alias;
        if !arguments.is_empty() {
            return None;
        }
        let declared = &self.types.alias(alias).name;
        let is_same = self.scopes.is_type_in_block(declared.as_bytes())
            && matches!(
                self.scopes.type_name(declared.as_bytes()),
                Some(TypeName::Alias(found)) if found == alias
            );
        let is_table = matches!(
            self.types.get(self.types.alias(alias).value),
            TypeData::Table(_)
        );
        (is_same && is_table).then_some(alias)
    }

    pub(super) fn set_alias_field(&mut self, alias: AliasId, name: &str, ty: TypeId) {
        let TypeData::Table(table) = self.types.get(self.types.alias(alias).value) else {
            return;
        };
        let mut table = table.clone();
        match table.fields.iter_mut().find(|(field, _)| field == name) {
            Some(field) => field.1 = ty,
            None => table.fields.push((name.to_string(), ty)),
        }
        let value = self.types.table(table);
        self.types.set_alias_value(alias, value);
    }

    pub(super) fn leave(&mut self) {
        for (span, fields) in self.scopes.pop() {
            let help = "add the field to the table, or assign it before the block ends";
            self.error_with_help(
                CheckErrorKind::MissingFields(fields),
                span,
                help.to_string(),
            );
        }
    }
}
