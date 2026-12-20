use super::{ParseError, ParseErrorKind, ParseResult, parse};
use crate::ast::{
    Attribute, AttributedName, Block, Chunk, Expression, ExpressionKind, FunctionBody, Generics,
    ResultTypes, Statement, StatementKind, TableField, TableFieldKind, TypeAnnotation,
    TypeExpression, TypeExpressionKind,
};
use crate::{Span, TokenKind, lex};

pub(super) fn parse_source(source: &str) -> ParseResult {
    let lexed = lex(source);
    parse(&lexed.tokens, source)
}

fn statements(source: &str) -> Vec<Statement> {
    let result = parse_source(source);
    assert!(
        result.errors.is_empty(),
        "unexpected errors for {source:?}: {:?}",
        result.errors
    );
    result.chunk.block.statements
}

fn expression(kind: ExpressionKind, start: usize, end: usize) -> Expression {
    Expression::new(kind, Span::new(start, end))
}

fn number(start: usize, end: usize) -> Expression {
    expression(ExpressionKind::Number, start, end)
}

fn string(start: usize, end: usize) -> Expression {
    expression(ExpressionKind::String, start, end)
}

fn ret(values: Vec<Expression>, start: usize, end: usize) -> Statement {
    Statement::new(StatementKind::Return { values }, Span::new(start, end))
}

fn returned(statement: &Statement) -> &[Expression] {
    match &statement.kind {
        StatementKind::Return { values } => values,
        kind => panic!("expected `return`, got {kind:?}"),
    }
}

pub(super) fn program(source: &str) -> Vec<String> {
    statements(source)
        .iter()
        .map(|statement| show_statement(statement, source))
        .collect()
}

fn show_statement(statement: &Statement, source: &str) -> String {
    match &statement.kind {
        StatementKind::Local { variables, values } => {
            show_declaration("local", variables, values, source)
        }
        StatementKind::Global { variables, values } => {
            show_declaration("global", variables, values, source)
        }
        StatementKind::GlobalAll { attribute } => {
            format!("(global{} *)", show_attribute(*attribute))
        }
        StatementKind::GlobalFunction { name, body } => format!(
            "(global function {} {})",
            name.span.text(source),
            show_function(body, source)
        ),
        StatementKind::Assign { targets, values } => format!(
            "(assign{} ={})",
            show_all(targets, source),
            show_all(values, source)
        ),
        StatementKind::Call(call) => show(call, source),
        StatementKind::Do { body } => format!("(do{})", show_body(body, source)),
        StatementKind::While { condition, body } => format!(
            "(while {}{})",
            show(condition, source),
            show_body(body, source)
        ),
        StatementKind::Repeat { body, condition } => format!(
            "(repeat{} until {})",
            show_body(body, source),
            show(condition, source)
        ),
        StatementKind::If {
            branches,
            else_body,
        } => {
            let mut text = "(if".to_string();
            for branch in branches {
                text += &format!(
                    " {} (then{})",
                    show(&branch.condition, source),
                    show_body(&branch.body, source)
                );
            }
            if let Some(body) = else_body {
                text += &format!(" (else{})", show_body(body, source));
            }
            text + ")"
        }
        StatementKind::NumericFor {
            variable,
            start,
            limit,
            step,
            body,
        } => {
            let step = match step {
                Some(step) => format!(" {}", show(step, source)),
                None => String::new(),
            };
            format!(
                "(for {} = {} {}{} (do{}))",
                variable.span.text(source),
                show(start, source),
                show(limit, source),
                step,
                show_body(body, source)
            )
        }
        StatementKind::GenericFor {
            variables,
            values,
            body,
        } => {
            let variables: Vec<&str> = variables
                .iter()
                .map(|name| name.span.text(source))
                .collect();
            format!(
                "(for {} in{} (do{}))",
                variables.join(" "),
                show_all(values, source),
                show_body(body, source)
            )
        }
        StatementKind::Function { name, body } => {
            let path: Vec<&str> = name
                .path
                .iter()
                .map(|name| name.span.text(source))
                .collect();
            let mut text = path.join(".");
            if let Some(method) = &name.method {
                text += ":";
                text += method.span.text(source);
            }
            format!("(function {text} {})", show_function(body, source))
        }
        StatementKind::LocalFunction { name, body } => format!(
            "(local function {} {})",
            name.span.text(source),
            show_function(body, source)
        ),
        StatementKind::Break => "break".to_string(),
        StatementKind::Goto { label } => format!("(goto {})", label.span.text(source)),
        StatementKind::Label { name } => format!("(label {})", name.span.text(source)),
        StatementKind::Return { values } => format!("(return{})", show_all(values, source)),
        StatementKind::TypeAlias {
            name,
            generics,
            value,
            is_exported,
        } => format!(
            "({}type {}{} = {})",
            if *is_exported { "export " } else { "" },
            name.span.text(source),
            show_generics(generics, source),
            show_type(value, source)
        ),
        StatementKind::Error => "error".to_string(),
    }
}

fn show_declaration(
    keyword: &str,
    variables: &[AttributedName],
    values: &[Expression],
    source: &str,
) -> String {
    let mut text = format!("({keyword}");
    for variable in variables {
        text += " ";
        text += variable.name.span.text(source);
        text += show_attribute(variable.attribute);
        text += &show_annotation(&variable.annotation, source);
    }
    if !values.is_empty() {
        text += " =";
        text += &show_all(values, source);
    }
    text + ")"
}

fn show_attribute(attribute: Option<Attribute>) -> &'static str {
    match attribute {
        Some(Attribute::Const) => "<const>",
        Some(Attribute::Close) => "<close>",
        None => "",
    }
}

fn show_function(function: &FunctionBody, source: &str) -> String {
    let mut parameters: Vec<String> = function
        .parameters
        .iter()
        .map(|parameter| {
            let name = parameter.name.span.text(source);
            format!("{name}{}", show_annotation(&parameter.annotation, source))
        })
        .collect();
    if let Some(vararg) = &function.vararg {
        let name = match vararg.name {
            Some(name) => name.span.text(source),
            None => "",
        };
        let annotation = show_annotation(&vararg.annotation, source);
        parameters.push(format!("...{name}{annotation}"));
    }
    let results = match &function.results {
        Some(results) => format!(": {}", show_results(&results.value, source)),
        None => String::new(),
    };
    format!(
        "(fn{} ({}){results}{})",
        show_generics(&function.generics, source),
        parameters.join(" "),
        show_body(&function.body, source)
    )
}

fn show_annotation(annotation: &Option<TypeAnnotation>, source: &str) -> String {
    match annotation {
        Some(annotation) => format!(": {}", show_type(&annotation.value, source)),
        None => String::new(),
    }
}

fn show_generics(generics: &Option<Generics>, source: &str) -> String {
    let Some(generics) = generics else {
        return String::new();
    };
    let parameters: Vec<String> = generics
        .parameters
        .iter()
        .map(|parameter| {
            let name = parameter.name.span.text(source);
            match &parameter.constraint {
                Some(constraint) => format!("{name}: {}", show_type(constraint, source)),
                None => name.to_string(),
            }
        })
        .collect();
    format!("<{}>", parameters.join(", "))
}

fn show_results(results: &ResultTypes, source: &str) -> String {
    let mut types = show_types(&results.types, source);
    if let Some(vararg) = &results.vararg {
        types.push(format!("...{}", show_type(vararg, source)));
    }
    if types.len() == 1 && results.vararg.is_none() {
        return types.remove(0);
    }
    format!("({})", types.join(", "))
}

fn show_types(types: &[TypeExpression], source: &str) -> Vec<String> {
    types.iter().map(|value| show_type(value, source)).collect()
}

/// `{ x : number }` gives `{x: number}`.
pub(super) fn show_type(value: &TypeExpression, source: &str) -> String {
    match &value.kind {
        TypeExpressionKind::Nil
        | TypeExpressionKind::True
        | TypeExpressionKind::False
        | TypeExpressionKind::String => value.span.text(source).to_string(),
        TypeExpressionKind::Name { path, arguments } => {
            let path: Vec<&str> = path.iter().map(|name| name.span.text(source)).collect();
            let mut text = path.join(".");
            if !arguments.is_empty() {
                text += &format!("<{}>", show_types(arguments, source).join(", "));
            }
            text
        }
        TypeExpressionKind::Optional(inner) => format!("{}?", show_type(inner, source)),
        TypeExpressionKind::Union(members) => show_types(members, source).join(" | "),
        TypeExpressionKind::Array(element) => format!("{{{}}}", show_type(element, source)),
        TypeExpressionKind::Table { fields, indexer } => {
            let mut entries: Vec<String> = fields
                .iter()
                .map(|field| {
                    let name = field.name.span.text(source);
                    format!("{name}: {}", show_type(&field.value, source))
                })
                .collect();
            if let Some(indexer) = indexer {
                entries.push(format!(
                    "[{}]: {}",
                    show_type(&indexer.key, source),
                    show_type(&indexer.value, source)
                ));
            }
            format!("{{{}}}", entries.join(", "))
        }
        TypeExpressionKind::Function(function) => {
            let mut parameters: Vec<String> = function
                .parameters
                .iter()
                .map(|parameter| {
                    let value = show_type(&parameter.value, source);
                    match parameter.name {
                        Some(name) => format!("{}: {value}", name.span.text(source)),
                        None => value,
                    }
                })
                .collect();
            if let Some(vararg) = &function.vararg {
                parameters.push(format!("...{}", show_type(vararg, source)));
            }
            format!(
                "{}({}) -> {}",
                show_generics(&function.generics, source),
                parameters.join(", "),
                show_results(&function.results, source)
            )
        }
        TypeExpressionKind::Parenthesized(inner) => format!("({})", show_type(inner, source)),
        TypeExpressionKind::Error => "error".to_string(),
    }
}

fn show_body(block: &Block, source: &str) -> String {
    block
        .statements
        .iter()
        .map(|statement| format!(" {}", show_statement(statement, source)))
        .collect()
}

/// `1 + 2 * 3` gives `(+ 1 (* 2 3))`.
pub(super) fn tree(source: &str) -> String {
    let source = format!("return {source}");
    let statements = statements(&source);
    let values = returned(&statements[0]);
    assert_eq!(values.len(), 1, "expected one expression in {source:?}");
    show(&values[0], &source)
}

fn show(expression: &Expression, source: &str) -> String {
    match &expression.kind {
        ExpressionKind::Parenthesized(inner) => format!("(group {})", show(inner, source)),
        ExpressionKind::Unary { operand, .. } => {
            let operator = &source[expression.span.start..operand.span.start];
            format!("({} {})", operator.trim(), show(operand, source))
        }
        ExpressionKind::Binary { left, right, .. } => {
            let operator = &source[left.span.end..right.span.start];
            format!(
                "({} {} {})",
                operator.trim(),
                show(left, source),
                show(right, source)
            )
        }
        ExpressionKind::Field { object, name } => {
            format!("(. {} {})", show(object, source), name.span.text(source))
        }
        ExpressionKind::Index { object, key } => {
            format!("([] {} {})", show(object, source), show(key, source))
        }
        ExpressionKind::Call { callee, arguments } => {
            format!(
                "(call {}{})",
                show(callee, source),
                show_all(arguments, source)
            )
        }
        ExpressionKind::MethodCall {
            object,
            method,
            arguments,
        } => format!(
            "(: {} {}{})",
            show(object, source),
            method.span.text(source),
            show_all(arguments, source)
        ),
        ExpressionKind::Table { fields } => {
            let fields: String = fields
                .iter()
                .map(|field| format!(" {}", show_field(field, source)))
                .collect();
            format!("(table{fields})")
        }
        ExpressionKind::Function(body) => show_function(body, source),
        ExpressionKind::Cast { value, target } => format!(
            "(as {} {})",
            show(value, source),
            show_type(&target.value, source)
        ),
        ExpressionKind::Error => "error".to_string(),
        _ => expression.span.text(source).to_string(),
    }
}

fn show_field(field: &TableField, source: &str) -> String {
    match &field.kind {
        TableFieldKind::Positional(value) => show(value, source),
        TableFieldKind::Named { name, value } => {
            format!("(= {} {})", name.span.text(source), show(value, source))
        }
        TableFieldKind::Keyed { key, value } => {
            format!("([]= {} {})", show(key, source), show(value, source))
        }
    }
}

fn show_all(expressions: &[Expression], source: &str) -> String {
    expressions
        .iter()
        .map(|expression| format!(" {}", show(expression, source)))
        .collect()
}

#[test]
fn parses_return_with_one_value() {
    assert_eq!(
        parse_source("return 1").chunk,
        Chunk {
            block: Block {
                statements: vec![ret(vec![number(7, 8)], 0, 8)],
                span: Span::new(0, 8),
            },
        }
    );
}

#[test]
fn parses_empty_return() {
    assert_eq!(statements("return"), vec![ret(vec![], 0, 6)]);
}

#[test]
fn parses_return_with_several_values() {
    assert_eq!(
        statements("return 1, 2.5"),
        vec![ret(vec![number(7, 8), number(10, 13)], 0, 13)]
    );
}

#[test]
fn return_may_end_with_a_semicolon() {
    assert_eq!(statements("return 1;"), vec![ret(vec![number(7, 8)], 0, 9)]);
}

#[test]
fn parses_empty_source() {
    let result = parse_source("");
    assert_eq!(result.chunk.block.statements, vec![]);
    assert_eq!(result.chunk.block.span, Span::new(0, 0));
    assert_eq!(result.errors, vec![]);
}

#[test]
fn reports_missing_value_after_comma() {
    let result = parse_source("return 1,");
    assert_eq!(
        result.chunk.block.statements,
        vec![ret(
            vec![
                number(7, 8),
                Expression::new(ExpressionKind::Error, Span::new(9, 9))
            ],
            0,
            9
        )]
    );
    assert_eq!(
        result.errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedExpression,
            Span::new(9, 9)
        )]
    );
}

#[test]
fn reports_token_that_cannot_start_a_statement() {
    assert_eq!(
        parse_source("1").errors,
        vec![ParseError::new(
            ParseErrorKind::UnexpectedToken,
            Span::new(0, 1)
        )]
    );
}

#[test]
fn lexer_error_is_not_reported_again() {
    for source in ["return @", "@", "return 1, @"] {
        assert_eq!(parse_source(source).errors, vec![], "source: {source:?}");
    }
}

#[test]
fn code_after_return_is_one_error() {
    assert_eq!(
        parse_source("return 1 return 2").errors,
        vec![ParseError::new(
            ParseErrorKind::UnexpectedToken,
            Span::new(9, 15)
        )]
    );
}

#[test]
fn parses_simple_expressions() {
    assert_eq!(
        statements(r#"return nil, true, false, ..., "a", 'b', x"#),
        vec![ret(
            vec![
                expression(ExpressionKind::Nil, 7, 10),
                expression(ExpressionKind::True, 12, 16),
                expression(ExpressionKind::False, 18, 23),
                expression(ExpressionKind::Vararg, 25, 28),
                string(30, 33),
                string(35, 38),
                expression(ExpressionKind::Name, 40, 41),
            ],
            0,
            41
        )]
    );
}

#[test]
fn parses_long_strings() {
    assert_eq!(
        statements("return [[a]], [==[b]==]"),
        vec![ret(vec![string(7, 12), string(14, 23),], 0, 23)]
    );
}

#[test]
fn keyword_is_not_an_expression() {
    let result = parse_source("return end");
    assert_eq!(result.chunk.block.statements, vec![ret(vec![], 0, 6)]);
    assert_eq!(
        result.errors,
        vec![ParseError::new(
            ParseErrorKind::UnexpectedToken,
            Span::new(7, 10)
        )]
    );
}

#[test]
fn binary_operators_follow_precedence() {
    assert_eq!(tree("1 + 2 * 3"), "(+ 1 (* 2 3))");
    assert_eq!(tree("1 * 2 + 3"), "(+ (* 1 2) 3)");
    assert_eq!(tree("a or b and c"), "(or a (and b c))");
    assert_eq!(tree("a < b == c"), "(== (< a b) c)");
    assert_eq!(tree("a | b ~ c & d"), "(| a (~ b (& c d)))");
    assert_eq!(tree("a << 1 .. b"), "(<< a (.. 1 b))");
    assert_eq!(tree("a .. b + c"), "(.. a (+ b c))");
    assert_eq!(tree("a // b % c"), "(% (// a b) c)");
}

#[test]
fn concat_and_power_are_right_associative() {
    assert_eq!(tree("a .. b .. c"), "(.. a (.. b c))");
    assert_eq!(tree("a ^ b ^ c"), "(^ a (^ b c))");
    assert_eq!(tree("a - b - c"), "(- (- a b) c)");
}

#[test]
fn unary_operators_bind_tighter_than_binary_except_power() {
    assert_eq!(tree("-a * b"), "(* (- a) b)");
    assert_eq!(tree("-a ^ b"), "(- (^ a b))");
    assert_eq!(tree("2 ^ -3"), "(^ 2 (- 3))");
    assert_eq!(tree("not a == b"), "(== (not a) b)");
    assert_eq!(tree("#t + 1"), "(+ (# t) 1)");
    assert_eq!(tree("~~a"), "(~ (~ a))");
    assert_eq!(tree("a ~ ~b"), "(~ a (~ b))");
}

#[test]
fn parentheses_group_and_stay_in_the_tree() {
    assert_eq!(tree("(1 + 2) * 3"), "(* (group (+ 1 2)) 3)");
    assert_eq!(tree("((a))"), "(group (group a))");
}

#[test]
fn binary_expression_spans_both_operands() {
    let statements = statements("return -a + (b)");
    let values = returned(&statements[0]);
    assert_eq!(values[0].span, Span::new(7, 15));
}

#[test]
fn reports_missing_right_operand() {
    assert_eq!(
        parse_source("return 1 +").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedExpression,
            Span::new(10, 10)
        )]
    );
}

#[test]
fn reports_unclosed_parenthesis() {
    let result = parse_source("return (1");
    assert_eq!(
        result.errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::RightParen),
            Span::new(9, 9)
        )]
    );
    let values = returned(&result.chunk.block.statements[0]);
    assert_eq!(values[0].span, Span::new(7, 9));
}

#[test]
fn parses_suffix_chains() {
    assert_eq!(tree("a.b"), "(. a b)");
    assert_eq!(tree("a[1 + 2]"), "([] a (+ 1 2))");
    assert_eq!(tree("f()"), "(call f)");
    assert_eq!(tree("f(1, x)"), "(call f 1 x)");
    assert_eq!(tree("f'a'"), "(call f 'a')");
    assert_eq!(tree("a:m(1)"), "(: a m 1)");
    assert_eq!(tree("a:m[[s]]"), "(: a m [[s]])");
    assert_eq!(tree("a.b[c]:d(e)(f)"), "(call (: ([] (. a b) c) d e) f)");
}

#[test]
fn suffixes_bind_tighter_than_operators() {
    assert_eq!(tree("-a.b"), "(- (. a b))");
    assert_eq!(tree("a.b ^ 2"), "(^ (. a b) 2)");
    assert_eq!(tree("f(x) + g(y)"), "(+ (call f x) (call g y))");
}

#[test]
fn parenthesized_expression_can_start_a_chain() {
    assert_eq!(tree("(\"abc\"):upper()"), "(: (group \"abc\") upper)");
}

#[test]
fn literal_cannot_start_a_chain() {
    assert_eq!(
        parse_source("return \"abc\":upper()").errors,
        vec![ParseError::new(
            ParseErrorKind::UnexpectedToken,
            Span::new(12, 13)
        )]
    );
}

#[test]
fn chain_span_covers_every_suffix() {
    let statements = statements("return a.b[c](d)");
    let values = returned(&statements[0]);
    assert_eq!(values[0].span, Span::new(7, 16));
}

#[test]
fn reports_missing_name_after_dot() {
    assert_eq!(
        parse_source("return a.").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedName,
            Span::new(9, 9)
        )]
    );
}

#[test]
fn reports_method_without_arguments() {
    assert_eq!(
        parse_source("return a:m").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedArguments,
            Span::new(10, 10)
        )]
    );
}

#[test]
fn reports_unclosed_call_and_index() {
    assert_eq!(
        parse_source("return f(1").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::RightParen),
            Span::new(10, 10)
        )]
    );
    assert_eq!(
        parse_source("return a[1").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::RightBracket),
            Span::new(10, 10)
        )]
    );
}

#[test]
fn parses_tables() {
    assert_eq!(tree("{}"), "(table)");
    assert_eq!(tree("{1, 2}"), "(table 1 2)");
    assert_eq!(tree("{x = 1, [k] = v}"), "(table (= x 1) ([]= k v))");
    assert_eq!(tree("{1; 2,}"), "(table 1 2)");
    assert_eq!(tree("{x == 1}"), "(table (== x 1))");
    assert_eq!(tree("{{}}"), "(table (table))");
}

#[test]
fn table_can_be_the_only_argument() {
    assert_eq!(tree("f{1}"), "(call f (table 1))");
    assert_eq!(tree("a:m{}"), "(: a m (table))");
}

#[test]
fn table_field_span_excludes_the_separator() {
    let statements = statements("return {x = 1, 2}");
    let values = returned(&statements[0]);
    let ExpressionKind::Table { fields } = &values[0].kind else {
        panic!("expected a table, got {:?}", values[0].kind);
    };
    assert_eq!(fields[0].span, Span::new(8, 13));
    assert_eq!(fields[1].span, Span::new(15, 16));
    assert_eq!(values[0].span, Span::new(7, 17));
}

#[test]
fn reports_unclosed_table() {
    assert_eq!(
        parse_source("return {1, 2").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::RightBrace),
            Span::new(12, 12)
        )]
    );
}

#[test]
fn reports_missing_equal_after_key() {
    assert_eq!(
        parse_source("return {[k] 1}").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::Equal),
            Span::new(12, 13)
        )]
    );
}

#[test]
fn parses_local_statements() {
    assert_eq!(program("local a"), ["(local a)"]);
    assert_eq!(program("local a, b = 1, f()"), ["(local a b = 1 (call f))"]);
    assert_eq!(
        program("local a <const>, b <close> = 1"),
        ["(local a<const> b<close> = 1)"]
    );
}

#[test]
fn attribute_before_the_names_applies_to_each_without_its_own() {
    assert_eq!(
        program("local <const> a, b <close>, c = 1"),
        ["(local a<const> b<close> c<const> = 1)"]
    );
}

#[test]
fn parses_global_declarations() {
    assert_eq!(program("global a"), ["(global a)"]);
    assert_eq!(
        program("global <const> a, b = 1, 2"),
        ["(global a<const> b<const> = 1 2)"]
    );
    assert_eq!(program("global *"), ["(global *)"]);
    assert_eq!(program("global<const> *"), ["(global<const> *)"]);
    assert_eq!(
        program("global function f(x) return x end"),
        ["(global function f (fn (x) (return x)))"]
    );
}

#[test]
fn global_is_a_name_where_a_declaration_cannot_start() {
    assert_eq!(
        program("local global = 1 global = global + 1 global.x = 1 global()"),
        [
            "(local global = 1)",
            "(assign global = (+ global 1))",
            "(assign (. global x) = 1)",
            "(call global)"
        ]
    );
}

#[test]
fn reports_close_on_a_global() {
    assert_eq!(
        parse_source("global a <close>").errors,
        vec![ParseError::new(
            ParseErrorKind::CloseGlobal,
            Span::new(7, 8)
        )]
    );
    assert_eq!(
        parse_source("global <close> *").errors,
        vec![ParseError::new(
            ParseErrorKind::CloseGlobal,
            Span::new(15, 16)
        )]
    );
}

#[test]
fn parses_named_vararg() {
    assert_eq!(
        program("local function f(a, ...rest) return rest end"),
        ["(local function f (fn (a ...rest) (return rest)))"]
    );
}

#[test]
fn parses_assignments() {
    assert_eq!(program("a = 1"), ["(assign a = 1)"]);
    assert_eq!(
        program("a, b.c, d[1] = 1, 2"),
        ["(assign a (. b c) ([] d 1) = 1 2)"]
    );
    assert_eq!(program("f().x = 1"), ["(assign (. (call f) x) = 1)"]);
}

#[test]
fn parses_calls_as_statements() {
    assert_eq!(
        program("f() a:m(); (g)() print'hi'"),
        [
            "(call f)",
            "(: a m)",
            "(call (group g))",
            "(call print 'hi')"
        ]
    );
}

#[test]
fn parenthesis_on_the_next_line_continues_the_call() {
    assert_eq!(program("f()\n(g)()"), ["(call (call (call f) g))"]);
}

#[test]
fn semicolons_are_empty_statements() {
    assert_eq!(program(";; local a ;; f() ;"), ["(local a)", "(call f)"]);
}

#[test]
fn statement_spans_cover_the_whole_statement() {
    let statements = statements("local a = 1\nb.c = 2\nf(x)");
    let spans: Vec<Span> = statements.iter().map(|s| s.span).collect();
    assert_eq!(
        spans,
        [Span::new(0, 11), Span::new(12, 19), Span::new(20, 24)]
    );
}

#[test]
fn reports_expression_that_is_not_a_statement() {
    for (source, span) in [("x", Span::new(0, 1)), ("a.b", Span::new(0, 3))] {
        let result = parse_source(source);
        assert_eq!(
            result.errors,
            vec![ParseError::new(
                ParseErrorKind::ExpectedAssignmentOrCall,
                span
            )],
            "source: {source:?}"
        );
        assert_eq!(result.chunk.block.statements[0].kind, StatementKind::Error);
    }
}

#[test]
fn reports_invalid_assignment_targets() {
    assert_eq!(
        parse_source("f() = 1").errors,
        vec![ParseError::new(
            ParseErrorKind::InvalidAssignmentTarget,
            Span::new(0, 3)
        )]
    );
    assert_eq!(
        parse_source("a, (b) = 1, 2").errors,
        vec![ParseError::new(
            ParseErrorKind::InvalidAssignmentTarget,
            Span::new(3, 6)
        )]
    );
}

#[test]
fn reports_missing_equal_in_multiple_assignment() {
    assert_eq!(
        parse_source("a, b").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::Equal),
            Span::new(4, 4)
        )]
    );
}

#[test]
fn reports_bad_attributes() {
    assert_eq!(
        parse_source("local a <static> = 1").errors,
        vec![ParseError::new(
            ParseErrorKind::UnknownAttribute,
            Span::new(9, 15)
        )]
    );
    assert_eq!(
        parse_source("local a <close>, b <close> = 1, 2").errors,
        vec![ParseError::new(
            ParseErrorKind::MultipleCloseVariables,
            Span::new(17, 18)
        )]
    );
}

#[test]
fn parses_do_while_and_repeat() {
    assert_eq!(program("do f() end"), ["(do (call f))"]);
    assert_eq!(program("while a do f() end"), ["(while a (call f))"]);
    assert_eq!(program("repeat f() until a"), ["(repeat (call f) until a)"]);
    assert_eq!(program("do end"), ["(do)"]);
}

#[test]
fn parses_if_statements() {
    assert_eq!(program("if a then f() end"), ["(if a (then (call f)))"]);
    assert_eq!(
        program("if a then f() elseif b then elseif c then g() else h() end"),
        ["(if a (then (call f)) b (then) c (then (call g)) (else (call h)))"]
    );
}

#[test]
fn parses_for_loops() {
    assert_eq!(program("for i = 1, n do end"), ["(for i = 1 n (do))"]);
    assert_eq!(
        program("for i = 10, 1, -1 do f(i) end"),
        ["(for i = 10 1 (- 1) (do (call f i)))"]
    );
    assert_eq!(
        program("for k, v in pairs(t) do f(k) end"),
        ["(for k v in (call pairs t) (do (call f k)))"]
    );
    assert_eq!(
        program("for x in a, b, c do end"),
        ["(for x in a b c (do))"]
    );
}

#[test]
fn parses_break_goto_and_labels() {
    assert_eq!(
        program("while a do break end goto done ::done::"),
        ["(while a break)", "(goto done)", "(label done)"]
    );
}

#[test]
fn break_may_appear_in_the_middle_of_a_loop() {
    assert_eq!(
        program("for i = 1, 2 do if a then break end f() end"),
        ["(for i = 1 2 (do (if a (then break)) (call f)))"]
    );
}

#[test]
fn return_ends_inner_blocks() {
    assert_eq!(
        program("if a then return 1 else return end"),
        ["(if a (then (return 1)) (else (return)))"]
    );
}

#[test]
fn code_after_return_in_a_block_is_one_error() {
    let result = parse_source("do return 1 f() g() end h()");
    assert_eq!(
        result.errors,
        vec![ParseError::new(
            ParseErrorKind::UnexpectedToken,
            Span::new(12, 13)
        )]
    );
    assert_eq!(result.chunk.block.statements.len(), 2);
}

#[test]
fn reports_break_outside_a_loop() {
    assert_eq!(
        parse_source("if a then break end").errors,
        vec![ParseError::new(
            ParseErrorKind::BreakOutsideLoop,
            Span::new(10, 15)
        )]
    );
}

#[test]
fn reports_missing_keywords() {
    for (source, missing, span) in [
        ("do f()", TokenKind::End, Span::new(6, 6)),
        ("while a f() end", TokenKind::Do, Span::new(8, 9)),
        ("if a f() end", TokenKind::Then, Span::new(5, 6)),
        ("repeat f()", TokenKind::Until, Span::new(10, 10)),
        ("for i = 1 do end", TokenKind::Comma, Span::new(10, 12)),
        ("for k v do end", TokenKind::In, Span::new(6, 7)),
        ("::a", TokenKind::DoubleColon, Span::new(3, 3)),
    ] {
        let errors = parse_source(source).errors;
        assert_eq!(
            errors.first(),
            Some(&ParseError::new(
                ParseErrorKind::ExpectedToken(missing),
                span
            )),
            "source: {source:?}"
        );
    }
}

#[test]
fn control_statement_span_covers_the_end() {
    let statements = statements("while a do f() end");
    assert_eq!(statements[0].span, Span::new(0, 18));
}

#[test]
fn parses_function_statements() {
    assert_eq!(program("function f() end"), ["(function f (fn ()))"]);
    assert_eq!(
        program("function a.b:c(x, ...) return x end"),
        ["(function a.b:c (fn (x ...) (return x)))"]
    );
    assert_eq!(
        program("local function f(a, b) end"),
        ["(local function f (fn (a b)))"]
    );
}

#[test]
fn parses_function_expressions() {
    assert_eq!(tree("function() end"), "(fn ())");
    assert_eq!(
        tree("function(...) return ... end"),
        "(fn (...) (return ...))"
    );
    assert_eq!(
        tree("f(function(a) return a end)"),
        "(call f (fn (a) (return a)))"
    );
}

#[test]
fn reports_vararg_outside_a_vararg_function() {
    assert_eq!(
        parse_source("function f() return ... end").errors,
        vec![ParseError::new(
            ParseErrorKind::VarargOutsideVarargFunction,
            Span::new(20, 23)
        )]
    );
    assert_eq!(
        parse_source("function f(...) return function() return ... end end").errors,
        vec![ParseError::new(
            ParseErrorKind::VarargOutsideVarargFunction,
            Span::new(41, 44)
        )]
    );
}

#[test]
fn break_does_not_reach_out_of_a_function() {
    assert_eq!(
        parse_source("while a do local f = function() break end end").errors,
        vec![ParseError::new(
            ParseErrorKind::BreakOutsideLoop,
            Span::new(32, 37)
        )]
    );
}

#[test]
fn reports_bad_parameter_lists() {
    assert_eq!(
        parse_source("function f(a,) end").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedName,
            Span::new(13, 14)
        )]
    );
    assert_eq!(
        parse_source("function f(..., a) end").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::RightParen),
            Span::new(14, 15)
        )]
    );
}

#[test]
fn reports_unclosed_function() {
    assert_eq!(
        parse_source("function f() return 1").errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::End),
            Span::new(21, 21)
        )]
    );
}

#[test]
fn run_of_bad_tokens_is_one_error() {
    let result = parse_source("1 2 + 3 x = 1");
    assert_eq!(
        result.errors,
        vec![ParseError::new(
            ParseErrorKind::UnexpectedToken,
            Span::new(0, 1)
        )]
    );
    assert_eq!(result.chunk.block.statements.len(), 1);
}

#[test]
fn separate_bad_tokens_are_separate_errors() {
    assert_eq!(
        parse_source("1 f() 2").errors,
        vec![
            ParseError::new(ParseErrorKind::UnexpectedToken, Span::new(0, 1)),
            ParseError::new(ParseErrorKind::UnexpectedToken, Span::new(6, 7)),
        ]
    );
}

#[test]
fn stray_end_does_not_stop_the_parser() {
    let result = parse_source("f() end g() until h()");
    assert_eq!(
        result.errors,
        vec![
            ParseError::new(ParseErrorKind::UnexpectedToken, Span::new(4, 7)),
            ParseError::new(ParseErrorKind::UnexpectedToken, Span::new(12, 17)),
        ]
    );
    assert_eq!(result.chunk.block.statements.len(), 3);
    assert_eq!(result.chunk.block.span, Span::new(0, 21));
}

#[test]
fn missing_end_is_reported_once_at_the_end_of_the_file() {
    let source = "function a()\n  if x then f() end\n\nfunction b() end\nb()";
    assert_eq!(
        parse_source(source).errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::End),
            Span::new(source.len(), source.len())
        )]
    );
}

#[test]
fn deep_nesting_is_one_error_instead_of_a_stack_overflow() {
    let parentheses = format!("return {}1{}", "(".repeat(1000), ")".repeat(1000));
    let tables = format!("return {}{}", "{".repeat(1000), "}".repeat(1000));
    let blocks = format!("{}{}", "do ".repeat(1000), "end ".repeat(1000));
    let unary = format!("return {}1", "not ".repeat(1000));
    for source in [parentheses, tables, blocks, unary] {
        let errors = parse_source(&source).errors;
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].kind, ParseErrorKind::TooDeeplyNested);
    }
}

#[test]
fn nesting_below_the_limit_is_fine() {
    let source = format!("return {}1{}", "(".repeat(150), ")".repeat(150));
    assert_eq!(parse_source(&source).errors, vec![]);
}

#[test]
fn expected_token_message() {
    assert_eq!(
        ParseErrorKind::ExpectedToken(TokenKind::End).to_string(),
        "expected `end`"
    );
}
