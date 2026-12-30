//! Types and the table that stores them.

use std::collections::HashMap;
use std::fmt;

/// The index of a type in the [`TypeTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct TypeId(u32);

/// The index of an alias in the [`TypeTable`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct AliasId(u32);

impl TypeId {
    pub(crate) const ANY: TypeId = TypeId(0);
    pub(crate) const UNKNOWN: TypeId = TypeId(1);
    pub(crate) const NEVER: TypeId = TypeId(2);
    pub(crate) const NIL: TypeId = TypeId(3);
    pub(crate) const BOOLEAN: TypeId = TypeId(4);
    pub(crate) const INTEGER: TypeId = TypeId(5);
    pub(crate) const NUMBER: TypeId = TypeId(6);
    pub(crate) const STRING: TypeId = TypeId(7);
    // Fits everything.
    pub(crate) const ERROR: TypeId = TypeId(8);
    // The two halves of `boolean`.
    pub(crate) const TRUE: TypeId = TypeId(9);
    pub(crate) const FALSE: TypeId = TypeId(10);
    pub(crate) const EMPTY_TABLE: TypeId = TypeId(11);
}

/// What a type is.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum TypeData {
    /// `any`: fits everything and takes everything.
    Any,
    /// `unknown`: takes every value and fits only itself.
    Unknown,
    /// `never`: the type of no value.
    Never,
    /// `nil`.
    Nil,
    /// `boolean`.
    Boolean,
    /// `integer`.
    Integer,
    /// `number`.
    Number,
    /// `string`.
    String,
    /// The type after a reported mistake; it fits everything.
    Error,
    /// `true`, one half of `boolean`.
    True,
    /// `false`, the other half of `boolean`.
    False,
    /// A string literal type, like `"open"`.
    Literal(String),
    /// `A | B`: flat, sorted and without repeats.
    Union(Vec<TypeId>),
    /// `(x: T) -> U`.
    Function(FunctionType),
    /// `{ x: T, [K]: V }`.
    Table(TableType),
    /// A use of an alias, like `Box<T>`; expanded when it is needed.
    Named {
        alias: AliasId,
        arguments: Vec<TypeId>,
    },
    /// A type parameter, like `T` in `<T>(x: T) -> T`.
    Parameter { id: u32, name: String },
}

impl TypeData {
    // Types that say too little to rule a value out.
    pub(crate) fn is_open(&self) -> bool {
        matches!(
            self,
            TypeData::Any
                | TypeData::Unknown
                | TypeData::Error
                | TypeData::Parameter { .. }
                | TypeData::Named { .. }
        )
    }
}

/// A function type with its type parameters.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct FunctionType {
    pub(crate) generics: Vec<TypeId>,
    pub(crate) parameters: TypeList,
    pub(crate) results: TypeList,
}

/// The types of parameters or results.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub(crate) struct TypeList {
    pub(crate) types: Vec<TypeId>,
    /// The type of every further one, like `...T`.
    pub(crate) rest: Option<TypeId>,
}

impl TypeList {
    pub(crate) fn get(&self, index: usize) -> Option<TypeId> {
        self.types.get(index).copied().or(self.rest)
    }

    // A position past the end holds `nil`.
    pub(crate) fn at(&self, index: usize) -> TypeId {
        self.get(index).unwrap_or(TypeId::NIL)
    }
}

/// A table type.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct TableType {
    pub(crate) fields: Vec<(String, TypeId)>,
    /// The key and value types of `[K]: V`.
    pub(crate) indexer: Option<(TypeId, TypeId)>,
}

impl TableType {
    pub(crate) fn field(&self, name: &str) -> Option<TypeId> {
        self.fields
            .iter()
            .find(|(field, _)| field == name)
            .map(|&(_, ty)| ty)
    }
}

/// A `type` declaration.
pub(crate) struct Alias {
    pub(crate) name: String,
    pub(crate) parameters: Vec<TypeId>,
    pub(crate) value: TypeId,
    /// The value is set.
    is_ready: bool,
    /// Uses with type arguments, filled in once the value is set.
    uses: Vec<TypeId>,
}

const SHOWN_FIELDS: usize = 5;

// Stops a type that grows forever, like `T<{A}>` inside `T<A>`.
const MAX_INSTANCE_DEPTH: u32 = 32;

/// Holds every type once, under its [`TypeId`].
pub(crate) struct TypeTable {
    types: Vec<TypeData>,
    interned: HashMap<TypeData, TypeId>,
    aliases: Vec<Alias>,
    /// How many type parameters are made so far.
    parameters: u32,
    /// A use of a generic alias and its value with the arguments filled in.
    instances: HashMap<TypeId, TypeId>,
    instance_depth: u32,
    /// A type parameter and the type it has to fit.
    constraints: HashMap<TypeId, TypeId>,
}

impl TypeTable {
    pub(crate) fn new() -> Self {
        let mut table = Self {
            types: Vec::new(),
            interned: HashMap::new(),
            aliases: Vec::new(),
            parameters: 0,
            instances: HashMap::new(),
            instance_depth: 0,
            constraints: HashMap::new(),
        };
        // The order matches the constants of `TypeId`.
        let simple = [
            TypeData::Any,
            TypeData::Unknown,
            TypeData::Never,
            TypeData::Nil,
            TypeData::Boolean,
            TypeData::Integer,
            TypeData::Number,
            TypeData::String,
            TypeData::Error,
            TypeData::True,
            TypeData::False,
            TypeData::Table(TableType {
                fields: Vec::new(),
                indexer: None,
            }),
        ];
        for data in simple {
            table.intern(data);
        }
        table
    }

    pub(crate) fn get(&self, id: TypeId) -> &TypeData {
        &self.types[id.0 as usize]
    }

    fn intern(&mut self, data: TypeData) -> TypeId {
        if let Some(&id) = self.interned.get(&data) {
            return id;
        }
        let id = TypeId(self.types.len() as u32);
        self.types.push(data.clone());
        self.interned.insert(data, id);
        id
    }

    pub(crate) fn literal(&mut self, text: String) -> TypeId {
        self.intern(TypeData::Literal(text))
    }

    pub(crate) fn function(&mut self, function: FunctionType) -> TypeId {
        self.intern(TypeData::Function(function))
    }

    pub(crate) fn table(&mut self, table: TableType) -> TypeId {
        self.intern(TypeData::Table(table))
    }

    pub(crate) fn named(&mut self, alias: AliasId, arguments: Vec<TypeId>) -> TypeId {
        let has_arguments = !arguments.is_empty();
        let id = self.intern(TypeData::Named { alias, arguments });
        let entry = &mut self.aliases[alias.0 as usize];
        if has_arguments && !entry.uses.contains(&id) {
            entry.uses.push(id);
            if entry.is_ready {
                self.instantiate(id);
            }
        }
        id
    }

    fn instantiate(&mut self, id: TypeId) {
        let TypeData::Named { alias, arguments } = self.get(id) else {
            return;
        };
        if self.instance_depth >= MAX_INSTANCE_DEPTH {
            return;
        }
        let alias = self.alias(*alias);
        let pairs: Vec<(TypeId, TypeId)> = alias
            .parameters
            .iter()
            .copied()
            .zip(arguments.iter().copied())
            .collect();
        let value = alias.value;
        self.instance_depth += 1;
        let instance = self.substitute(value, &pairs);
        self.instance_depth -= 1;
        self.instances.insert(id, instance);
    }

    pub(crate) fn substitute(&mut self, id: TypeId, pairs: &[(TypeId, TypeId)]) -> TypeId {
        if pairs.is_empty() {
            return id;
        }
        match self.get(id).clone() {
            TypeData::Parameter { .. } => pairs
                .iter()
                .find(|(parameter, _)| *parameter == id)
                .map_or(id, |&(_, ty)| ty),
            TypeData::Union(members) => {
                let mut replaced = Vec::new();
                for member in members {
                    replaced.push(self.substitute(member, pairs));
                }
                self.union(&replaced)
            }
            TypeData::Function(function) => {
                let parameters = self.substitute_list(&function.parameters, pairs);
                let results = self.substitute_list(&function.results, pairs);
                self.function(FunctionType {
                    generics: function.generics,
                    parameters,
                    results,
                })
            }
            TypeData::Table(table) => {
                let mut fields = Vec::new();
                for (name, ty) in table.fields {
                    fields.push((name, self.substitute(ty, pairs)));
                }
                let indexer = table.indexer.map(|(key, value)| {
                    (self.substitute(key, pairs), self.substitute(value, pairs))
                });
                self.table(TableType { fields, indexer })
            }
            TypeData::Named { alias, arguments } if !arguments.is_empty() => {
                let mut replaced = Vec::new();
                for argument in arguments {
                    replaced.push(self.substitute(argument, pairs));
                }
                self.named(alias, replaced)
            }
            _ => id,
        }
    }

    pub(crate) fn substitute_list(
        &mut self,
        list: &TypeList,
        pairs: &[(TypeId, TypeId)],
    ) -> TypeList {
        let mut types = Vec::new();
        for &ty in &list.types {
            types.push(self.substitute(ty, pairs));
        }
        TypeList {
            types,
            rest: list.rest.map(|rest| self.substitute(rest, pairs)),
        }
    }

    pub(crate) fn mentions(&self, id: TypeId, parameters: &[TypeId]) -> bool {
        if parameters.is_empty() {
            return false;
        }
        let in_list = |list: &TypeList| {
            list.types
                .iter()
                .chain(&list.rest)
                .any(|&ty| self.mentions(ty, parameters))
        };
        match self.get(id) {
            TypeData::Parameter { .. } => parameters.contains(&id),
            TypeData::Union(members) => members
                .iter()
                .any(|&member| self.mentions(member, parameters)),
            TypeData::Function(function) => {
                in_list(&function.parameters) || in_list(&function.results)
            }
            TypeData::Table(table) => {
                let in_fields = table
                    .fields
                    .iter()
                    .any(|&(_, ty)| self.mentions(ty, parameters));
                let in_indexer = table.indexer.is_some_and(|(key, value)| {
                    self.mentions(key, parameters) || self.mentions(value, parameters)
                });
                in_fields || in_indexer
            }
            TypeData::Named { arguments, .. } => arguments
                .iter()
                .any(|&argument| self.mentions(argument, parameters)),
            _ => false,
        }
    }

    pub(crate) fn set_constraint(&mut self, parameter: TypeId, constraint: TypeId) {
        self.constraints.insert(parameter, constraint);
    }

    pub(crate) fn constraint(&self, parameter: TypeId) -> Option<TypeId> {
        self.constraints.get(&parameter).copied()
    }

    // Behind an alias; for a type parameter, its constraint.
    pub(crate) fn bound(&self, id: TypeId) -> TypeId {
        let id = self.expand(id);
        match self.constraint(id) {
            Some(constraint) if constraint != id => self.bound(constraint),
            _ => id,
        }
    }

    // A new type on every call.
    pub(crate) fn parameter(&mut self, name: String) -> TypeId {
        let id = self.parameters;
        self.parameters += 1;
        self.intern(TypeData::Parameter { id, name })
    }

    pub(crate) fn optional(&mut self, id: TypeId) -> TypeId {
        self.union(&[id, TypeId::NIL])
    }

    pub(crate) fn union(&mut self, members: &[TypeId]) -> TypeId {
        let mut flat = Vec::new();
        for &member in members {
            match self.get(member) {
                TypeData::Union(inner) => flat.extend(inner),
                _ => flat.push(member),
            }
        }
        for absorbing in [TypeId::ERROR, TypeId::ANY, TypeId::UNKNOWN] {
            if flat.contains(&absorbing) {
                return absorbing;
            }
        }
        flat.retain(|&member| member != TypeId::NEVER);
        if flat.contains(&TypeId::NUMBER) {
            flat.retain(|&member| member != TypeId::INTEGER);
        }
        if flat.contains(&TypeId::STRING) {
            flat.retain(|&member| !matches!(self.get(member), TypeData::Literal(_)));
        }
        if flat.contains(&TypeId::TRUE) && flat.contains(&TypeId::FALSE) {
            flat.push(TypeId::BOOLEAN);
        }
        if flat.contains(&TypeId::BOOLEAN) {
            flat.retain(|&member| member != TypeId::TRUE && member != TypeId::FALSE);
        }
        flat.sort();
        flat.dedup();
        match flat.len() {
            0 => TypeId::NEVER,
            1 => flat[0],
            _ => self.intern(TypeData::Union(flat)),
        }
    }

    pub(crate) fn add_alias(&mut self, name: String, parameters: Vec<TypeId>) -> AliasId {
        let id = AliasId(self.aliases.len() as u32);
        self.aliases.push(Alias {
            name,
            parameters,
            value: TypeId::ERROR,
            is_ready: false,
            uses: Vec::new(),
        });
        id
    }

    pub(crate) fn set_alias_value(&mut self, alias: AliasId, value: TypeId) {
        let entry = &mut self.aliases[alias.0 as usize];
        entry.value = value;
        entry.is_ready = true;
        for id in entry.uses.clone() {
            self.instantiate(id);
        }
    }

    pub(crate) fn alias(&self, alias: AliasId) -> &Alias {
        &self.aliases[alias.0 as usize]
    }

    pub(crate) fn expand(&self, mut id: TypeId) -> TypeId {
        while let TypeData::Named { alias, arguments } = self.get(id) {
            let behind = if arguments.is_empty() {
                Some(self.alias(*alias).value)
            } else {
                self.instances.get(&id).copied()
            };
            match behind {
                Some(behind) if behind != id => id = behind,
                _ => break,
            }
        }
        id
    }

    // `None` keeps a member as it is.
    pub(crate) fn map(
        &mut self,
        id: TypeId,
        change: &dyn Fn(&TypeData) -> Option<TypeId>,
    ) -> TypeId {
        let expanded = self.expand(id);
        let mapped = match self.get(expanded) {
            TypeData::Union(members) => {
                let mut mapped = Vec::new();
                for member in members.clone() {
                    mapped.push(self.map(member, change));
                }
                self.union(&mapped)
            }
            data => change(data).unwrap_or(expanded),
        };
        // An alias that did not change keeps its name.
        if mapped == expanded { id } else { mapped }
    }

    pub(crate) fn without_nil(&mut self, id: TypeId) -> TypeId {
        self.map(id, &|data| match data {
            TypeData::Nil => Some(TypeId::NEVER),
            _ => None,
        })
    }

    pub(crate) fn truthy(&mut self, id: TypeId) -> TypeId {
        self.map(id, &|data| match data {
            TypeData::Nil | TypeData::False => Some(TypeId::NEVER),
            TypeData::Boolean => Some(TypeId::TRUE),
            _ => None,
        })
    }

    pub(crate) fn falsy(&mut self, id: TypeId) -> TypeId {
        self.map(id, &|data| match data {
            TypeData::Boolean => Some(TypeId::FALSE),
            TypeData::Nil | TypeData::False => None,
            data if data.is_open() => None,
            _ => Some(TypeId::NEVER),
        })
    }

    pub(crate) fn widen(&mut self, id: TypeId) -> TypeId {
        self.map(id, &|data| match data {
            TypeData::True | TypeData::False => Some(TypeId::BOOLEAN),
            _ => None,
        })
    }

    pub(crate) fn display(&self, id: TypeId) -> impl fmt::Display + '_ {
        Displayed { types: self, id }
    }
}

/// A type as an error message shows it.
struct Displayed<'a> {
    types: &'a TypeTable,
    id: TypeId,
}

impl fmt::Display for Displayed<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.write(f, self.id)
    }
}

impl Displayed<'_> {
    fn write(&self, f: &mut fmt::Formatter<'_>, id: TypeId) -> fmt::Result {
        match self.types.get(id) {
            TypeData::Any => f.write_str("any"),
            TypeData::Unknown => f.write_str("unknown"),
            TypeData::Never => f.write_str("never"),
            TypeData::Nil => f.write_str("nil"),
            TypeData::Boolean => f.write_str("boolean"),
            TypeData::Integer => f.write_str("integer"),
            TypeData::Number => f.write_str("number"),
            TypeData::String => f.write_str("string"),
            TypeData::Error => f.write_str("<error>"),
            TypeData::True => f.write_str("true"),
            TypeData::False => f.write_str("false"),
            TypeData::Literal(text) => write!(f, "\"{text}\""),
            TypeData::Union(members) => self.write_union(f, members),
            TypeData::Function(function) => self.write_function(f, function),
            TypeData::Table(table) => self.write_table(f, table),
            TypeData::Named { alias, arguments } => {
                f.write_str(&self.types.alias(*alias).name)?;
                if !arguments.is_empty() {
                    f.write_str("<")?;
                    self.write_all(f, arguments)?;
                    f.write_str(">")?;
                }
                Ok(())
            }
            TypeData::Parameter { name, .. } => f.write_str(name),
        }
    }

    fn write_all(&self, f: &mut fmt::Formatter<'_>, ids: &[TypeId]) -> fmt::Result {
        for (index, &id) in ids.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            self.write(f, id)?;
        }
        Ok(())
    }

    // `string | nil` is written `string?`.
    fn write_union(&self, f: &mut fmt::Formatter<'_>, members: &[TypeId]) -> fmt::Result {
        let is_optional = members.contains(&TypeId::NIL);
        let rest: Vec<TypeId> = members
            .iter()
            .copied()
            .filter(|&member| member != TypeId::NIL)
            .collect();
        if is_optional && rest.len() > 1 {
            f.write_str("(")?;
        }
        for (index, &member) in rest.iter().enumerate() {
            if index > 0 {
                f.write_str(" | ")?;
            }
            // `() -> A | B` would read as a function that returns a union.
            let is_function = matches!(self.types.get(member), TypeData::Function(_));
            if is_function {
                f.write_str("(")?;
            }
            self.write(f, member)?;
            if is_function {
                f.write_str(")")?;
            }
        }
        if is_optional && rest.len() > 1 {
            f.write_str(")")?;
        }
        if is_optional {
            f.write_str("?")?;
        }
        Ok(())
    }

    fn write_function(&self, f: &mut fmt::Formatter<'_>, function: &FunctionType) -> fmt::Result {
        if !function.generics.is_empty() {
            f.write_str("<")?;
            self.write_all(f, &function.generics)?;
            f.write_str(">")?;
        }
        f.write_str("(")?;
        self.write_list(f, &function.parameters)?;
        f.write_str(") -> ")?;
        let results = &function.results;
        if results.types.len() == 1 && results.rest.is_none() {
            return self.write(f, results.types[0]);
        }
        f.write_str("(")?;
        self.write_list(f, results)?;
        f.write_str(")")
    }

    fn write_list(&self, f: &mut fmt::Formatter<'_>, list: &TypeList) -> fmt::Result {
        self.write_all(f, &list.types)?;
        if let Some(rest) = list.rest {
            if !list.types.is_empty() {
                f.write_str(", ")?;
            }
            f.write_str("...")?;
            self.write(f, rest)?;
        }
        Ok(())
    }

    fn write_table(&self, f: &mut fmt::Formatter<'_>, table: &TableType) -> fmt::Result {
        if let (true, Some((TypeId::INTEGER, value))) = (table.fields.is_empty(), table.indexer) {
            f.write_str("{")?;
            self.write(f, value)?;
            return f.write_str("}");
        }
        if table.fields.is_empty() && table.indexer.is_none() {
            return f.write_str("{}");
        }
        f.write_str("{ ")?;
        for (index, (name, value)) in table.fields.iter().enumerate() {
            if index > 0 {
                f.write_str(", ")?;
            }
            if index == SHOWN_FIELDS {
                f.write_str("...")?;
                break;
            }
            write!(f, "{name}: ")?;
            self.write(f, *value)?;
        }
        if let Some((key, value)) = table.indexer {
            if !table.fields.is_empty() {
                f.write_str(", ")?;
            }
            f.write_str("[")?;
            self.write(f, key)?;
            f.write_str("]: ")?;
            self.write(f, value)?;
        }
        f.write_str(" }")
    }
}
