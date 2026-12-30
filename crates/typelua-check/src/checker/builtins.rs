//! Standard functions that need more than their declared type.

use typelua_syntax::Span;
use typelua_syntax::ast::{Expression, ExpressionKind};

use super::Checker;
use super::annotations::string_value;
use super::functions::{Usage, rest_of};
use super::narrow::unparenthesized;
use crate::error::CheckErrorKind;
use crate::relations::{is_assignable, is_related};
use crate::types::{FunctionType, TableType, TypeData, TypeId, TypeList};

const TYPE_NAMES: [&str; 8] = [
    "nil", "boolean", "number", "string", "table", "function", "thread", "userdata",
];

/// A standard function that the checker gives rules of its own.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Builtin {
    Type,
    Assert,
    Select,
    Pcall,
    Require,
    Ipairs,
    Setmetatable,
    Insert,
    Read,
    Lines,
    Date,
}

impl Checker<'_> {
    pub(super) fn builtin(&mut self, callee: &Expression) -> Option<Builtin> {
        let (name, builtin) = match &callee.kind {
            ExpressionKind::Name => {
                let name = self.text(callee.span);
                let builtin = match name {
                    b"type" => Builtin::Type,
                    b"assert" => Builtin::Assert,
                    b"select" => Builtin::Select,
                    b"pcall" => Builtin::Pcall,
                    b"require" => Builtin::Require,
                    b"ipairs" => Builtin::Ipairs,
                    b"setmetatable" => Builtin::Setmetatable,
                    _ => return None,
                };
                (name, builtin)
            }
            ExpressionKind::Field { object, name } => {
                if object.kind != ExpressionKind::Name {
                    return None;
                }
                let library = self.text(object.span);
                let builtin = match (library, self.text(name.span)) {
                    (b"table", b"insert") => Builtin::Insert,
                    (b"io", b"read") => Builtin::Read,
                    (b"io", b"lines") => Builtin::Lines,
                    (b"os", b"date") => Builtin::Date,
                    _ => return None,
                };
                (library, builtin)
            }
            _ => return None,
        };
        self.scopes.is_standard(name).then_some(builtin)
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

    pub(super) fn call_builtin(
        &mut self,
        builtin: Builtin,
        arguments: &[Expression],
        span: Span,
        usage: Usage,
    ) -> Option<TypeList> {
        match builtin {
            Builtin::Type => None,
            // `x` is true after `assert(x)`.
            Builtin::Assert => {
                let (first, rest) = arguments.split_first()?;
                let condition = self.condition(first, None);
                self.apply(&condition.when_true);
                let mut results = TypeList::default();
                results.types.push(self.types.truthy(condition.ty));
                for argument in rest {
                    results.types.push(self.infer(argument));
                }
                Some(results)
            }
            Builtin::Select => {
                let (first, rest) = arguments.split_first()?;
                let first = unparenthesized(first);
                // `select("#", ...)`.
                let counts = first.kind == ExpressionKind::String
                    && string_value(self.text(first.span)) == "#";
                if !counts {
                    self.check(first, TypeId::INTEGER);
                }
                let values = self.infer_list(rest);
                if counts {
                    return Some(TypeList {
                        types: vec![TypeId::INTEGER],
                        rest: None,
                    });
                }
                let all: Vec<TypeId> = values.types.into_iter().chain(values.rest).collect();
                Some(rest_of(self.types.union(&all)))
            }
            // The rest goes to the called function.
            Builtin::Pcall => {
                let (first, rest) = arguments.split_first()?;
                let callee = self.infer(first);
                self.call_type(callee, first.span, None, rest, span, Usage::Value);
                Some(TypeList {
                    types: vec![TypeId::BOOLEAN],
                    rest: Some(TypeId::ANY),
                })
            }
            Builtin::Require => {
                let ty = self.require(arguments, span)?;
                Some(TypeList {
                    types: vec![ty],
                    rest: None,
                })
            }
            Builtin::Ipairs => {
                let [list] = arguments else {
                    return None;
                };
                let path = self.path(list)?;
                let found = self.path_type(&path)?;
                let TypeData::Table(table) = self.types.get(self.types.expand(found)) else {
                    return None;
                };
                let is_list = match table.indexer {
                    Some((key, _)) => is_assignable(self.types, TypeId::INTEGER, key),
                    None => table.fields.is_empty(),
                };
                if is_list {
                    return None;
                }
                let callee = self.scopes.standard(b"ipairs")?;
                let TypeData::Function(function) = self.types.get(callee) else {
                    return None;
                };
                let wanted = function.parameters.at(0);
                let help = "use `pairs` for a table without integer keys".to_string();
                self.mismatch(list.span, wanted, found, Some(help));
                Some(rest_of(TypeId::ERROR))
            }
            // A table with `__index` set to itself is a class.
            Builtin::Setmetatable => {
                let [object, metatable] = arguments else {
                    return None;
                };
                let path = self.path(metatable)?;
                let class = self.path_type(&path)?;
                let TypeData::Table(table) = self.types.get(self.types.expand(class)) else {
                    return None;
                };
                if table.field("__index") != Some(class) {
                    return None;
                }
                let object = unparenthesized(object);
                match &object.kind {
                    ExpressionKind::Table { fields } => {
                        self.table_expecting(fields, class);
                    }
                    ExpressionKind::Name if self.empty_table(object).is_some() => {
                        self.set_table_type(self.text(object.span), class);
                    }
                    _ => {
                        let found = self.infer(object);
                        if !is_related(self.types, found, class) {
                            self.mismatch(object.span, class, found, None);
                        }
                    }
                }
                Some(TypeList {
                    types: vec![class],
                    rest: None,
                })
            }
            // `table.insert(list, position, value)`.
            Builtin::Insert => {
                let [list, _, _] = arguments else {
                    return None;
                };
                let callee = self.insert_at();
                Some(self.call_type(callee, list.span, None, arguments, span, usage))
            }
            Builtin::Read => {
                let results = self.read_results(arguments)?;
                self.infer_all(arguments);
                Some(results)
            }
            Builtin::Lines => {
                let results = self.read_results(arguments.get(1..).unwrap_or_default())?;
                let library = self.scopes.standard(b"io")?;
                let declared = self.field_type(library, "lines")?;
                self.call_type(declared, span, None, arguments, span, Usage::Value);
                Some(self.line_iterator(results))
            }
            Builtin::Date => {
                let result = self.date_result(arguments)?;
                let library = self.scopes.standard(b"os")?;
                let declared = self.field_type(library, "date")?;
                self.call_type(declared, span, None, arguments, span, Usage::Value);
                Some(TypeList {
                    types: vec![result],
                    rest: None,
                })
            }
        }
    }

    pub(super) fn file_results(
        &mut self,
        object: TypeId,
        method: &str,
        formats: &[Expression],
    ) -> Option<TypeList> {
        // `io.stdin` has the type of a file.
        let library = self.scopes.standard(b"io")?;
        if self.field_type(library, "stdin") != Some(object) {
            return None;
        }
        match method {
            "read" => self.read_results(formats),
            "lines" => {
                let results = self.read_results(formats)?;
                Some(self.line_iterator(results))
            }
            _ => None,
        }
    }

    fn line_iterator(&mut self, results: TypeList) -> TypeList {
        let iterator = self.types.function(FunctionType {
            generics: Vec::new(),
            parameters: TypeList::default(),
            results,
        });
        TypeList {
            types: vec![iterator],
            rest: None,
        }
    }

    fn read_results(&mut self, formats: &[Expression]) -> Option<TypeList> {
        let line = self.types.optional(TypeId::STRING);
        let mut types = Vec::new();
        for format in formats {
            let format = unparenthesized(format);
            let ty = match format.kind {
                ExpressionKind::Number => line,
                ExpressionKind::String => {
                    let text = string_value(self.text(format.span));
                    match text.trim_start_matches('*').chars().next() {
                        Some('n') => self.types.optional(TypeId::NUMBER),
                        Some('a') => TypeId::STRING,
                        Some('l' | 'L') => line,
                        _ => return None,
                    }
                }
                _ => return None,
            };
            types.push(ty);
        }
        if types.is_empty() {
            types.push(line);
        }
        Some(TypeList { types, rest: None })
    }

    fn date_result(&mut self, arguments: &[Expression]) -> Option<TypeId> {
        let Some(format) = arguments.first() else {
            return Some(TypeId::STRING);
        };
        let format = unparenthesized(format);
        if format.kind != ExpressionKind::String {
            return None;
        }
        let text = string_value(self.text(format.span));
        if !text.trim_start_matches('!').starts_with("*t") {
            return Some(TypeId::STRING);
        }
        let mut fields = Vec::new();
        for name in ["year", "month", "day", "hour", "min", "sec", "wday", "yday"] {
            fields.push((name.to_string(), TypeId::INTEGER));
        }
        fields.push(("isdst".to_string(), TypeId::BOOLEAN));
        Some(self.types.table(TableType {
            fields,
            indexer: None,
        }))
    }

    // `<T>(list: {T}, position: integer, value: T) -> ()`.
    fn insert_at(&mut self) -> TypeId {
        if let Some(ty) = self.insert_at {
            return ty;
        }
        let item = self.types.parameter("T".to_string());
        let list = self.types.table(TableType {
            fields: Vec::new(),
            indexer: Some((TypeId::INTEGER, item)),
        });
        let ty = self.types.function(FunctionType {
            generics: vec![item],
            parameters: TypeList {
                types: vec![list, TypeId::INTEGER, item],
                rest: None,
            },
            results: TypeList::default(),
        });
        self.insert_at = Some(ty);
        ty
    }
}
