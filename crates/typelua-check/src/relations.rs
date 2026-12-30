//! Relations between types.

use crate::types::{FunctionType, TableType, TypeData, TypeId, TypeTable};

pub(crate) fn is_assignable(types: &TypeTable, from: TypeId, to: TypeId) -> bool {
    let mut relation = Relation {
        types,
        assumed: Vec::new(),
    };
    relation.is_assignable(from, to)
}

pub(crate) fn is_related(types: &TypeTable, left: TypeId, right: TypeId) -> bool {
    is_assignable(types, left, right) || is_assignable(types, right, left)
}

pub(crate) fn overlaps(types: &TypeTable, left: TypeId, right: TypeId) -> bool {
    let (left, right) = (types.expand(left), types.expand(right));
    if left == right {
        return true;
    }
    match (types.get(left), types.get(right)) {
        (TypeData::Union(members), _) => {
            members.iter().any(|&member| overlaps(types, member, right))
        }
        (_, TypeData::Union(members)) => {
            members.iter().any(|&member| overlaps(types, left, member))
        }
        (TypeData::Integer, TypeData::Number) | (TypeData::Number, TypeData::Integer) => true,
        (TypeData::Literal(_), TypeData::String) | (TypeData::String, TypeData::Literal(_)) => true,
        (TypeData::Table(_), TypeData::Table(_)) => true,
        (TypeData::Function(_), TypeData::Function(_)) => true,
        (TypeData::True | TypeData::False, TypeData::Boolean) => true,
        (TypeData::Boolean, TypeData::True | TypeData::False) => true,
        (left, right) => left.is_open() || right.is_open(),
    }
}

/// One question whether a type fits another.
struct Relation<'a> {
    types: &'a TypeTable,
    /// Pairs taken to fit while they are compared, so a recursive type ends.
    assumed: Vec<(TypeId, TypeId)>,
}

impl Relation<'_> {
    fn is_assignable(&mut self, from: TypeId, to: TypeId) -> bool {
        if from == to {
            return true;
        }
        let fits_all = [TypeId::ERROR, TypeId::ANY];
        if fits_all.contains(&from) || fits_all.contains(&to) {
            return true;
        }
        if from == TypeId::NEVER || to == TypeId::UNKNOWN {
            return true;
        }

        let types = self.types;
        let (expanded_from, expanded_to) = (types.expand(from), types.expand(to));
        if (expanded_from, expanded_to) != (from, to) {
            if self.assumed.contains(&(from, to)) {
                return true;
            }
            let assumed = self.assumed.len();
            self.assumed.push((from, to));
            let fits = self.is_assignable(expanded_from, expanded_to);
            // What did not fit must not pass when it is asked again.
            if !fits {
                self.assumed.truncate(assumed);
            }
            return fits;
        }

        match (types.get(from), types.get(to)) {
            (TypeData::Union(members), _) => {
                members.iter().all(|&member| self.is_assignable(member, to))
            }
            (_, TypeData::Union(members)) => members
                .iter()
                .any(|&member| self.is_assignable(from, member)),
            (TypeData::Integer, TypeData::Number) => true,
            (TypeData::Literal(_), TypeData::String) => true,
            (TypeData::True | TypeData::False, TypeData::Boolean) => true,
            (TypeData::Function(from), TypeData::Function(to)) => self.function_fits(from, to),
            (TypeData::Table(from), TypeData::Table(to)) => self.table_fits(from, to),
            // `T: Shape` fits what `Shape` fits.
            (TypeData::Parameter { .. }, _) => match types.constraint(from) {
                Some(constraint) => self.is_assignable(constraint, to),
                None => false,
            },
            _ => false,
        }
    }

    fn table_fits(&mut self, from: &TableType, to: &TableType) -> bool {
        for (name, wanted) in &to.fields {
            let fits = match from.field(name) {
                Some(found) => self.is_assignable(found, *wanted),
                // A missing field reads as `nil`.
                None => self.is_assignable(TypeId::NIL, *wanted),
            };
            if !fits {
                return false;
            }
        }
        let Some((wanted_key, wanted_value)) = to.indexer else {
            return true;
        };
        match from.indexer {
            Some((key, value)) => {
                self.fits_either_way(key, wanted_key) && self.is_assignable(value, wanted_value)
            }
            // `{ a = 1 }` as `{ [string]: integer }`.
            None => {
                self.is_assignable(TypeId::STRING, wanted_key)
                    && from
                        .fields
                        .iter()
                        .all(|&(_, ty)| self.is_assignable(ty, wanted_value))
            }
        }
    }

    fn fits_either_way(&mut self, left: TypeId, right: TypeId) -> bool {
        self.is_assignable(left, right) || self.is_assignable(right, left)
    }

    fn function_fits(&mut self, from: &FunctionType, to: &FunctionType) -> bool {
        // Generic functions fit only themselves.
        if !from.generics.is_empty() || !to.generics.is_empty() {
            return false;
        }

        let count = from.parameters.types.len().max(to.parameters.types.len());
        for index in 0..count {
            // Fewer parameters are fine.
            let Some(wanted) = from.parameters.get(index) else {
                continue;
            };
            let fits = match to.parameters.get(index) {
                Some(given) => self.is_assignable(given, wanted),
                None => self.is_assignable(TypeId::NIL, wanted),
            };
            if !fits {
                return false;
            }
        }
        if let (Some(wanted), Some(given)) = (from.parameters.rest, to.parameters.rest)
            && !self.is_assignable(given, wanted)
        {
            return false;
        }

        // `()` takes any results.
        let (found, expected) = (&from.results, &to.results);
        if expected.types.is_empty() && expected.rest.is_none() {
            return true;
        }
        if expected.rest.is_none()
            && (found.rest.is_some() || found.types.len() > expected.types.len())
        {
            return false;
        }
        for (index, &expected) in expected.types.iter().enumerate() {
            if !self.is_assignable(found.at(index), expected) {
                return false;
            }
        }
        match expected.rest {
            Some(rest) => {
                let extra = found.types.iter().skip(expected.types.len());
                extra
                    .chain(&found.rest)
                    .all(|&ty| self.is_assignable(ty, rest))
            }
            None => true,
        }
    }
}
