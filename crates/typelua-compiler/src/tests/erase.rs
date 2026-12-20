use typelua_syntax::{lex, parse};

use crate::erase::erase;

fn erased(source: &str) -> String {
    let lexed = lex(source);
    let parsed = parse(&lexed.tokens, source);
    assert!(
        lexed.errors.is_empty() && parsed.errors.is_empty(),
        "errors for {source:?}: {:?} {:?}",
        lexed.errors,
        parsed.errors
    );
    let output = erase(&parsed.chunk, &lexed.tokens, source);
    assert_eq!(
        output.matches('\n').count(),
        source.matches('\n').count(),
        "line count changed for {source:?}"
    );

    let lexed = lex(&output);
    let parsed = parse(&lexed.tokens, &output);
    assert!(
        lexed.errors.is_empty() && parsed.errors.is_empty(),
        "output {output:?} has errors: {:?} {:?}",
        lexed.errors,
        parsed.errors
    );
    assert_eq!(
        erase(&parsed.chunk, &lexed.tokens, &output),
        output,
        "types left in the output"
    );
    output
}

#[test]
fn keeps_lua_unchanged() {
    let source = concat!(
        "local <const> width, height = 80, 24\n",
        "local function area(w, h) return w * h end\n",
        "print(area(width, height))\n",
    );
    assert_eq!(erased(source), source);
}

#[test]
fn removes_the_type_of_a_local() {
    assert_eq!(erased("local x: number = 1"), "local x = 1");
}

#[test]
fn removes_the_type_after_an_attribute() {
    assert_eq!(
        erased("local x <const>: number, y: string = 1, 'a'"),
        "local x <const>, y = 1, 'a'"
    );
}

#[test]
fn removes_the_type_of_a_global() {
    assert_eq!(erased("global limit: integer = 10"), "global limit = 10");
}

#[test]
fn removes_types_from_a_function() {
    assert_eq!(
        erased("local function f(a: number, b: string): boolean return true end"),
        "local function f(a, b) return true end"
    );
}

#[test]
fn removes_the_type_of_varargs() {
    assert_eq!(
        erased("function f(...: number) end function g(...args: string) end"),
        "function f(...) end function g(...args) end"
    );
}

#[test]
fn removes_generics() {
    assert_eq!(
        erased("function id<T>(x: T): T return x end"),
        "function id(x) return x end"
    );
}

#[test]
fn removes_types_from_an_anonymous_function() {
    assert_eq!(
        erased("local f = function<T: Shape>(x: T): (T, string) end"),
        "local f = function(x) end"
    );
}

#[test]
fn removes_type_arguments_that_touch_the_next_token() {
    assert_eq!(erased("local x: Box<T>= 1"), "local x= 1");
    assert_eq!(
        erased("local x: Box<Box<T>> = f() as Box<Box<T>>"),
        "local x = f() "
    );
}

#[test]
fn removes_a_cast() {
    assert_eq!(erased("local x = f() as string"), "local x = f() ");
}

#[test]
fn removes_a_cast_inside_an_expression() {
    assert_eq!(erased("print(a as number + 1)"), "print(a  + 1)");
}

#[test]
fn removes_a_type_alias() {
    assert_eq!(
        erased("type Point = { x: number }\nlocal p = 1"),
        "\nlocal p = 1"
    );
}

#[test]
fn removes_an_exported_alias() {
    assert_eq!(erased("export type Id = string\nreturn 1"), "\nreturn 1");
}

#[test]
fn keeps_the_line_breaks_of_removed_text() {
    let source = concat!(
        "type Point = {\n",
        "  x: number,\n",
        "  y: number,\n",
        "}\n",
        "local p: Point = { x = 1, y = 2 }\n",
    );
    assert_eq!(erased(source), "\n\n\n\nlocal p = { x = 1, y = 2 }\n");
}

#[test]
fn keeps_windows_line_breaks() {
    assert_eq!(
        erased("type A = {\r\n  x: number\r\n}\r\nlocal a = 1"),
        "\r\n\r\n\r\nlocal a = 1"
    );
}

#[test]
fn a_removed_alias_does_not_join_its_neighbours() {
    // Without the `;` Lua would read `g(h)()`.
    assert_eq!(
        erased("local f = g\ntype X = number\n(h)()"),
        "local f = g\n;\n(h)()"
    );
}

#[test]
fn a_removed_cast_does_not_join_the_next_statement() {
    assert_eq!(
        erased("local f = g as Callback\n(h)()"),
        "local f = g ;\n(h)()"
    );
}

#[test]
fn a_cast_before_a_closing_parenthesis_needs_nothing() {
    assert_eq!(erased("f((a as T))(b)"), "f((a ))(b)");
}

#[test]
fn removes_types_in_nested_functions() {
    let source = concat!(
        "local function outer(a: number)\n",
        "  return function(b: number): number\n",
        "    return (a + b) as number\n",
        "  end\n",
        "end\n",
    );
    let expected = concat!(
        "local function outer(a)\n",
        "  return function(b)\n",
        "    return (a + b) \n",
        "  end\n",
        "end\n",
    );
    assert_eq!(erased(source), expected);
}
