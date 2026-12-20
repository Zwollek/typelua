use crate::ast::StatementKind;
use crate::parser::tests::{parse_source, program, show_type, tree};
use crate::parser::{ParseError, ParseErrorKind};
use crate::{Span, TokenKind};

/// The type in `type X = <source>`, printed back.
fn ty(source: &str) -> String {
    let source = format!("type X = {source}");
    let result = parse_source(&source);
    assert!(
        result.errors.is_empty(),
        "unexpected errors for {source:?}: {:?}",
        result.errors
    );
    let statements = &result.chunk.block.statements;
    assert_eq!(statements.len(), 1, "expected one statement in {source:?}");
    match &statements[0].kind {
        StatementKind::TypeAlias { value, .. } => show_type(value, &source),
        other => panic!("expected a type alias, got {other:?}"),
    }
}

fn errors(source: &str) -> Vec<(ParseErrorKind, &str)> {
    parse_source(source)
        .errors
        .into_iter()
        .map(|error| (error.kind, error.span.text(source)))
        .collect()
}

#[test]
fn parses_names() {
    assert_eq!(ty("number"), "number");
    assert_eq!(ty("geometry.Point"), "geometry.Point");
    assert_eq!(ty("a.b.C"), "a.b.C");
}

#[test]
fn parses_nil_and_string_literals() {
    assert_eq!(ty("nil"), "nil");
    assert_eq!(ty("\"open\""), "\"open\"");
    assert_eq!(ty("'closed'"), "'closed'");
}

#[test]
fn parses_true_and_false() {
    assert_eq!(ty("true"), "true");
    assert_eq!(ty("false?"), "false?");
    assert_eq!(
        ty("{ ok: true } | { ok: false }"),
        "{ok: true} | {ok: false}"
    );
}

#[test]
fn parses_type_arguments() {
    assert_eq!(ty("Box<T>"), "Box<T>");
    assert_eq!(ty("Map<string, {number}>"), "Map<string, {number}>");
    assert_eq!(ty("geometry.Box<number>"), "geometry.Box<number>");
}

#[test]
fn nested_type_arguments_split_the_shift_token() {
    assert_eq!(ty("Box<Box<T>>"), "Box<Box<T>>");
    assert_eq!(ty("Box<Box<Box<T>>>"), "Box<Box<Box<T>>>");
    assert_eq!(ty("Pair<A, Box<B>>?"), "Pair<A, Box<B>>?");
}

#[test]
fn type_arguments_may_touch_the_equal_sign() {
    assert_eq!(
        program("local x: Box<T>= 1\nlocal y: Box<Box<T>>= 2"),
        ["(local x: Box<T> = 1)", "(local y: Box<Box<T>> = 2)"]
    );
}

#[test]
fn the_span_of_a_split_token_ends_at_the_first_half() {
    let source = "local x: Box<T>= 1";
    let result = parse_source(source);
    let StatementKind::Local { variables, .. } = &result.chunk.block.statements[0].kind else {
        panic!("expected a local");
    };
    let spans: Vec<&str> = variables
        .iter()
        .flat_map(|variable| &variable.annotation)
        .map(|annotation| annotation.span.text(source))
        .collect();
    assert_eq!(spans, [": Box<T>"]);
}

#[test]
fn parses_optional_types() {
    assert_eq!(ty("number?"), "number?");
    assert_eq!(ty("number??"), "number??");
    assert_eq!(ty("{string}?"), "{string}?");
}

#[test]
fn parses_unions() {
    assert_eq!(ty("number | string"), "number | string");
    assert_eq!(ty("\"a\" | \"b\" | nil"), "\"a\" | \"b\" | nil");
    assert_eq!(ty("number? | string"), "number? | string");
}

#[test]
fn a_union_may_start_with_a_pipe() {
    assert_eq!(
        ty("\n  | \"open\"\n  | \"closed\""),
        "\"open\" | \"closed\""
    );
}

#[test]
fn parses_arrays() {
    assert_eq!(ty("{number}"), "{number}");
    assert_eq!(ty("{{string}}"), "{{string}}");
    assert_eq!(ty("{Point}"), "{Point}");
    assert_eq!(ty("{number | string}"), "{number | string}");
}

#[test]
fn parses_table_fields() {
    assert_eq!(ty("{}"), "{}");
    assert_eq!(ty("{ x: number }"), "{x: number}");
    assert_eq!(ty("{ x: number, y: number }"), "{x: number, y: number}");
    assert_eq!(ty("{ x: number; y: number; }"), "{x: number, y: number}");
    assert_eq!(ty("{ x: number, }"), "{x: number}");
}

#[test]
fn parses_an_indexer() {
    assert_eq!(ty("{ [string]: number }"), "{[string]: number}");
    assert_eq!(
        ty("{ n: integer, [integer]: string }"),
        "{n: integer, [integer]: string}"
    );
    assert_eq!(
        ty("{ [integer]: string, n: integer }"),
        "{n: integer, [integer]: string}"
    );
}

#[test]
fn parses_function_types() {
    assert_eq!(ty("() -> ()"), "() -> ()");
    assert_eq!(ty("(number) -> string"), "(number) -> string");
    assert_eq!(
        ty("(x: number, y: number) -> number"),
        "(x: number, y: number) -> number"
    );
    assert_eq!(
        ty("(string, n: integer) -> ()"),
        "(string, n: integer) -> ()"
    );
}

#[test]
fn parses_variadic_function_types() {
    assert_eq!(ty("(...any) -> ()"), "(...any) -> ()");
    assert_eq!(
        ty("(format: string, ...any) -> string"),
        "(format: string, ...any) -> string"
    );
}

#[test]
fn parses_result_lists() {
    assert_eq!(ty("() -> (number, string)"), "() -> (number, string)");
    assert_eq!(ty("() -> (...string)"), "() -> (...string)");
    assert_eq!(
        ty("() -> (boolean, ...string)"),
        "() -> (boolean, ...string)"
    );
}

#[test]
fn a_function_type_takes_the_rest_as_its_result() {
    assert_eq!(ty("() -> number?"), "() -> number?");
    assert_eq!(ty("() -> number | string"), "() -> number | string");
    assert_eq!(ty("(() -> number)?"), "(() -> number)?");
    assert_eq!(ty("(() -> number) | string"), "(() -> number) | string");
}

#[test]
fn function_types_nest_to_the_right() {
    assert_eq!(ty("(a) -> (b) -> c"), "(a) -> (b) -> c");
    assert_eq!(ty("(a) -> () -> (b, c)"), "(a) -> () -> (b, c)");
    assert_eq!(ty("() -> (a)? | b"), "() -> (a)? | b");
}

#[test]
fn parses_generic_function_types() {
    assert_eq!(ty("<T>(x: T) -> T"), "<T>(x: T) -> T");
    assert_eq!(ty("<T: Shape, U>(T) -> U"), "<T: Shape, U>(T) -> U");
    assert_eq!(
        ty("{ map: <T, U>({T}, (T) -> U) -> {U} }"),
        "{map: <T, U>({T}, (T) -> U) -> {U}}"
    );
}

#[test]
fn parentheses_group_types() {
    assert_eq!(ty("(number)"), "(number)");
    assert_eq!(ty("(number | string)?"), "(number | string)?");
    assert_eq!(ty("{(number | nil)}"), "{(number | nil)}");
}

#[test]
fn parses_local_annotations() {
    assert_eq!(
        program("local x: number\nlocal a: string, b: {number} = 'a', {}"),
        [
            "(local x: number)",
            "(local a: string b: {number} = 'a' (table))"
        ]
    );
}

#[test]
fn the_type_follows_the_attribute() {
    assert_eq!(
        program("local x <const>: number = 1\nlocal <const> y: string, z = 'a', 2"),
        [
            "(local x<const>: number = 1)",
            "(local y<const>: string z<const> = 'a' 2)"
        ]
    );
}

#[test]
fn parses_global_annotations() {
    assert_eq!(
        program("global limit: integer = 10\nglobal <const> name: string = 'a'"),
        [
            "(global limit: integer = 10)",
            "(global name<const>: string = 'a')"
        ]
    );
}

#[test]
fn parses_function_annotations() {
    assert_eq!(
        program("local function f(a: number, b): boolean return true end"),
        ["(local function f (fn (a: number b): boolean (return true)))"]
    );
    assert_eq!(
        program("function M.f(a: {string}): (number, string) end"),
        ["(function M.f (fn (a: {string}): (number, string)))"]
    );
    assert_eq!(
        program("function M:f(): () end\nglobal function g(x: T?): T end"),
        [
            "(function M:f (fn (): ()))",
            "(global function g (fn (x: T?): T))"
        ]
    );
}

#[test]
fn parses_vararg_annotations() {
    assert_eq!(
        program("function f(...: number) end\nfunction g(a: string, ...rest: any) end"),
        [
            "(function f (fn (...: number)))",
            "(function g (fn (a: string ...rest: any)))"
        ]
    );
}

#[test]
fn parses_generic_functions() {
    assert_eq!(
        program("function id<T>(x: T): T return x end"),
        ["(function id (fn<T> (x: T): T (return x)))"]
    );
    assert_eq!(
        tree("function<T: Shape, U>(x: T): U end"),
        "(fn<T: Shape, U> (x: T): U)"
    );
}

#[test]
fn a_function_result_may_be_a_function_type() {
    assert_eq!(
        program("function f(): (number) -> string end"),
        ["(function f (fn (): (number) -> string))"]
    );
    assert_eq!(
        program("function f(): (number)? end"),
        ["(function f (fn (): (number)?))"]
    );
    assert_eq!(
        program("function f(): (number) end"),
        ["(function f (fn (): number))"]
    );
}

#[test]
fn parses_type_aliases() {
    assert_eq!(
        program("type Point = { x: number, y: number }\ntype Id = string"),
        [
            "(type Point = {x: number, y: number})",
            "(type Id = string)"
        ]
    );
    assert_eq!(
        program("type Box<T> = { value: T }\nexport type Pair<A, B: Shape> = { a: A, b: B }"),
        [
            "(type Box<T> = {value: T})",
            "(export type Pair<A, B: Shape> = {a: A, b: B})"
        ]
    );
}

#[test]
fn a_type_alias_spans_from_its_first_word() {
    let source = "local a = 1 export type Id = string local b = 2";
    let statements = parse_source(source).chunk.block.statements;
    assert_eq!(statements[1].span.text(source), "export type Id = string");
}

#[test]
fn type_and_export_stay_names() {
    assert_eq!(
        program("local type = type(x)\ntype = 1\nexport = type\nprint(type(x))\ntype(x)"),
        [
            "(local type = (call type x))",
            "(assign type = 1)",
            "(assign export = type)",
            "(call print (call type x))",
            "(call type x)"
        ]
    );
}

#[test]
fn parses_casts() {
    assert_eq!(tree("x as number"), "(as x number)");
    assert_eq!(tree("f() as {string}"), "(as (call f) {string})");
    assert_eq!(tree("a.b[1] as T?"), "(as ([] (. a b) 1) T?)");
    assert_eq!(tree("x as T as U"), "(as (as x T) U)");
    assert_eq!(tree("{} as Point"), "(as (table) Point)");
}

#[test]
fn a_cast_binds_tighter_than_binary_operators() {
    assert_eq!(tree("a + b as T"), "(+ a (as b T))");
    assert_eq!(tree("a as T + b"), "(+ (as a T) b)");
    assert_eq!(tree("a .. b as string .. c"), "(.. a (.. (as b string) c))");
    assert_eq!(tree("(a + b) as T"), "(as (group (+ a b)) T)");
}

#[test]
fn a_cast_binds_tighter_than_unary_operators() {
    assert_eq!(tree("-x as T"), "(- (as x T))");
    assert_eq!(tree("not x as boolean"), "(not (as x boolean))");
    assert_eq!(tree("#t as {T} + 1"), "(+ (# (as t {T})) 1)");
    assert_eq!(tree("(-x) as T"), "(as (group (- x)) T)");
}

#[test]
fn a_cast_takes_a_whole_union() {
    assert_eq!(tree("x as number | string"), "(as x number | string)");
    assert_eq!(
        tree("(x as integer) | mask"),
        "(| (group (as x integer)) mask)"
    );
}

/// `(+ (as a T) b)` gives `(+ a b)`.
fn without_casts(tree: &str) -> String {
    let mut output = String::new();
    let mut rest = tree;
    while let Some(index) = rest.find("(as ") {
        output += &rest[..index];
        let inner = &rest[index + "(as ".len()..];
        let value_end = match inner.strip_prefix('(') {
            Some(after) => closing_parenthesis(after) + 2,
            None => inner.find(' ').unwrap_or(inner.len()),
        };
        output += &without_casts(&inner[..value_end]);
        let cast_end = value_end + closing_parenthesis(&inner[value_end..]);
        rest = &inner[cast_end + 1..];
    }
    output + rest
}

fn closing_parenthesis(text: &str) -> usize {
    let mut depth = 0;
    for (index, character) in text.char_indices() {
        match character {
            '(' => depth += 1,
            ')' if depth == 0 => return index,
            ')' => depth -= 1,
            _ => {}
        }
    }
    panic!("no closing parenthesis in {text:?}");
}

#[test]
fn removing_a_cast_keeps_the_rest_of_the_tree() {
    let sources = [
        "-x as T ^ 2",
        "2 ^ x as T ^ 3",
        "-x as T",
        "not x as T == y",
        "#t as T .. s",
        "a + b as T * c",
        "a as T + b * c",
        "a .. b as T .. c",
        "a as T < b",
        "f(x) as T + g(y as T) as T",
        "(a + b) as T * c as T",
        "- -x as T as T ^ -y as T",
    ];
    for source in sources {
        let erased = source.replace(" as T", "");
        assert_eq!(without_casts(&tree(source)), tree(&erased), "{source}");
    }
}

#[test]
fn a_cast_takes_type_arguments_only_when_they_close() {
    assert_eq!(tree("x as Box<T>"), "(as x Box<T>)");
    assert_eq!(tree("x as Box<Box<T>> == y"), "(== (as x Box<Box<T>>) y)");
    assert_eq!(tree("x as integer < y"), "(< (as x integer) y)");
    assert_eq!(tree("x as integer < 10"), "(< (as x integer) 10)");
}

#[test]
fn parses_a_cast_to_a_function_type() {
    assert_eq!(
        tree("x as (a: number) -> string"),
        "(as x (a: number) -> string)"
    );
}

#[test]
fn casts_work_inside_arguments_and_tables() {
    assert_eq!(tree("f(x as T, y)"), "(call f (as x T) y)");
    assert_eq!(
        tree("{ a = x as T, y as U }"),
        "(table (= a (as x T)) (as y U))"
    );
}

#[test]
fn as_on_the_next_line_is_a_name() {
    assert_eq!(
        program("local x = y\nas = 5\nlocal z = x\r\nas.b = 1"),
        [
            "(local x = y)",
            "(assign as = 5)",
            "(local z = x)",
            "(assign (. as b) = 1)"
        ]
    );
}

#[test]
fn as_stays_a_name() {
    assert_eq!(
        program("local as = 1\nprint(as)\nlocal y = as as number"),
        [
            "(local as = 1)",
            "(call print as)",
            "(local y = (as as number))"
        ]
    );
}

#[test]
fn reports_a_missing_type() {
    assert_eq!(
        errors("local x: = 1"),
        [(ParseErrorKind::ExpectedType, "=")]
    );
    assert_eq!(
        errors("local x = y as"),
        [(ParseErrorKind::ExpectedType, "")]
    );
    assert_eq!(errors("type X = 1"), [(ParseErrorKind::ExpectedType, "1")]);
    assert_eq!(
        errors("local function f(a: ) end"),
        [(ParseErrorKind::ExpectedType, ")")]
    );
}

#[test]
fn reports_unclosed_types() {
    assert_eq!(
        errors("local x: Box<T = 1"),
        [(ParseErrorKind::ExpectedToken(TokenKind::Greater), "=")]
    );
    assert_eq!(
        errors("local x: {number = 1"),
        [(ParseErrorKind::ExpectedToken(TokenKind::RightBrace), "=")]
    );
    assert_eq!(
        errors("local x: (number = 1"),
        [(ParseErrorKind::ExpectedToken(TokenKind::RightParen), "=")]
    );
}

#[test]
fn reports_a_second_indexer() {
    assert_eq!(
        errors("type T = { [string]: number, [integer]: string }"),
        [(ParseErrorKind::MultipleIndexers, "[")]
    );
}

#[test]
fn named_types_in_parentheses_need_an_arrow() {
    assert_eq!(
        errors("local x: (a: number) = 1"),
        [(ParseErrorKind::ExpectedToken(TokenKind::Arrow), "=")]
    );
    assert_eq!(
        errors("function f(): (a: number) end"),
        [(ParseErrorKind::ExpectedToken(TokenKind::Arrow), "end")]
    );
}

#[test]
fn reports_a_missing_alias_value() {
    let source = "type Point";
    assert_eq!(
        parse_source(source).errors,
        vec![ParseError::new(
            ParseErrorKind::ExpectedToken(TokenKind::Equal),
            Span::new(source.len(), source.len())
        )]
    );
}

#[test]
fn deep_types_are_one_error_instead_of_a_stack_overflow() {
    let arrays = format!("type T = {}number{}", "{".repeat(1000), "}".repeat(1000));
    let groups = format!("type T = {}number{}", "(".repeat(1000), ")".repeat(1000));
    let functions = format!("type T = {}number", "() -> ".repeat(1000));
    let arguments = format!("type T = {}number{}", "Box<".repeat(1000), ">".repeat(1000));
    for source in [arrays, groups, functions, arguments] {
        let errors = parse_source(&source).errors;
        assert_eq!(errors.len(), 1, "{errors:?}");
        assert_eq!(errors[0].kind, ParseErrorKind::TooDeeplyNested);
    }
}
