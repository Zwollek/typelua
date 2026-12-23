use super::{errors, helps, passes, type_after};

#[test]
fn literals_have_their_types() {
    passes("local a: nil = nil");
    passes("local b: boolean, c: boolean = true, false");
    passes("local i: integer = 1");
    passes("local n: number = 1.5");
    passes("local s: string = 'a'");
}

#[test]
fn a_value_must_fit_the_annotation() {
    assert_eq!(
        errors("local x: number = 'a'"),
        ["'a': expected `number`, found `string`"]
    );
    assert_eq!(
        errors("local x: string, y: boolean = 1, nil"),
        [
            "1: expected `string`, found `integer`",
            "nil: expected `boolean`, found `nil`"
        ]
    );
}

#[test]
fn an_integer_fits_a_number_but_not_the_other_way() {
    passes("local n: number = 1");
    assert_eq!(
        errors("local i: integer = 1.0"),
        ["1.0: expected `integer`, found `number`"]
    );
}

#[test]
fn numerals_with_a_fraction_or_an_exponent_are_numbers() {
    for float in ["1.0", ".5", "3.", "1e2", "1E-2", "0x.8", "0x1p4", "0xA.8P1"] {
        assert_eq!(
            errors(&format!("local i: integer = {float}")),
            [format!("{float}: expected `integer`, found `number`")]
        );
    }
    for integer in ["0", "42", "0xff", "0XA", "0xe", "9223372036854775807"] {
        passes(&format!("local i: integer = {integer}"));
    }
}

#[test]
fn a_decimal_integer_that_does_not_fit_is_a_number() {
    assert_eq!(
        errors("local i: integer = 9223372036854775808"),
        ["9223372036854775808: expected `integer`, found `number`"]
    );
    // Hexadecimal integers wrap around instead.
    passes("local i: integer = 0xffffffffffffffffff");
}

#[test]
fn a_local_takes_the_type_of_its_value() {
    assert_eq!(
        errors("local x = 1\nlocal s: string = x"),
        ["x: expected `string`, found `integer`"]
    );
    assert_eq!(
        errors("local s = 'a'\nlocal b = true\nlocal n: number = s\nlocal m: number = b"),
        [
            "s: expected `number`, found `string`",
            "b: expected `number`, found `boolean`"
        ]
    );
}

#[test]
fn a_parenthesized_value_is_checked_like_the_value() {
    assert_eq!(
        errors("local x: number = ('a')"),
        ["('a'): expected `number`, found `string`"]
    );
    passes("local x: number = ((1))");
}

#[test]
fn the_value_is_read_before_the_name_is_declared() {
    assert_eq!(
        errors("local x = 'a'\ndo local x: number = x end"),
        ["x: expected `number`, found `string`"]
    );
}

#[test]
fn an_assignment_must_fit_the_variable() {
    assert_eq!(
        errors("local x: number = 1\nx = 'a'"),
        ["'a': expected `number`, found `string`"]
    );
    assert_eq!(
        errors("local a: string, b: boolean = 'a', true\na, b = 1, 2"),
        [
            "1: expected `string`, found `integer`",
            "2: expected `boolean`, found `integer`"
        ]
    );
    passes("local x: number = 1\nx = 2\nx = 2.5");
}

#[test]
fn a_mismatched_assignment_to_an_inferred_variable_gets_help() {
    let source = "local elapsed = 0\nelapsed = 0.5";
    assert_eq!(errors(source), ["0.5: expected `integer`, found `number`"]);
    assert_eq!(
        helps(source),
        ["declare `elapsed` with a type that accepts both: `elapsed: number`"]
    );
    assert_eq!(
        helps("local name = 'a'\nname = nil\nname = 1"),
        [
            "declare `name` with a type that accepts both: `name: string?`",
            "declare `name` with a type that accepts both: `name: integer | string`"
        ]
    );
}

#[test]
fn an_annotated_variable_gets_no_help() {
    assert_eq!(helps("local x: integer = 0\nx = 0.5"), Vec::<String>::new());
}

#[test]
fn a_global_is_typed_like_a_local() {
    assert_eq!(
        errors("global limit: integer = 1.5\nglobal name = 'a'\nname = 1"),
        [
            "1.5: expected `integer`, found `number`",
            "1: expected `string`, found `integer`"
        ]
    );
}

#[test]
fn the_first_assignment_gives_a_local_its_type() {
    assert_eq!(
        errors("local x\nx = 1\nx = 'a'"),
        ["'a': expected `integer`, found `string`"]
    );
    assert_eq!(
        helps("local x\nx = 1\nx = 'a'"),
        ["declare `x` with a type that accepts both: `x: integer | string`"]
    );
}

#[test]
fn a_nil_value_waits_for_the_first_assignment_too() {
    passes("local x = nil\nx = 'a'\nlocal s: string = x");
    passes("local x\nx = nil\nx = 1\nlocal i: integer = x");
}

#[test]
fn an_assignment_in_a_branch_gives_the_type_for_the_rest() {
    assert_eq!(
        errors("local x\nif true then x = 1 else x = 'a' end\nlocal b: boolean = x"),
        [
            "'a': expected `integer`, found `string`",
            "x: expected `boolean`, found `integer`"
        ]
    );
}

#[test]
fn reading_a_local_before_it_has_a_type_is_an_error() {
    let source = "local x\nprint(x)\nprint(x)\nx = 1";
    assert_eq!(errors(source), ["x: type of `x` is not known yet"]);
    assert_eq!(
        helps(source),
        ["assign a value first, or declare the type, like `x: number?`"]
    );
}

#[test]
fn an_untyped_local_needs_a_value_on_every_path() {
    let flag = "local flag: boolean = true\nlocal x\n";
    passes(&format!(
        "{flag}if flag then x = 1 else x = 2 end\nprint(x + 1)"
    ));
    passes("local ok, message\nok, message = pcall(print)\nprint(ok, message)");
    let one_branch = format!("{flag}if flag then x = 1 end\nprint(x + 1)");
    assert_eq!(
        errors(&one_branch),
        ["x: variable `x` is used before it is assigned"]
    );
    assert_eq!(
        helps(&one_branch),
        ["assign a value first, or declare it as `x: integer?`"]
    );
    assert_eq!(
        errors("local flag: boolean = true\nlocal x = nil\nif flag then x = 'a' end\nprint(x)"),
        ["x: variable `x` is used before it is assigned"]
    );
    assert_eq!(
        errors("local x\nlocal function set() x = 1 end\nprint(x)"),
        ["x: variable `x` is used before it is assigned"]
    );
}

#[test]
fn values_are_read_before_targets_get_their_types() {
    assert_eq!(
        errors("local a, b\na, b = 1, a"),
        ["a: type of `a` is not known yet"]
    );
}

#[test]
fn an_annotated_local_needs_no_value() {
    passes("local x: number\nx = 1\nlocal n: number = x");
}

#[test]
fn a_constant_without_a_value_is_nil() {
    assert_eq!(
        errors("local x <const> = nil\nlocal n: number = x"),
        ["x: expected `number`, found `nil`"]
    );
}

#[test]
fn a_typed_local_without_a_value_is_not_read_before_an_assignment() {
    passes("local x: number\nx = 1\nlocal n: number = x");
    passes("local x: number?\nlocal n: number? = x");
    passes("local x: any\nlocal n: number = x");
    passes("global x: number\nlocal n: number = x");
    assert_eq!(
        errors("local x: number\nlocal n: number = x"),
        ["x: variable `x` is used before it is assigned"]
    );
    assert_eq!(
        helps("local x: number\nprint(x)"),
        ["assign a value first, or declare it as `x: number?`"]
    );
}

#[test]
fn a_typed_local_needs_a_value_on_every_path() {
    let flag = "local flag: boolean = true\nlocal x: number\n";
    passes(&format!(
        "{flag}if flag then x = 1 else x = 2 end\nprint(x)"
    ));
    passes(&format!(
        "{flag}if flag then x = 1 else error('no') end\nprint(x)"
    ));
    assert_eq!(
        errors(&format!("{flag}if flag then x = 1 end\nprint(x)")),
        ["x: variable `x` is used before it is assigned"]
    );
    assert_eq!(
        errors(&format!("{flag}if flag then print(x) end\nx = 1")),
        ["x: variable `x` is used before it is assigned"]
    );
}

#[test]
fn a_typed_local_can_be_assigned_by_a_loop_or_a_later_function() {
    passes("local x: number\nfor i = 1, 3 do x = i end\nprint(x)");
    passes(concat!(
        "local odd: (n: integer) -> boolean\n",
        "local function even(n: integer): boolean\n",
        "  if n == 0 then return true end\n",
        "  return odd(n - 1)\n",
        "end\n",
        "function odd(n) return n ~= 0 and even(n - 1) end\n",
    ));
    assert_eq!(
        errors("local x: number\nlocal function f() return x end"),
        ["x: variable `x` is used before it is assigned"]
    );
}

#[test]
fn a_goto_that_skips_an_assignment_leaves_a_typed_local_unassigned() {
    assert_eq!(
        errors("local x: number\ngoto skip\nx = 1\n::skip::\nprint(x)"),
        ["x: variable `x` is used before it is assigned"]
    );
    assert_eq!(
        errors("local x: number\n::top::\nprint(x)"),
        ["x: variable `x` is used before it is assigned"]
    );
    passes("local x: number\nx = 1\n::again::\nif x < 3 then x = x + 1 goto again end");
}

#[test]
fn a_cast_gives_the_written_type() {
    passes("local x = 1.5 as integer\nlocal n: integer = x");
    assert_eq!(
        errors("local x = 'a' as any as number\nlocal s: string = x"),
        ["x: expected `string`, found `number`"]
    );
    assert_eq!(
        errors("local x = y as number"),
        ["y: undefined variable `y`"]
    );
}

#[test]
fn a_cast_needs_one_type_to_fit_the_other() {
    passes("local n: number? = 1\nlocal i = n as integer");
    passes("type Shape = 'circle' | 'square'\nlocal s = 'circle' as Shape");
    assert_eq!(
        errors("local x = 'a' as number"),
        ["'a' as number: cannot cast `string` to `number`"]
    );
    assert_eq!(
        errors("type Shape = 'circle' | 'square'\nlocal s = 'circl' as Shape"),
        ["'circl' as Shape: cannot cast `\"circl\"` to `Shape`"]
    );
    assert_eq!(
        helps("local x = true as string"),
        ["when this is meant, cast to `any` first: `as any as string`"]
    );
}

#[test]
fn a_cast_checks_the_fields_of_a_table_it_is_given() {
    let point = "type Point = { x: number, y: number }\n";
    passes(&format!("{point}local p = {{ x = 1 }} as Point"));
    assert_eq!(
        errors(&format!("{point}local p = {{ x = 'a' }} as Point")),
        ["'a': expected `number`, found `string`"]
    );
    assert_eq!(
        errors(&format!("{point}local p = {{ z = 1 }} as Point")),
        ["z: no field `z` in `Point`"]
    );
}

#[test]
fn any_fits_everything_both_ways() {
    passes("local a: any = 1\nlocal s: string = a\nlocal n: number = a\na = 'x'");
}

#[test]
fn unknown_takes_everything_and_fits_nothing() {
    passes("local u: unknown = 1\nu = 'a'\nlocal v: unknown = u\nlocal a: any = u");
    assert_eq!(
        errors("local u: unknown = 1\nlocal n: number = u"),
        ["u: expected `number`, found `unknown`"]
    );
}

#[test]
fn never_fits_everything_and_takes_nothing() {
    assert_eq!(
        errors("local n: never = 1"),
        ["1: expected `never`, found `integer`"]
    );
    passes("global n: never\nlocal s: string = n");
}

#[test]
fn a_union_takes_each_of_its_members() {
    passes("local x: number | string = 1\nx = 'a'\nx = 2.5");
    assert_eq!(
        errors("local x: number | string = true"),
        ["true: expected `number | string`, found `boolean`"]
    );
}

#[test]
fn a_union_fits_only_what_takes_every_member() {
    passes("local x: integer | string = 1\nlocal y: number | string | nil = x");
    assert_eq!(
        errors("global x: number | string\nlocal n: number = x"),
        ["x: expected `number`, found `number | string`"]
    );
}

#[test]
fn an_optional_type_takes_nil() {
    passes("local x: number? = nil\nx = 1");
    assert_eq!(
        errors("local x: number?\nlocal n: number = x"),
        ["x: expected `number`, found `number?`"]
    );
}

#[test]
fn a_string_literal_type_takes_only_its_text() {
    passes("local s: \"open\" | \"closed\" = \"open\"\ns = 'closed'\ns = [[open]]");
    assert_eq!(
        errors("local s: \"open\" | \"closed\" = \"opne\""),
        ["\"opne\": expected `\"open\" | \"closed\"`, found `\"opne\"`"]
    );
    passes("type State = \"on\" | \"off\"\nlocal s: State = 'on'\nlocal t: string = s");
}

#[test]
fn a_string_variable_does_not_fit_a_literal_type() {
    assert_eq!(
        errors("local s = 'open'\nlocal t: \"open\" = s"),
        ["s: expected `\"open\"`, found `string`"]
    );
}

#[test]
fn unions_are_simplified() {
    assert_eq!(
        errors("local x: integer | number | integer = 'a'"),
        ["'a': expected `number`, found `string`"]
    );
    assert_eq!(
        errors("local x: \"a\" | string | nil = 1"),
        ["1: expected `string?`, found `integer`"]
    );
    assert_eq!(
        errors("local x: (number | nil)? | (string | number) = true"),
        ["true: expected `(number | string)?`, found `boolean`"]
    );
    passes("local x: number | any = true\nlocal y: unknown | string = true");
}

#[test]
fn types_are_printed_as_they_are_written() {
    let printed = [
        ("{number}", "{number}"),
        ("{ [integer]: string }", "{string}"),
        ("{}", "{}"),
        ("{ x: number, y: string? }", "{ x: number, y: string? }"),
        ("{ [string]: boolean }", "{ [string]: boolean }"),
        (
            "{ n: integer; [integer]: any }",
            "{ n: integer, [integer]: any }",
        ),
        ("() -> ()", "() -> ()"),
        (
            "(a: number, string) -> boolean",
            "(number, string) -> boolean",
        ),
        (
            "(...any) -> (number, string)",
            "(...any) -> (number, string)",
        ),
        (
            "(string, ...number) -> (...string)",
            "(string, ...number) -> (...string)",
        ),
        ("(() -> number)?", "(() -> number)?"),
        ("(() -> number) | string", "string | (() -> number)"),
        ("() -> number | string", "() -> number | string"),
        ("() -> () -> string?", "() -> () -> string?"),
        ("<T>(T, {T}) -> T?", "<T>(T, {T}) -> T?"),
        ("{{string}?}", "{{string}?}"),
    ];
    for (written, expected) in printed {
        assert_eq!(
            errors(&format!("local x: {written} = 1")),
            [format!("1: expected `{expected}`, found `integer`")],
            "for {written}"
        );
    }
}

#[test]
fn an_alias_is_printed_by_its_name() {
    assert_eq!(
        errors("type Point = { x: number, y: number }\nlocal p: Point = 1\nlocal q: {Point}? = 2"),
        [
            "1: expected `Point`, found `integer`",
            "2: expected `{Point}?`, found `integer`"
        ]
    );
    assert_eq!(
        errors("type Box<T> = { value: T }\nlocal b: Box<{string}> = 1"),
        ["1: expected `Box<{string}>`, found `integer`"]
    );
}

#[test]
fn an_alias_stands_for_its_type() {
    passes("type Id = integer\nlocal a: Id = 1\nlocal n: number = a\nlocal b: Id = a");
    assert_eq!(
        errors("type Id = integer\nlocal a: Id = 'x'"),
        ["'x': expected `Id`, found `string`"]
    );
    passes("type A = B\ntype B = string?\nlocal a: A = nil\nlocal b: B = a");
}

#[test]
fn an_alias_is_visible_in_its_whole_block() {
    passes("local a: Id = 1\ntype Id = integer");
    passes(
        "type Tree = { value: number, children: {Tree}? }\ntype A = { b: B? }\ntype B = { a: A }",
    );
    passes("local function f(): Inner type Inner = number return 1 end");
}

#[test]
fn an_alias_is_not_visible_outside_its_block() {
    assert_eq!(
        errors("do type Id = integer end\nlocal a: Id = 1"),
        ["Id: unknown type `Id`"]
    );
    passes("type Id = string\ndo type Id = integer local a: Id = 1 end\nlocal b: Id = 'a'");
}

#[test]
fn types_and_values_have_separate_names() {
    passes("type Point = { x: number }\nlocal Point = 1\nlocal p: integer = Point");
    assert_eq!(
        errors("type Point = integer\nprint(Point)"),
        ["Point: undefined variable `Point`"]
    );
}

#[test]
fn reports_an_unknown_type_once() {
    assert_eq!(
        errors("local x: Missing = 1\nlocal y: number = x\nx = 'a'"),
        ["Missing: unknown type `Missing`"]
    );
    assert_eq!(
        errors("type T = { a: Missing, b: {Other} }"),
        [
            "Missing: unknown type `Missing`",
            "Other: unknown type `Other`"
        ]
    );
}

#[test]
fn reports_a_duplicate_type() {
    assert_eq!(
        errors("type A = number\ntype A = string\nlocal a: A = 1"),
        ["A: duplicate type `A`"]
    );
}

#[test]
fn a_built_in_type_cannot_be_redefined() {
    assert_eq!(
        errors("type string = number\nlocal s: string = 'a'"),
        ["string: cannot redefine built-in type `string`"]
    );
}

#[test]
fn reports_a_type_that_refers_only_to_itself() {
    assert_eq!(
        errors("type A = A\nlocal a: A = 1"),
        ["A: type `A` refers to itself"]
    );
    assert_eq!(
        errors("type A = B?\ntype B = A | string\nlocal b: B = 1"),
        ["A: type `A` refers to itself"]
    );
}

#[test]
fn checks_the_number_of_type_arguments() {
    assert_eq!(
        errors("type Box<T> = { value: T }\nlocal a: Box = 1\nlocal b: Box<number, string> = 1"),
        [
            "Box: type `Box` takes 1 type argument, found 0",
            "Box<number, string>: type `Box` takes 1 type argument, found 2"
        ]
    );
    assert_eq!(
        errors("type Id = number\nlocal a: Id<string> = 1\nlocal b: number<string> = 1"),
        [
            "Id<string>: type `Id` takes 0 type arguments, found 1",
            "number<string>: type `number` takes 0 type arguments, found 1"
        ]
    );
}

#[test]
fn type_parameters_are_types_of_their_own() {
    passes(
        "type Pair<A, B> = { first: A, second: B }\nlocal function id<T>(x: T) local y: T = x end",
    );
    assert_eq!(
        errors("local function f<T, U>(x: T, y: U) x = y end"),
        ["y: expected `T`, found `U`"]
    );
    assert_eq!(
        errors("local function f<T>(x: T) local n: number = x end\nlocal y: T = 1"),
        ["x: expected `number`, found `T`", "T: unknown type `T`"]
    );
}

#[test]
fn reports_a_duplicate_field_in_a_table_type() {
    assert_eq!(
        errors("type P = { x: number, x: string }"),
        ["x: duplicate field `x`"]
    );
}

#[test]
fn a_parameter_needs_a_type() {
    let source = "local function f(a, b: number, ...) end";
    assert_eq!(
        errors(source),
        ["a: parameter needs a type", "...: parameter needs a type"]
    );
    assert_eq!(
        helps(source),
        [
            "add a type like `a: number`, or `a: any` to accept any value",
            "add a type like `...: number`, or `...: any` to accept any value"
        ]
    );
    assert_eq!(
        errors("local f = function(x) end\nlocal function g(...rest) end"),
        [
            "x: parameter needs a type",
            "...rest: parameter needs a type"
        ]
    );
}

#[test]
fn a_parameter_has_its_annotated_type() {
    assert_eq!(
        errors("local function f(a: number, s: string?)\n  local t: string = a\n  a = s\nend"),
        [
            "a: expected `string`, found `number`",
            "s: expected `number`, found `string?`"
        ]
    );
    passes("global M: any\nfunction M:f(x: any) local y: number = self end");
}

#[test]
fn an_undeclared_parameter_stays_quiet_in_the_body() {
    assert_eq!(
        errors("local function f(a) local n: number = a local s: string = a end"),
        ["a: parameter needs a type"]
    );
}

#[test]
fn global_star_names_are_any() {
    passes("global *\nlocal n: number = anything\nanything = 'a'");
}

#[test]
fn true_and_false_are_types() {
    passes("local yes: true = true\nlocal no: false = false\nlocal flag: boolean = yes");
    assert_eq!(
        errors("local yes: true = false"),
        ["false: expected `true`, found `false`"]
    );
    assert_eq!(
        errors("local b: boolean = true\nlocal no: false = b"),
        ["b: expected `false`, found `boolean`"]
    );
    assert_eq!(type_after("global both: true | false", "both"), "boolean");
}
