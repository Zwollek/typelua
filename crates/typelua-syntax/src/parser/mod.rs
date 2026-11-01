//! Parser for TypeLua.

mod error;
mod types;

pub use error::{ParseError, ParseErrorKind};

use crate::ast::{
    Attribute, AttributedName, BinaryOperator, Block, Chunk, Expression, ExpressionKind,
    FunctionBody, FunctionName, IfBranch, Name, Parameter, Statement, StatementKind, TableField,
    TableFieldKind, TypeAnnotation, UnaryOperator, Vararg,
};
use crate::{Span, Token, TokenKind};

/// Deepest nesting accepted, the same limit as Lua.
const MAX_DEPTH: usize = 200;

/// Binding power of unary operators, between `*` and `^` in `binding_power`.
const UNARY_POWER: u8 = 21;

/// The result of parsing a whole source.
#[derive(Debug)]
pub struct ParseResult {
    pub chunk: Chunk,
    pub errors: Vec<ParseError>,
}

/// Parser
struct Parser<'a> {
    tokens: &'a [Token],
    source: &'a [u8],
    position: usize,
    prev_end: usize,
    // The rest of a `>>` or `>=` whose first `>` closed a list of types.
    split: Option<Token>,
    loop_depth: usize,
    in_vararg_function: bool,
    in_cast: bool,
    depth: usize,
    errors: Vec<ParseError>,
}

impl<'a> Parser<'a> {
    // Cursor
    fn peek(&self) -> Token {
        self.nth(0)
    }

    fn nth(&self, offset: usize) -> Token {
        if let (0, Some(token)) = (offset, self.split) {
            return token;
        }
        let index = (self.position + offset).min(self.tokens.len() - 1);
        self.tokens[index]
    }

    fn at(&self, kind: TokenKind) -> bool {
        self.peek().kind == kind
    }

    fn advance(&mut self) -> Token {
        let token = self.peek();
        if token.kind != TokenKind::Eof {
            self.position += 1;
            self.split = None;
            self.prev_end = token.span.end;
        }
        token
    }

    fn eat(&mut self, kind: TokenKind) -> bool {
        if self.at(kind) {
            self.advance();
            true
        } else {
            false
        }
    }

    fn expect(&mut self, kind: TokenKind) -> bool {
        if self.eat(kind) {
            return true;
        }
        self.error(ParseErrorKind::ExpectedToken(kind), self.peek().span);
        false
    }

    fn text(&self, span: Span) -> &'a [u8] {
        &self.source[span.start..span.end]
    }

    fn span_from(&self, start: usize) -> Span {
        Span::new(start, self.prev_end.max(start))
    }

    // Errors
    fn error(&mut self, kind: ParseErrorKind, span: Span) {
        if let Some(last) = self.errors.last() {
            // Only the first error at a place is useful.
            if last.span.start == span.start || last.kind == ParseErrorKind::TooDeeplyNested {
                return;
            }
        }
        self.errors.push(ParseError::new(kind, span));
    }

    // Blocks
    fn parse_chunk(&mut self) -> Chunk {
        let mut block = self.parse_block();
        // A stray `end` or `until`.
        while !self.at(TokenKind::Eof) {
            let token = self.advance();
            self.error(ParseErrorKind::UnexpectedToken, token.span);
            block.statements.extend(self.parse_block().statements);
        }
        block.span = self.span_from(block.span.start);
        Chunk { block }
    }

    fn parse_block(&mut self) -> Block {
        let start = self.peek().span.start;
        let mut statements = Vec::new();
        if !self.enter_nested() {
            return Block {
                statements,
                span: Span::new(start, start),
            };
        }

        // One error for a run of bad tokens.
        let mut skipping = false;
        while !self.at_block_end() {
            match self.peek().kind {
                TokenKind::Return => {
                    statements.push(self.parse_return());
                    // `return` must be last.
                    if !self.at_block_end() {
                        self.error(ParseErrorKind::UnexpectedToken, self.peek().span);
                    }
                }
                // The lexer already reported `Error`.
                TokenKind::Semicolon | TokenKind::Error => {
                    self.advance();
                }
                _ => match self.parse_statement() {
                    Some(statement) => statements.push(statement),
                    None => {
                        let token = self.advance();
                        if !skipping {
                            self.error(ParseErrorKind::UnexpectedToken, token.span);
                        }
                        skipping = true;
                        continue;
                    }
                },
            }
            skipping = false;
        }

        self.depth -= 1;
        Block {
            statements,
            span: self.span_from(start),
        }
    }

    fn enter_nested(&mut self) -> bool {
        if self.depth == MAX_DEPTH {
            self.error(ParseErrorKind::TooDeeplyNested, self.peek().span);
            while !self.at(TokenKind::Eof) {
                self.advance();
            }
            return false;
        }
        self.depth += 1;
        true
    }

    fn at_block_end(&self) -> bool {
        matches!(
            self.peek().kind,
            TokenKind::Eof
                | TokenKind::End
                | TokenKind::Else
                | TokenKind::ElseIf
                | TokenKind::Until
        )
    }

    // Statements
    fn parse_statement(&mut self) -> Option<Statement> {
        let start = self.peek().span.start;
        let kind = match self.peek().kind {
            TokenKind::Local => return Some(self.parse_local()),
            TokenKind::Identifier if self.at_global_declaration() => {
                return Some(self.parse_global());
            }
            TokenKind::Identifier if self.at_type_alias() => {
                return Some(self.parse_type_alias());
            }
            TokenKind::Identifier | TokenKind::LeftParen => {
                return Some(self.parse_assignment_or_call());
            }
            TokenKind::Do => {
                self.advance();
                let body = self.parse_block();
                self.expect(TokenKind::End);
                StatementKind::Do { body }
            }
            TokenKind::While => {
                self.advance();
                let condition = self.parse_expression();
                self.expect(TokenKind::Do);
                let body = self.parse_loop_body();
                self.expect(TokenKind::End);
                StatementKind::While { condition, body }
            }
            TokenKind::Repeat => {
                self.advance();
                let body = self.parse_loop_body();
                self.expect(TokenKind::Until);
                let condition = self.parse_expression();
                StatementKind::Repeat { body, condition }
            }
            TokenKind::If => self.parse_if(),
            TokenKind::For => self.parse_for(),
            TokenKind::Function => self.parse_function_statement(),
            TokenKind::Break => {
                let token = self.advance();
                if self.loop_depth == 0 {
                    self.error(ParseErrorKind::BreakOutsideLoop, token.span);
                }
                StatementKind::Break
            }
            TokenKind::Goto => {
                self.advance();
                StatementKind::Goto {
                    label: self.parse_name(),
                }
            }
            TokenKind::DoubleColon => {
                self.advance();
                let name = self.parse_name();
                self.expect(TokenKind::DoubleColon);
                StatementKind::Label { name }
            }
            _ => return None,
        };
        Some(Statement::new(kind, self.span_from(start)))
    }

    fn parse_local(&mut self) -> Statement {
        let start = self.advance().span.start; // `local`

        if self.eat(TokenKind::Function) {
            let name = self.parse_name();
            let body = self.parse_function_body();
            return Statement::new(
                StatementKind::LocalFunction { name, body },
                self.span_from(start),
            );
        }

        let prefix = self.parse_attribute();
        let variables = self.parse_attributed_names(prefix);
        let mut has_close = false;
        for variable in &variables {
            if variable.attribute == Some(Attribute::Close) {
                if has_close {
                    self.error(ParseErrorKind::MultipleCloseVariables, variable.name.span);
                }
                has_close = true;
            }
        }

        let mut values = Vec::new();
        if self.eat(TokenKind::Equal) {
            values = self.parse_expression_list();
        }

        Statement::new(
            StatementKind::Local { variables, values },
            self.span_from(start),
        )
    }

    fn at_global_declaration(&self) -> bool {
        // Elsewhere `global` is a name, like in `global = 1`.
        self.text(self.peek().span) == b"global"
            && matches!(
                self.nth(1).kind,
                TokenKind::Identifier | TokenKind::Less | TokenKind::Star | TokenKind::Function
            )
    }

    fn parse_global(&mut self) -> Statement {
        let start = self.advance().span.start; // `global`

        if self.eat(TokenKind::Function) {
            let name = self.parse_name();
            let body = self.parse_function_body();
            return Statement::new(
                StatementKind::GlobalFunction { name, body },
                self.span_from(start),
            );
        }

        let prefix = self.parse_attribute();
        let kind = if self.at(TokenKind::Star) {
            let star = self.advance();
            if prefix == Some(Attribute::Close) {
                self.error(ParseErrorKind::CloseGlobal, star.span);
            }
            StatementKind::GlobalAll { attribute: prefix }
        } else {
            let variables = self.parse_attributed_names(prefix);
            for variable in &variables {
                if variable.attribute == Some(Attribute::Close) {
                    self.error(ParseErrorKind::CloseGlobal, variable.name.span);
                }
            }
            let mut values = Vec::new();
            if self.eat(TokenKind::Equal) {
                values = self.parse_expression_list();
            }
            StatementKind::Global { variables, values }
        };

        Statement::new(kind, self.span_from(start))
    }

    fn at_type_alias(&self) -> bool {
        // Elsewhere `type` and `export` are names, like in `type(x)`.
        let offset = usize::from(self.text(self.peek().span) == b"export");
        let keyword = self.nth(offset);
        keyword.kind == TokenKind::Identifier
            && self.text(keyword.span) == b"type"
            && self.nth(offset + 1).kind == TokenKind::Identifier
    }

    fn parse_type_alias(&mut self) -> Statement {
        let first = self.advance();
        let is_exported = self.text(first.span) == b"export";
        if is_exported {
            self.advance(); // `type`
        }
        let name = self.parse_name();
        let generics = self.parse_generics();
        self.expect(TokenKind::Equal);
        let value = self.parse_type();

        Statement::new(
            StatementKind::TypeAlias {
                name,
                generics,
                value,
                is_exported,
            },
            self.span_from(first.span.start),
        )
    }

    fn parse_attributed_names(&mut self, prefix: Option<Attribute>) -> Vec<AttributedName> {
        let mut names = Vec::new();
        loop {
            let name = self.parse_name();
            let attribute = self.parse_attribute().or(prefix);
            let annotation = self.parse_annotation();
            names.push(AttributedName {
                name,
                attribute,
                annotation,
            });
            if !self.eat(TokenKind::Comma) {
                break;
            }
        }
        names
    }

    fn parse_attribute(&mut self) -> Option<Attribute> {
        if !self.eat(TokenKind::Less) {
            return None;
        }
        let name = self.parse_name();
        self.expect(TokenKind::Greater);
        match self.text(name.span) {
            b"const" => Some(Attribute::Const),
            b"close" => Some(Attribute::Close),
            // The missing name is already reported.
            b"" => None,
            _ => {
                self.error(ParseErrorKind::UnknownAttribute, name.span);
                None
            }
        }
    }

    fn parse_assignment_or_call(&mut self) -> Statement {
        let start = self.peek().span.start;
        let first = self.parse_suffixed();

        if !self.at(TokenKind::Comma) && !self.at(TokenKind::Equal) {
            if matches!(
                first.kind,
                ExpressionKind::Call { .. } | ExpressionKind::MethodCall { .. }
            ) {
                return Statement::new(StatementKind::Call(first), self.span_from(start));
            }
            self.error(ParseErrorKind::ExpectedAssignmentOrCall, first.span);
            return Statement::new(StatementKind::Error, self.span_from(start));
        }

        let mut targets = vec![first];
        while self.eat(TokenKind::Comma) {
            targets.push(self.parse_suffixed());
        }
        for target in &targets {
            if !matches!(
                target.kind,
                ExpressionKind::Name
                    | ExpressionKind::Field { .. }
                    | ExpressionKind::Index { .. }
                    | ExpressionKind::Error
            ) {
                self.error(ParseErrorKind::InvalidAssignmentTarget, target.span);
            }
        }
        self.expect(TokenKind::Equal);
        let values = self.parse_expression_list();

        Statement::new(
            StatementKind::Assign { targets, values },
            self.span_from(start),
        )
    }

    fn parse_return(&mut self) -> Statement {
        let start = self.advance().span.start;
        let mut values = Vec::new();

        if self.at_expression_start() {
            values = self.parse_expression_list();
        }
        self.eat(TokenKind::Semicolon);

        Statement::new(StatementKind::Return { values }, self.span_from(start))
    }

    fn parse_loop_body(&mut self) -> Block {
        self.loop_depth += 1;
        let body = self.parse_block();
        self.loop_depth -= 1;
        body
    }

    fn parse_if(&mut self) -> StatementKind {
        self.advance();
        let mut branches = vec![self.parse_if_branch()];
        while self.eat(TokenKind::ElseIf) {
            branches.push(self.parse_if_branch());
        }
        let else_body = if self.eat(TokenKind::Else) {
            Some(self.parse_block())
        } else {
            None
        };
        self.expect(TokenKind::End);
        StatementKind::If {
            branches,
            else_body,
        }
    }

    fn parse_if_branch(&mut self) -> IfBranch {
        let condition = self.parse_expression();
        self.expect(TokenKind::Then);
        let body = self.parse_block();
        IfBranch { condition, body }
    }

    fn parse_for(&mut self) -> StatementKind {
        self.advance();
        let first = self.parse_name();

        let kind = if self.eat(TokenKind::Equal) {
            let start = self.parse_expression();
            self.expect(TokenKind::Comma);
            let limit = self.parse_expression();
            let step = if self.eat(TokenKind::Comma) {
                Some(self.parse_expression())
            } else {
                None
            };
            self.expect(TokenKind::Do);
            StatementKind::NumericFor {
                variable: first,
                start,
                limit,
                step,
                body: self.parse_loop_body(),
            }
        } else {
            let mut variables = vec![first];
            while self.eat(TokenKind::Comma) {
                variables.push(self.parse_name());
            }
            self.expect(TokenKind::In);
            let values = self.parse_expression_list();
            self.expect(TokenKind::Do);
            StatementKind::GenericFor {
                variables,
                values,
                body: self.parse_loop_body(),
            }
        };
        self.expect(TokenKind::End);
        kind
    }

    fn parse_function_statement(&mut self) -> StatementKind {
        self.advance();
        let mut path = vec![self.parse_name()];
        while self.eat(TokenKind::Dot) {
            path.push(self.parse_name());
        }
        let method = if self.eat(TokenKind::Colon) {
            Some(self.parse_name())
        } else {
            None
        };
        StatementKind::Function {
            name: FunctionName { path, method },
            body: self.parse_function_body(),
        }
    }

    fn parse_function_body(&mut self) -> FunctionBody {
        let generics = self.parse_generics();
        let mut parameters = Vec::new();
        let mut vararg = None;
        self.expect(TokenKind::LeftParen);
        if !self.at(TokenKind::RightParen) {
            loop {
                if self.at(TokenKind::DotDotDot) {
                    let span = self.advance().span;
                    let name = if self.at(TokenKind::Identifier) {
                        Some(self.parse_name())
                    } else {
                        None
                    };
                    let annotation = self.parse_annotation();
                    vararg = Some(Vararg {
                        span,
                        name,
                        annotation,
                    });
                    break;
                }
                let name = self.parse_name();
                let annotation = self.parse_annotation();
                parameters.push(Parameter { name, annotation });
                if !self.eat(TokenKind::Comma) {
                    break;
                }
            }
        }
        if !self.expect(TokenKind::RightParen) {
            // A broken list like `(..., a)`.
            while matches!(
                self.peek().kind,
                TokenKind::Identifier | TokenKind::Comma | TokenKind::DotDotDot
            ) {
                self.advance();
            }
            self.eat(TokenKind::RightParen);
        }
        let results = self.parse_result_annotation();

        let outer_loop_depth = std::mem::replace(&mut self.loop_depth, 0);
        let outer_vararg = std::mem::replace(&mut self.in_vararg_function, vararg.is_some());
        let body = self.parse_block();
        self.loop_depth = outer_loop_depth;
        self.in_vararg_function = outer_vararg;

        self.expect(TokenKind::End);
        FunctionBody {
            generics,
            parameters,
            vararg,
            results,
            body,
        }
    }

    // Expressions
    fn at_expression_start(&self) -> bool {
        let kind = self.peek().kind;
        literal(kind).is_some()
            || unary_operator(kind).is_some()
            || matches!(
                kind,
                TokenKind::Integer
                    | TokenKind::Float
                    | TokenKind::String
                    | TokenKind::Identifier
                    | TokenKind::LeftParen
                    | TokenKind::LeftBrace
                    | TokenKind::Function
                    | TokenKind::Error
            )
    }

    fn parse_expression(&mut self) -> Expression {
        self.parse_binary(0)
    }

    fn parse_expression_list(&mut self) -> Vec<Expression> {
        let mut expressions = vec![self.parse_expression()];
        while self.eat(TokenKind::Comma) {
            expressions.push(self.parse_expression());
        }
        expressions
    }

    fn parse_binary(&mut self, min_power: u8) -> Expression {
        let start = self.peek().span.start;
        if !self.enter_nested() {
            return Expression::new(ExpressionKind::Error, Span::new(start, start));
        }

        let mut left = if let Some(operator) = unary_operator(self.peek().kind) {
            self.advance();
            let operand = Box::new(self.parse_binary(UNARY_POWER));
            Expression::new(
                ExpressionKind::Unary { operator, operand },
                self.span_from(start),
            )
        } else {
            let operand = self.parse_operand();
            self.parse_casts(operand, start)
        };

        while let Some(operator) = binary_operator(self.peek().kind) {
            let (left_power, right_power) = binding_power(operator);
            if left_power < min_power {
                break;
            }
            self.advance();
            let right = Box::new(self.parse_binary(right_power));
            left = Expression::new(
                ExpressionKind::Binary {
                    operator,
                    left: Box::new(left),
                    right,
                },
                self.span_from(start),
            );
        }

        self.depth -= 1;
        left
    }

    fn parse_casts(&mut self, mut value: Expression, start: usize) -> Expression {
        while self.at_cast() {
            let as_start = self.advance().span.start;
            let outer = std::mem::replace(&mut self.in_cast, true);
            let target = self.parse_type();
            self.in_cast = outer;
            let target = Box::new(TypeAnnotation {
                value: target,
                span: self.span_from(as_start),
            });
            value = Expression::new(
                ExpressionKind::Cast {
                    value: Box::new(value),
                    target,
                },
                self.span_from(start),
            );
        }
        value
    }

    fn at_cast(&self) -> bool {
        let token = self.peek();
        if token.kind != TokenKind::Identifier || self.text(token.span) != b"as" {
            return false;
        }
        // On the next line `as` is a name, like in `as = 1`.
        let gap = &self.source[self.prev_end..token.span.start];
        !gap.contains(&b'\n') && !gap.contains(&b'\r')
    }

    fn parse_operand(&mut self) -> Expression {
        let token = self.peek();
        if let Some(kind) = literal(token.kind) {
            self.advance();
            if kind == ExpressionKind::Vararg && !self.in_vararg_function {
                self.error(ParseErrorKind::VarargOutsideVarargFunction, token.span);
            }
            return Expression::new(kind, token.span);
        }
        match token.kind {
            TokenKind::Integer | TokenKind::Float => {
                self.advance();
                Expression::new(ExpressionKind::Number, token.span)
            }
            TokenKind::String => self.parse_string(),
            TokenKind::LeftBrace => self.parse_table(),
            TokenKind::Function => {
                self.advance();
                let body = self.parse_function_body();
                Expression::new(
                    ExpressionKind::Function(Box::new(body)),
                    self.span_from(token.span.start),
                )
            }
            _ => self.parse_suffixed(),
        }
    }

    fn parse_table(&mut self) -> Expression {
        let start = self.advance().span.start;
        let mut fields = Vec::new();

        while self.at_expression_start() || self.at(TokenKind::LeftBracket) {
            fields.push(self.parse_table_field());
            if !self.eat(TokenKind::Comma) && !self.eat(TokenKind::Semicolon) {
                break;
            }
        }
        self.expect(TokenKind::RightBrace);

        Expression::new(ExpressionKind::Table { fields }, self.span_from(start))
    }

    fn parse_table_field(&mut self) -> TableField {
        let start = self.peek().span.start;

        let kind = if self.eat(TokenKind::LeftBracket) {
            let key = self.parse_expression();
            self.expect(TokenKind::RightBracket);
            self.expect(TokenKind::Equal);
            let value = self.parse_expression();
            TableFieldKind::Keyed { key, value }
        } else if self.at(TokenKind::Identifier) && self.nth(1).kind == TokenKind::Equal {
            let name = self.parse_name();
            self.advance(); // `=`
            let value = self.parse_expression();
            TableFieldKind::Named { name, value }
        } else {
            TableFieldKind::Positional(self.parse_expression())
        };

        TableField {
            kind,
            span: self.span_from(start),
        }
    }

    fn parse_suffixed(&mut self) -> Expression {
        let start = self.peek().span.start;
        let mut expression = self.parse_primary();

        loop {
            let kind = match self.peek().kind {
                TokenKind::Dot => {
                    self.advance();
                    ExpressionKind::Field {
                        object: Box::new(expression),
                        name: self.parse_name(),
                    }
                }
                TokenKind::LeftBracket => {
                    self.advance();
                    let key = Box::new(self.parse_expression());
                    self.expect(TokenKind::RightBracket);
                    ExpressionKind::Index {
                        object: Box::new(expression),
                        key,
                    }
                }
                TokenKind::Colon => {
                    self.advance();
                    ExpressionKind::MethodCall {
                        object: Box::new(expression),
                        method: self.parse_name(),
                        arguments: self.parse_arguments(),
                    }
                }
                TokenKind::LeftParen | TokenKind::String | TokenKind::LeftBrace => {
                    ExpressionKind::Call {
                        callee: Box::new(expression),
                        arguments: self.parse_arguments(),
                    }
                }
                _ => return expression,
            };
            expression = Expression::new(kind, self.span_from(start));
        }
    }

    fn parse_primary(&mut self) -> Expression {
        let token = self.peek();
        match token.kind {
            TokenKind::Identifier => {
                self.advance();
                Expression::new(ExpressionKind::Name, token.span)
            }
            TokenKind::LeftParen => {
                self.advance();
                let inner = self.parse_expression();
                self.expect(TokenKind::RightParen);
                Expression::new(
                    ExpressionKind::Parenthesized(Box::new(inner)),
                    self.span_from(token.span.start),
                )
            }
            TokenKind::Error => {
                self.advance();
                Expression::new(ExpressionKind::Error, token.span)
            }
            _ => {
                self.error(ParseErrorKind::ExpectedExpression, token.span);
                let at = token.span.start;
                Expression::new(ExpressionKind::Error, Span::new(at, at))
            }
        }
    }

    fn parse_arguments(&mut self) -> Vec<Expression> {
        let token = self.peek();
        match token.kind {
            TokenKind::LeftParen => {
                self.advance();
                let mut arguments = Vec::new();
                if self.at_expression_start() {
                    arguments = self.parse_expression_list();
                }
                self.expect(TokenKind::RightParen);
                arguments
            }
            TokenKind::String => vec![self.parse_string()],
            TokenKind::LeftBrace => vec![self.parse_table()],
            _ => {
                self.error(ParseErrorKind::ExpectedArguments, token.span);
                Vec::new()
            }
        }
    }

    fn parse_string(&mut self) -> Expression {
        let token = self.advance();
        Expression::new(ExpressionKind::String, token.span)
    }

    // Names
    fn parse_name(&mut self) -> Name {
        let token = self.peek();
        match token.kind {
            TokenKind::Identifier | TokenKind::Error => {
                self.advance();
                Name { span: token.span }
            }
            _ => {
                self.error(ParseErrorKind::ExpectedName, token.span);
                let at = token.span.start;
                Name {
                    span: Span::new(at, at),
                }
            }
        }
    }
}

// Operators
fn literal(kind: TokenKind) -> Option<ExpressionKind> {
    let expression = match kind {
        TokenKind::Nil => ExpressionKind::Nil,
        TokenKind::True => ExpressionKind::True,
        TokenKind::False => ExpressionKind::False,
        TokenKind::DotDotDot => ExpressionKind::Vararg,
        _ => return None,
    };
    Some(expression)
}

fn unary_operator(kind: TokenKind) -> Option<UnaryOperator> {
    let operator = match kind {
        TokenKind::Minus => UnaryOperator::Negate,
        TokenKind::Not => UnaryOperator::Not,
        TokenKind::Hash => UnaryOperator::Length,
        TokenKind::Tilde => UnaryOperator::BitwiseNot,
        _ => return None,
    };
    Some(operator)
}

fn binary_operator(kind: TokenKind) -> Option<BinaryOperator> {
    let operator = match kind {
        TokenKind::Plus => BinaryOperator::Add,
        TokenKind::Minus => BinaryOperator::Subtract,
        TokenKind::Star => BinaryOperator::Multiply,
        TokenKind::Slash => BinaryOperator::Divide,
        TokenKind::FloorDiv => BinaryOperator::FloorDivide,
        TokenKind::Percent => BinaryOperator::Modulo,
        TokenKind::Caret => BinaryOperator::Power,
        TokenKind::DotDot => BinaryOperator::Concat,
        TokenKind::EqualEqual => BinaryOperator::Equal,
        TokenKind::NotEqual => BinaryOperator::NotEqual,
        TokenKind::Less => BinaryOperator::Less,
        TokenKind::LessEqual => BinaryOperator::LessEqual,
        TokenKind::Greater => BinaryOperator::Greater,
        TokenKind::GreaterEqual => BinaryOperator::GreaterEqual,
        TokenKind::And => BinaryOperator::And,
        TokenKind::Or => BinaryOperator::Or,
        TokenKind::Ampersand => BinaryOperator::BitwiseAnd,
        TokenKind::Pipe => BinaryOperator::BitwiseOr,
        TokenKind::Tilde => BinaryOperator::BitwiseXor,
        TokenKind::ShiftLeft => BinaryOperator::ShiftLeft,
        TokenKind::ShiftRight => BinaryOperator::ShiftRight,
        _ => return None,
    };
    Some(operator)
}

fn binding_power(operator: BinaryOperator) -> (u8, u8) {
    use BinaryOperator::*;
    match operator {
        Or => (1, 2),
        And => (3, 4),
        Equal | NotEqual | Less | LessEqual | Greater | GreaterEqual => (5, 6),
        BitwiseOr => (7, 8),
        BitwiseXor => (9, 10),
        BitwiseAnd => (11, 12),
        ShiftLeft | ShiftRight => (13, 14),
        // Right-associative: left > right.
        Concat => (16, 15),
        Add | Subtract => (17, 18),
        Multiply | Divide | FloorDivide | Modulo => (19, 20),
        Power => (24, 23),
    }
}

/// Parses tokens from [`lex`](crate::lex) into a [`Chunk`].
pub fn parse<S: AsRef<[u8]> + ?Sized>(tokens: &[Token], source: &S) -> ParseResult {
    let mut parser = Parser {
        tokens,
        source: source.as_ref(),
        position: 0,
        prev_end: 0,
        split: None,
        loop_depth: 0,
        in_vararg_function: true,
        in_cast: false,
        depth: 0,
        errors: Vec::new(),
    };
    let chunk = parser.parse_chunk();
    ParseResult {
        chunk,
        errors: parser.errors,
    }
}

#[cfg(test)]
mod tests;
