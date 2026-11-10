//! Relations between types.

use crate::types::{TypeData, TypeId, TypeTable};

pub(crate) fn is_assignable(types: &TypeTable, from: TypeId, to: TypeId) -> bool {
    let mut relation = Relation {
        types,
        assumed: Vec::new(),
    };
    relation.is_assignable(from, to)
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
