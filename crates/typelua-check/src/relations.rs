//! Relations between types.

use crate::types::{TypeData, TypeId, TypeTable};

pub(crate) fn is_assignable(types: &TypeTable, from: TypeId, to: TypeId) -> bool {
    let mut relation = Relation {
        types,
        assumed: Vec::new(),
    };
    relation.is_assignable(from, to)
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
        (left, right) => is_open(left) || is_open(right),
    }
}

// Types that say too little to rule a value out.
fn is_open(data: &TypeData) -> bool {
    matches!(
        data,
        TypeData::Any
            | TypeData::Unknown
            | TypeData::Error
            | TypeData::Parameter { .. }
            | TypeData::Named { .. }
    )
}

struct Relation<'a> {
    types: &'a TypeTable,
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
            self.assumed.push((from, to));
            return self.is_assignable(expanded_from, expanded_to);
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
            _ => false,
        }
    }
}
