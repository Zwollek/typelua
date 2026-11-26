//! Standard functions the checker knows by name.

use typelua_syntax::ast::{Expression, ExpressionKind};

use super::Checker;
use super::annotations::string_value;
use super::narrow::unparenthesized;
use crate::error::CheckErrorKind;
use crate::types::{TypeId, TypeList};

const TYPE_NAMES: [&str; 8] = [
    "nil", "boolean", "number", "string", "table", "function", "thread", "userdata",
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Builtin {
    Type,
    Assert,
    Error,
}

impl Checker<'_> {
    pub(super) fn builtin(&mut self, callee: &Expression) -> Option<Builtin> {
        if callee.kind != ExpressionKind::Name {
            return None;
        }
        let name = self.text(callee.span);
        let builtin = match name {
            b"type" => Builtin::Type,
            b"assert" => Builtin::Assert,
            b"error" => Builtin::Error,
            _ => return None,
        };
        self.scopes.variable(name).is_none().then_some(builtin)
    }

    pub(super) fn check_type_name(&mut self, call: &Expression, name: &Expression) {
        let (call, name) = (unparenthesized(call), unparenthesized(name));
        let ExpressionKind::Call { callee, .. } = &call.kind else {
            return;
        };
        if name.kind != ExpressionKind::String || self.builtin(callee) != Some(Builtin::Type) {
            return;
        }
        let value = string_value(self.text(name.span));
        if !TYPE_NAMES.contains(&value.as_str()) {
            let names = TYPE_NAMES.map(|name| format!("`{name}`")).join(", ");
            self.error_with_help(
                CheckErrorKind::TypeName(value),
                name.span,
                format!("`type` returns one of {names}"),
            );
        }
    }

    pub(super) fn call_builtin(&mut self, builtin: Builtin, arguments: &[Expression]) -> TypeList {
        let mut results = TypeList::default();
        match builtin {
            Builtin::Type => {
                self.infer_all(arguments);
                results.types.push(TypeId::STRING);
            }
            Builtin::Error => {
                self.infer_all(arguments);
                results.types.push(TypeId::NEVER);
            }
            // `x` is true after `assert(x)`.
            Builtin::Assert => {
                if let Some((first, rest)) = arguments.split_first() {
                    let condition = self.condition(first, None);
                    self.apply(&condition.when_true);
                    results.types.push(self.types.truthy(condition.ty));
                    for argument in rest {
                        results.types.push(self.infer(argument));
                    }
                }
            }
        }
        results
    }
}
