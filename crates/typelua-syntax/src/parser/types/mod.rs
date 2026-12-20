//! Parser for types.

use super::{ParseErrorKind, Parser};
use crate::ast::{
    FunctionType, FunctionTypeParameter, GenericParameter, Generics, ResultAnnotation, ResultTypes,
    TypeAnnotation, TypeExpression, TypeExpressionKind, TypeField, TypeIndexer,
};
use crate::{Span, Token, TokenKind};

// What stands between `(` and `)`, before it is known what the list is.
struct Group {
    parameters: Vec<FunctionTypeParameter>,
    vararg: Option<TypeExpression>,
}

impl Group {
    // The `T` of `(T)`.
    fn take_single(&mut self) -> Option<TypeExpression> {
        let is_single = self.parameters.len() == 1
            && self.parameters[0].name.is_none()
            && self.vararg.is_none();
        if !is_single {
            return None;
        }
        self.parameters.pop().map(|parameter| parameter.value)
    }
}

// Where the parser returns to when `<` after a type was not a list of types.
struct Checkpoint {
    position: usize,
    prev_end: usize,
    split: Option<Token>,
    depth: usize,
    errors: usize,
}

impl Parser<'_> {
    pub(super) fn parse_annotation(&mut self) -> Option<TypeAnnotation> {
        let start = self.peek().span.start;
        if !self.eat(TokenKind::Colon) {
            return None;
        }
        let value = self.parse_type();
        Some(TypeAnnotation {
            value,
            span: self.span_from(start),
        })
    }

    pub(super) fn parse_result_annotation(&mut self) -> Option<ResultAnnotation> {
        let start = self.peek().span.start;
        if !self.eat(TokenKind::Colon) {
            return None;
        }
        let value = self.parse_results();
        Some(ResultAnnotation {
            value,
            span: self.span_from(start),
        })
    }

    pub(super) fn parse_generics(&mut self) -> Option<Generics> {
        let start = self.peek().span.start;
        if !self.eat(TokenKind::Less) {
            return None;
        }
        let mut parameters = Vec::new();
        loop {
            let name = self.parse_name();
            let constraint = if self.eat(TokenKind::Colon) {
                Some(self.parse_type())
            } else {
                None
            };
            parameters.push(GenericParameter { name, constraint });
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        self.close_angle();
        Some(Generics {
            parameters,
            span: self.span_from(start),
        })
    }

    pub(super) fn parse_type(&mut self) -> TypeExpression {
        let start = self.peek().span.start;
        if !self.enter_nested() {
            return TypeExpression::new(TypeExpressionKind::Error, Span::new(start, start));
        }
        self.eat(TokenKind::Pipe);
        let first = self.parse_primary_type();
        let value = self.parse_type_rest(first, start);
        self.depth -= 1;
        value
    }

    fn parse_type_rest(&mut self, first: TypeExpression, start: usize) -> TypeExpression {
        let first = self.parse_optional_marks(first, start);
        if !self.at(TokenKind::Pipe) {
            return first;
        }
        let mut members = vec![first];
        while self.eat(TokenKind::Pipe) {
            let member_start = self.peek().span.start;
            let member = self.parse_primary_type();
            members.push(self.parse_optional_marks(member, member_start));
        }
        TypeExpression::new(TypeExpressionKind::Union(members), self.span_from(start))
    }

    fn parse_optional_marks(&mut self, mut value: TypeExpression, start: usize) -> TypeExpression {
        while self.eat(TokenKind::Question) {
            value = TypeExpression::new(
                TypeExpressionKind::Optional(Box::new(value)),
                self.span_from(start),
            );
        }
        value
    }

    fn parse_primary_type(&mut self) -> TypeExpression {
        let token = self.peek();
        let start = token.span.start;
        let kind = match token.kind {
            TokenKind::Nil => {
                self.advance();
                TypeExpressionKind::Nil
            }
            TokenKind::True => {
                self.advance();
                TypeExpressionKind::True
            }
            TokenKind::False => {
                self.advance();
                TypeExpressionKind::False
            }
            TokenKind::String => {
                self.advance();
                TypeExpressionKind::String
            }
            TokenKind::Identifier => self.parse_named_type(),
            TokenKind::LeftBrace => self.parse_table_type(),
            TokenKind::Less | TokenKind::LeftParen => return self.parse_function_type_or_group(),
            // The lexer already reported `Error`.
            TokenKind::Error => {
                self.advance();
                TypeExpressionKind::Error
            }
            _ => {
                self.error(ParseErrorKind::ExpectedType, token.span);
                return TypeExpression::new(TypeExpressionKind::Error, Span::new(start, start));
            }
        };
        TypeExpression::new(kind, self.span_from(start))
    }

    fn parse_named_type(&mut self) -> TypeExpressionKind {
        let mut path = vec![self.parse_name()];
        while self.eat(TokenKind::Dot) {
            path.push(self.parse_name());
        }
        let arguments = if self.at(TokenKind::Less) {
            self.parse_type_arguments()
        } else {
            Vec::new()
        };
        TypeExpressionKind::Name { path, arguments }
    }

    fn parse_type_arguments(&mut self) -> Vec<TypeExpression> {
        // In `x as T < y` the `<` is a comparison.
        let checkpoint = self.in_cast.then_some(Checkpoint {
            position: self.position,
            prev_end: self.prev_end,
            split: self.split,
            depth: self.depth,
            errors: self.errors.len(),
        });

        self.advance(); // `<`
        let mut arguments = vec![self.parse_type()];
        while self.eat(TokenKind::Comma) {
            arguments.push(self.parse_type());
        }
        self.close_angle();

        if let Some(checkpoint) = checkpoint
            && self.errors.len() > checkpoint.errors
        {
            self.position = checkpoint.position;
            self.prev_end = checkpoint.prev_end;
            self.split = checkpoint.split;
            self.depth = checkpoint.depth;
            self.errors.truncate(checkpoint.errors);
            return Vec::new();
        }
        arguments
    }

    // Takes one `>`, also from the front of `>>` or `>=`.
    fn close_angle(&mut self) {
        let token = self.peek();
        let rest = match token.kind {
            TokenKind::ShiftRight => TokenKind::Greater,
            TokenKind::GreaterEqual => TokenKind::Equal,
            _ => {
                self.expect(TokenKind::Greater);
                return;
            }
        };
        let middle = token.span.start + 1;
        self.prev_end = middle;
        self.split = Some(Token::new(rest, Span::new(middle, token.span.end)));
    }

    fn parse_table_type(&mut self) -> TypeExpressionKind {
        self.advance(); // `{`
        let at_field = self.at(TokenKind::Identifier) && self.nth(1).kind == TokenKind::Colon;
        if !at_field && !self.at(TokenKind::LeftBracket) && !self.at(TokenKind::RightBrace) {
            let element = self.parse_type();
            self.expect(TokenKind::RightBrace);
            return TypeExpressionKind::Array(Box::new(element));
        }

        let mut fields = Vec::new();
        let mut indexer = None;
        while !self.at(TokenKind::RightBrace) {
            if self.at(TokenKind::LeftBracket) {
                let bracket = self.advance();
                let key = self.parse_type();
                self.expect(TokenKind::RightBracket);
                self.expect(TokenKind::Colon);
                let value = self.parse_type();
                if indexer.is_some() {
                    self.error(ParseErrorKind::MultipleIndexers, bracket.span);
                }
                indexer = Some(Box::new(TypeIndexer { key, value }));
            } else {
                let name = self.parse_name();
                self.expect(TokenKind::Colon);
                let value = self.parse_type();
                fields.push(TypeField { name, value });
            }
            if !self.eat(TokenKind::Comma) && !self.eat(TokenKind::Semicolon) {
                break;
            }
        }
        self.expect(TokenKind::RightBrace);
        TypeExpressionKind::Table { fields, indexer }
    }

    fn parse_function_type_or_group(&mut self) -> TypeExpression {
        let start = self.peek().span.start;
        let generics = self.parse_generics();
        let mut group = self.parse_group();
        if generics.is_none()
            && !self.at(TokenKind::Arrow)
            && let Some(inner) = group.take_single()
        {
            return TypeExpression::new(
                TypeExpressionKind::Parenthesized(Box::new(inner)),
                self.span_from(start),
            );
        }
        self.parse_function_type(generics, group, start)
    }

    fn parse_function_type(
        &mut self,
        generics: Option<Generics>,
        group: Group,
        start: usize,
    ) -> TypeExpression {
        self.expect(TokenKind::Arrow);
        // `() -> () -> ...` nests without passing through `parse_type`.
        let results = if self.enter_nested() {
            let results = self.parse_results();
            self.depth -= 1;
            results
        } else {
            ResultTypes {
                types: Vec::new(),
                vararg: None,
            }
        };
        let function = FunctionType {
            generics,
            parameters: group.parameters,
            vararg: group.vararg,
            results,
        };
        TypeExpression::new(
            TypeExpressionKind::Function(Box::new(function)),
            self.span_from(start),
        )
    }

    fn parse_group(&mut self) -> Group {
        let mut parameters = Vec::new();
        let mut vararg = None;
        self.expect(TokenKind::LeftParen);
        if !self.at(TokenKind::RightParen) {
            loop {
                if self.eat(TokenKind::DotDotDot) {
                    vararg = Some(self.parse_type());
                    break;
                }
                let is_named =
                    self.at(TokenKind::Identifier) && self.nth(1).kind == TokenKind::Colon;
                let name = if is_named {
                    let name = self.parse_name();
                    self.advance(); // `:`
                    Some(name)
                } else {
                    None
                };
                let value = self.parse_type();
                parameters.push(FunctionTypeParameter { name, value });
                if !self.eat(TokenKind::Comma) {
                    break;
                }
            }
        }
        self.expect(TokenKind::RightParen);
        Group { parameters, vararg }
    }

    fn parse_results(&mut self) -> ResultTypes {
        if !self.at(TokenKind::LeftParen) {
            return ResultTypes {
                types: vec![self.parse_type()],
                vararg: None,
            };
        }

        let start = self.peek().span.start;
        let mut group = self.parse_group();
        // `(A) -> B`, `(A)?` and `(A) | B` are one type, not a list.
        let continues = matches!(
            self.peek().kind,
            TokenKind::Arrow | TokenKind::Question | TokenKind::Pipe
        );
        if continues {
            let single = if self.at(TokenKind::Arrow) {
                None
            } else {
                group.take_single()
            };
            let first = match single {
                Some(inner) => TypeExpression::new(
                    TypeExpressionKind::Parenthesized(Box::new(inner)),
                    self.span_from(start),
                ),
                None => self.parse_function_type(None, group, start),
            };
            return ResultTypes {
                types: vec![self.parse_type_rest(first, start)],
                vararg: None,
            };
        }

        let mut types = Vec::new();
        for parameter in group.parameters {
            // Only the parameters of a function type have names.
            if parameter.name.is_some() {
                self.error(
                    ParseErrorKind::ExpectedToken(TokenKind::Arrow),
                    self.peek().span,
                );
            }
            types.push(parameter.value);
        }
        ResultTypes {
            types,
            vararg: group.vararg,
        }
    }
}

#[cfg(test)]
mod tests;
