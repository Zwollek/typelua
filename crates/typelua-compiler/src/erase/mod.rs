//! Removal of types from Typelua source.

use typelua_syntax::ast::{
    Block, Chunk, Expression, ExpressionKind, FunctionBody, Statement, StatementKind,
    TableFieldKind, TypeAnnotation,
};
use typelua_syntax::{Span, Token, TokenKind};

// A piece of the source and what goes in its place.
struct Edit {
    span: Span,
    text: &'static str,
}

/// Collects the edits that turn one file into Lua.
struct Eraser<'a> {
    tokens: &'a [Token],
    edits: Vec<Edit>,
}

/// Returns `source` as Lua, without the types in `chunk`.
pub(crate) fn erase(chunk: &Chunk, tokens: &[Token], source: &str) -> String {
    let mut eraser = Eraser {
        tokens,
        edits: Vec::new(),
    };
    eraser.block(&chunk.block);
    eraser.apply(source)
}

impl Eraser<'_> {
    fn remove(&mut self, span: Span) {
        self.edits.push(Edit { span, text: "" });
    }

    // For a statement or a cast: what comes next may start a new statement.
    fn remove_before_statement(&mut self, span: Span) {
        let next = self
            .tokens
            .partition_point(|token| token.span.start < span.end);
        let before_paren = self
            .tokens
            .get(next)
            .is_some_and(|token| token.kind == TokenKind::LeftParen);
        // Without `;` Lua reads `f` and `(g)()` around the removed text as one call.
        let text = if before_paren { ";" } else { "" };
        self.edits.push(Edit { span, text });
    }

    fn annotation(&mut self, annotation: &Option<TypeAnnotation>) {
        if let Some(annotation) = annotation {
            self.remove(annotation.span);
        }
    }

    fn apply(mut self, source: &str) -> String {
        self.edits.sort_by_key(|edit| edit.span.start);
        let mut output = String::with_capacity(source.len());
        let mut position = 0;
        for edit in &self.edits {
            output.push_str(&source[position..edit.span.start]);
            output.push_str(edit.text);
            // Line breaks stay, so line numbers match the source.
            for character in source[edit.span.start..edit.span.end].chars() {
                if character == '\n' || character == '\r' {
                    output.push(character);
                }
            }
            position = edit.span.end;
        }
        output.push_str(&source[position..]);
        output
    }

    fn block(&mut self, block: &Block) {
        for statement in &block.statements {
            self.statement(statement);
        }
    }

    fn function(&mut self, function: &FunctionBody) {
        if let Some(generics) = &function.generics {
            self.remove(generics.span);
        }
        for parameter in &function.parameters {
            self.annotation(&parameter.annotation);
        }
        if let Some(vararg) = &function.vararg {
            self.annotation(&vararg.annotation);
        }
        if let Some(results) = &function.results {
            self.remove(results.span);
        }
        self.block(&function.body);
    }

    fn statement(&mut self, statement: &Statement) {
        match &statement.kind {
            StatementKind::Local { variables, values }
            | StatementKind::Global { variables, values } => {
                for variable in variables {
                    self.annotation(&variable.annotation);
                }
                self.expressions(values);
            }
            StatementKind::TypeAlias { .. } => self.remove_before_statement(statement.span),
            StatementKind::GlobalFunction { body, .. }
            | StatementKind::Function { body, .. }
            | StatementKind::LocalFunction { body, .. } => self.function(body),
            StatementKind::Assign { targets, values } => {
                self.expressions(targets);
                self.expressions(values);
            }
            StatementKind::Call(call) => self.expression(call),
            StatementKind::Do { body } => self.block(body),
            StatementKind::While { condition, body } => {
                self.expression(condition);
                self.block(body);
            }
            StatementKind::Repeat { body, condition } => {
                self.block(body);
                self.expression(condition);
            }
            StatementKind::If {
                branches,
                else_body,
            } => {
                for branch in branches {
                    self.expression(&branch.condition);
                    self.block(&branch.body);
                }
                if let Some(body) = else_body {
                    self.block(body);
                }
            }
            StatementKind::NumericFor {
                start,
                limit,
                step,
                body,
                ..
            } => {
                self.expression(start);
                self.expression(limit);
                if let Some(step) = step {
                    self.expression(step);
                }
                self.block(body);
            }
            StatementKind::GenericFor { values, body, .. } => {
                self.expressions(values);
                self.block(body);
            }
            StatementKind::Return { values } => self.expressions(values),
            StatementKind::GlobalAll { .. }
            | StatementKind::Break
            | StatementKind::Goto { .. }
            | StatementKind::Label { .. }
            | StatementKind::Error => {}
        }
    }

    fn expressions(&mut self, expressions: &[Expression]) {
        for expression in expressions {
            self.expression(expression);
        }
    }

    fn expression(&mut self, expression: &Expression) {
        match &expression.kind {
            ExpressionKind::Cast { value, target } => {
                self.expression(value);
                self.remove_before_statement(target.span);
            }
            ExpressionKind::Parenthesized(inner) => self.expression(inner),
            ExpressionKind::Unary { operand, .. } => self.expression(operand),
            ExpressionKind::Binary { left, right, .. } => {
                self.expression(left);
                self.expression(right);
            }
            ExpressionKind::Field { object, .. } => self.expression(object),
            ExpressionKind::Index { object, key } => {
                self.expression(object);
                self.expression(key);
            }
            ExpressionKind::Call { callee, arguments } => {
                self.expression(callee);
                self.expressions(arguments);
            }
            ExpressionKind::MethodCall {
                object, arguments, ..
            } => {
                self.expression(object);
                self.expressions(arguments);
            }
            ExpressionKind::Table { fields } => {
                for field in fields {
                    match &field.kind {
                        TableFieldKind::Positional(value) | TableFieldKind::Named { value, .. } => {
                            self.expression(value)
                        }
                        TableFieldKind::Keyed { key, value } => {
                            self.expression(key);
                            self.expression(value);
                        }
                    }
                }
            }
            ExpressionKind::Function(body) => self.function(body),
            ExpressionKind::Nil
            | ExpressionKind::True
            | ExpressionKind::False
            | ExpressionKind::Vararg
            | ExpressionKind::Number
            | ExpressionKind::String
            | ExpressionKind::Name
            | ExpressionKind::Error => {}
        }
    }
}
