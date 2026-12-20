//! Types written in the source.

use typelua_syntax::Span;
use typelua_syntax::ast::{
    Block, FunctionType as FunctionTypeExpression, Generics, ResultTypes, StatementKind,
    TypeExpression, TypeExpressionKind,
};

use super::Checker;
use crate::error::CheckErrorKind;
use crate::relations::is_assignable;
use crate::scope::TypeName;
use crate::types::{AliasId, FunctionType, TableType, TypeData, TypeId, TypeList};

const BUILT_IN: &[(&str, TypeId)] = &[
    ("any", TypeId::ANY),
    ("unknown", TypeId::UNKNOWN),
    ("never", TypeId::NEVER),
    ("boolean", TypeId::BOOLEAN),
    ("integer", TypeId::INTEGER),
    ("number", TypeId::NUMBER),
    ("string", TypeId::STRING),
];

fn built_in(name: &[u8]) -> Option<TypeId> {
    BUILT_IN
        .iter()
        .find(|(built_in, _)| built_in.as_bytes() == name)
        .map(|&(_, id)| id)
}

fn string_content(text: &[u8]) -> &[u8] {
    let quote = match text.first() {
        Some(b'[') => 2 + text[1..].iter().take_while(|&&byte| byte == b'=').count(),
        _ => 1,
    };
    if text.len() < 2 * quote {
        return &[];
    }
    &text[quote..text.len() - quote]
}

pub(super) fn string_value(text: &[u8]) -> String {
    let content = string_content(text);
    if text.first() == Some(&b'[') {
        // A long string drops a line break right after its opening bracket.
        let content = match content {
            [b'\r', b'\n', rest @ ..] | [b'\n', b'\r', rest @ ..] => rest,
            [b'\n' | b'\r', rest @ ..] => rest,
            _ => content,
        };
        return String::from_utf8_lossy(content).into_owned();
    }

    let mut bytes = Vec::new();
    let mut index = 0;
    while index < content.len() {
        let byte = content[index];
        index += 1;
        if byte != b'\\' {
            bytes.push(byte);
            continue;
        }
        let Some(&escape) = content.get(index) else {
            break;
        };
        index += 1;
        match escape {
            b'a' => bytes.push(0x07),
            b'b' => bytes.push(0x08),
            b'f' => bytes.push(0x0C),
            b'n' => bytes.push(b'\n'),
            b'r' => bytes.push(b'\r'),
            b't' => bytes.push(b'\t'),
            b'v' => bytes.push(0x0B),
            b'z' => {
                while content.get(index).is_some_and(u8::is_ascii_whitespace) {
                    index += 1;
                }
            }
            b'x' => {
                let digits = content.get(index..index + 2).unwrap_or_default();
                index += digits.len();
                bytes.push(number(digits, 16) as u8);
            }
            b'0'..=b'9' => {
                let start = index - 1;
                while index < start + 3 && content.get(index).is_some_and(u8::is_ascii_digit) {
                    index += 1;
                }
                bytes.push(number(&content[start..index], 10) as u8);
            }
            b'u' => {
                let rest = &content[index..];
                let end = rest.iter().position(|&byte| byte == b'}').unwrap_or(0);
                let code = number(rest.get(1..end).unwrap_or_default(), 16);
                index += end + 1;
                if let Some(character) = char::from_u32(code) {
                    let mut buffer = [0; 4];
                    bytes.extend(character.encode_utf8(&mut buffer).bytes());
                }
            }
            // A backslash, a quote or a line break stands for itself.
            other => bytes.push(other),
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

fn number(digits: &[u8], radix: u32) -> u32 {
    let mut value: u32 = 0;
    for &digit in digits {
        let digit = char::from(digit).to_digit(radix).unwrap_or(0);
        value = value.wrapping_mul(radix).wrapping_add(digit);
    }
    value
}

impl<'a> Checker<'a> {
    // An alias can be used above its line.
    pub(super) fn declare_aliases(&mut self, block: &Block) {
        let mut declared = Vec::new();
        for statement in &block.statements {
            let StatementKind::TypeAlias {
                name,
                generics,
                value,
                is_exported,
            } = &statement.kind
            else {
                continue;
            };
            let text = self.text(name.span);
            if built_in(text).is_some() {
                self.error(CheckErrorKind::BuiltInType(self.name(name.span)), name.span);
                continue;
            }
            if self.scopes.is_type_in_block(text) {
                self.error(
                    CheckErrorKind::DuplicateType(self.name(name.span)),
                    name.span,
                );
                continue;
            }
            let parameters = self.fresh_parameters(generics);
            let alias = self.types.add_alias(self.name(name.span), parameters);
            self.scopes.declare_type(text, TypeName::Alias(alias));
            declared.push((alias, generics, value, name.span));
            if !is_exported {
                continue;
            }
            if self.scopes.is_file_level() {
                self.exports.push((self.name(name.span), alias));
            } else {
                // The word `export`.
                let start = statement.span.start;
                self.error(CheckErrorKind::NestedExport, Span::new(start, start + 6));
            }
        }

        for &(alias, generics, value, _) in &declared {
            self.scopes.push();
            let parameters = self.types.alias(alias).parameters.clone();
            self.declare_parameters(generics, &parameters);
            self.resolve_constraints(generics, &parameters);
            let value = self.resolve(value);
            self.scopes.pop();
            self.types.set_alias_value(alias, value);
        }

        for &(alias, _, _, span) in &declared {
            if self.is_circular(alias) {
                self.error(CheckErrorKind::CircularType(self.name(span)), span);
                self.types.set_alias_value(alias, TypeId::ERROR);
            }
        }
    }

    // `type A = B` with `type B = A`, or `type A = A?`.
    fn is_circular(&self, alias: AliasId) -> bool {
        let mut pending = vec![self.types.alias(alias).value];
        let mut seen = Vec::new();
        while let Some(id) = pending.pop() {
            match self.types.get(id) {
                TypeData::Named { alias: inner, .. } => {
                    if *inner == alias {
                        return true;
                    }
                    if !seen.contains(inner) {
                        seen.push(*inner);
                        pending.push(self.types.alias(*inner).value);
                    }
                }
                TypeData::Union(members) => pending.extend(members),
                _ => {}
            }
        }
        false
    }

    pub(super) fn fresh_parameters(&mut self, generics: &Option<Generics>) -> Vec<TypeId> {
        let Some(generics) = generics else {
            return Vec::new();
        };
        let mut parameters = Vec::new();
        for parameter in &generics.parameters {
            let name = self.name(parameter.name.span);
            parameters.push(self.types.parameter(name));
        }
        parameters
    }

    pub(super) fn declare_parameters(&mut self, generics: &Option<Generics>, ids: &[TypeId]) {
        let Some(generics) = generics else {
            return;
        };
        for (parameter, &id) in generics.parameters.iter().zip(ids) {
            let name = self.text(parameter.name.span);
            self.scopes.declare_type(name, TypeName::Parameter(id));
        }
    }

    pub(super) fn resolve(&mut self, expression: &TypeExpression) -> TypeId {
        match &expression.kind {
            TypeExpressionKind::Nil => TypeId::NIL,
            TypeExpressionKind::True => TypeId::TRUE,
            TypeExpressionKind::False => TypeId::FALSE,
            TypeExpressionKind::String => {
                self.types.literal(string_value(self.text(expression.span)))
            }
            TypeExpressionKind::Name { path, arguments } => {
                let arguments: Vec<TypeId> = arguments
                    .iter()
                    .map(|argument| self.resolve(argument))
                    .collect();
                if path.len() > 1 {
                    return self.module_type(path, arguments, expression.span);
                }
                self.resolve_name(path[0].span, arguments, expression.span)
            }
            TypeExpressionKind::Optional(inner) => {
                let inner = self.resolve(inner);
                self.types.optional(inner)
            }
            TypeExpressionKind::Union(members) => {
                let members: Vec<TypeId> =
                    members.iter().map(|member| self.resolve(member)).collect();
                self.types.union(&members)
            }
            TypeExpressionKind::Array(element) => {
                let element = self.resolve(element);
                self.types.table(TableType {
                    fields: Vec::new(),
                    indexer: Some((TypeId::INTEGER, element)),
                })
            }
            TypeExpressionKind::Table { fields, indexer } => {
                let mut resolved: Vec<(String, TypeId)> = Vec::new();
                for field in fields {
                    let name = self.name(field.name.span);
                    let value = self.resolve(&field.value);
                    if resolved.iter().any(|(existing, _)| *existing == name) {
                        self.error(CheckErrorKind::DuplicateField(name), field.name.span);
                        continue;
                    }
                    resolved.push((name, value));
                }
                let indexer = indexer
                    .as_ref()
                    .map(|indexer| (self.resolve(&indexer.key), self.resolve(&indexer.value)));
                self.types.table(TableType {
                    fields: resolved,
                    indexer,
                })
            }
            TypeExpressionKind::Function(function) => self.resolve_function(function),
            TypeExpressionKind::Parenthesized(inner) => self.resolve(inner),
            TypeExpressionKind::Error => TypeId::ERROR,
        }
    }

    fn resolve_name(&mut self, name: Span, arguments: Vec<TypeId>, whole: Span) -> TypeId {
        let text = self.text(name);
        let id = match self.scopes.type_name(text) {
            Some(TypeName::Alias(alias)) => return self.alias_type(alias, arguments, whole),
            Some(TypeName::Parameter(id)) => id,
            None => match built_in(text) {
                Some(id) => id,
                None => {
                    self.error(CheckErrorKind::UnknownType(self.name(name)), name);
                    return TypeId::ERROR;
                }
            },
        };
        if !arguments.is_empty() {
            let kind = CheckErrorKind::TypeArguments {
                name: self.name(name),
                expected: 0,
                found: arguments.len(),
            };
            self.error(kind, whole);
            return TypeId::ERROR;
        }
        id
    }

    pub(super) fn alias_type(
        &mut self,
        alias: AliasId,
        arguments: Vec<TypeId>,
        whole: Span,
    ) -> TypeId {
        let parameters = self.types.alias(alias).parameters.clone();
        if arguments.len() != parameters.len() {
            let kind = CheckErrorKind::TypeArguments {
                name: self.types.alias(alias).name.clone(),
                expected: parameters.len(),
                found: arguments.len(),
            };
            self.error(kind, whole);
            return TypeId::ERROR;
        }
        for (parameter, &argument) in parameters.into_iter().zip(&arguments) {
            if let Some(constraint) = self.types.constraint(parameter)
                && !is_assignable(self.types, argument, constraint)
            {
                self.mismatch(whole, constraint, argument, None);
            }
        }
        self.types.named(alias, arguments)
    }

    fn resolve_function(&mut self, function: &FunctionTypeExpression) -> TypeId {
        self.scopes.push();
        let generics = self.fresh_parameters(&function.generics);
        self.declare_parameters(&function.generics, &generics);
        self.resolve_constraints(&function.generics, &generics);
        let parameters = TypeList {
            types: function
                .parameters
                .iter()
                .map(|parameter| self.resolve(&parameter.value))
                .collect(),
            rest: function.vararg.as_ref().map(|rest| self.resolve(rest)),
        };
        let results = self.resolve_results(&function.results);
        self.scopes.pop();
        self.types.function(FunctionType {
            generics,
            parameters,
            results,
        })
    }

    pub(super) fn resolve_results(&mut self, results: &ResultTypes) -> TypeList {
        TypeList {
            types: results
                .types
                .iter()
                .map(|result| self.resolve(result))
                .collect(),
            rest: results.vararg.as_ref().map(|rest| self.resolve(rest)),
        }
    }
}
