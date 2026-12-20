use super::{errors, expression_errors, expression_helps, passes, type_after, type_of};

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn arithmetic_on_integers_gives_an_integer() {
    for operator in ["+", "-", "*", "//", "%"] {
        assert_eq!(type_of(&format!("i {operator} 2")), "integer");
        assert_eq!(type_of(&format!("i {operator} n")), "number");
        assert_eq!(type_of(&format!("1.5 {operator} i")), "number");
    }
}

#[test]
fn division_and_power_give_a_number() {
    assert_eq!(type_of("i / 2"), "number");
    assert_eq!(type_of("4 / 2"), "number");
    assert_eq!(type_of("i ^ 2"), "number");
    assert_eq!(type_of("n ^ n"), "number");
}

#[test]
fn a_union_of_numbers_is_a_number_operand() {
    assert_eq!(type_of("either + 1"), "number");
    assert_eq!(type_of("-either"), "number");
}

#[test]
fn arithmetic_needs_numbers() {
    assert_eq!(
        expression_errors("s + 1"),
        ["s: cannot use `+` on `string`"]
    );
    assert_eq!(
        expression_errors("b * point"),
        [
            "b: cannot use `*` on `boolean`",
            "point: cannot use `*` on `{ x: number }`"
        ]
    );
    assert_eq!(
        expression_errors("1 - nil"),
        ["nil: cannot use `-` on `nil`"]
    );
    assert_eq!(
        expression_errors("f / 2"),
        ["f: cannot use `/` on `() -> ()`"]
    );
}

#[test]
fn arithmetic_on_a_string_suggests_tonumber() {
    assert_eq!(
        expression_helps("'10' + 1"),
        ["convert the value with `tonumber(...)`"]
    );
}

#[test]
fn an_operand_that_can_be_nil_gets_help() {
    assert_eq!(
        expression_errors("maybe + 1"),
        ["maybe: cannot use `+` on `number?`"]
    );
    assert_eq!(
        expression_helps("maybe + 1"),
        ["this value can be `nil`; check for `nil` first"]
    );
}

#[test]
fn an_error_in_an_operand_is_reported_once() {
    assert_eq!(
        expression_errors("(s + 1) * 2 - missing"),
        [
            "s: cannot use `+` on `string`",
            "missing: undefined variable `missing`"
        ]
    );
}

#[test]
fn any_takes_every_operator_and_its_result_fits_everything() {
    for expression in ["a + 1", "1 - a", "-a", "a .. 's'", "a & 1", "~a", "#a"] {
        passes(&format!("local a: any\nlocal probe: never = {expression}"));
    }
}

#[test]
fn unknown_allows_no_arithmetic() {
    assert_eq!(
        expression_errors("u + 1"),
        ["u: cannot use `+` on `unknown`"]
    );
    assert_eq!(
        expression_helps("u .. 'a'"),
        ["check the type with `type(...)` first, or cast the value with `as`"]
    );
    assert_eq!(expression_errors("#u"), ["u: cannot use `#` on `unknown`"]);
}

#[test]
fn unknown_can_be_compared_and_negated() {
    assert_eq!(expression_errors("u == 1"), none());
    assert_eq!(expression_errors("u ~= nil"), none());
    assert_eq!(expression_errors("not u"), none());
    assert_eq!(expression_errors("u and u or u"), none());
}

#[test]
fn negation_keeps_the_type() {
    assert_eq!(type_of("-i"), "integer");
    assert_eq!(type_of("-n"), "number");
    assert_eq!(type_of("- -1"), "integer");
    assert_eq!(expression_errors("-s"), ["s: cannot use `-` on `string`"]);
}

#[test]
fn bitwise_operators_need_integers() {
    for operator in ["&", "|", "~", "<<", ">>"] {
        assert_eq!(type_of(&format!("i {operator} 1")), "integer");
    }
    assert_eq!(type_of("~i"), "integer");
    assert_eq!(
        expression_errors("n & 1"),
        ["n: cannot use `&` on `number`"]
    );
    assert_eq!(
        expression_helps("1 << 2.0"),
        ["bitwise operators need `integer` values"]
    );
    assert_eq!(expression_errors("~s"), ["s: cannot use `~` on `string`"]);
}

#[test]
fn concatenation_takes_strings_and_numbers() {
    assert_eq!(type_of("s .. s"), "string");
    assert_eq!(type_of("s .. i .. n"), "string");
    assert_eq!(type_of("1 .. 2"), "string");
    assert_eq!(type_of("state .. '!'"), "string");
}

#[test]
fn concatenation_of_other_values_suggests_tostring() {
    assert_eq!(
        expression_errors("s .. b"),
        ["b: cannot use `..` on `boolean`"]
    );
    assert_eq!(
        expression_helps("s .. b"),
        ["convert the value with `tostring(...)`"]
    );
    assert_eq!(
        expression_errors("nil .. s"),
        ["nil: cannot use `..` on `nil`"]
    );
    assert_eq!(
        expression_helps("'n = ' .. maybe"),
        ["this value can be `nil`; check for `nil` first"]
    );
}

#[test]
fn ordering_compares_two_numbers_or_two_strings() {
    for operator in ["<", "<=", ">", ">="] {
        assert_eq!(type_of(&format!("i {operator} n")), "boolean");
        assert_eq!(type_of(&format!("s {operator} 'a'")), "boolean");
    }
    assert_eq!(type_of("a < 1"), "boolean");
}

#[test]
fn ordering_of_other_values_is_an_error() {
    assert_eq!(
        expression_errors("i < s"),
        ["i < s: cannot compare `integer` with `string`"]
    );
    assert_eq!(
        expression_errors("b >= b"),
        ["b >= b: cannot compare `boolean` with `boolean`"]
    );
    assert_eq!(
        expression_errors("maybe < 1"),
        ["maybe < 1: cannot compare `number?` with `integer`"]
    );
}

#[test]
fn equality_gives_a_boolean() {
    assert_eq!(type_of("i == n"), "boolean");
    assert_eq!(type_of("s ~= 'a'"), "boolean");
    assert_eq!(type_of("not s"), "boolean");
}

#[test]
fn values_that_share_no_type_cannot_be_equal() {
    assert_eq!(
        expression_errors("i == s"),
        ["i == s: cannot compare `integer` with `string`"]
    );
    assert_eq!(
        expression_errors("b ~= 1"),
        ["b ~= 1: cannot compare `boolean` with `integer`"]
    );
    assert_eq!(
        expression_errors("point == f"),
        ["point == f: cannot compare `{ x: number }` with `() -> ()`"]
    );
}

#[test]
fn comparing_with_nil_is_always_fine() {
    assert_eq!(expression_errors("i == nil"), none());
    assert_eq!(expression_errors("nil ~= point"), none());
    assert_eq!(expression_errors("maybe == nil"), none());
}

#[test]
fn nil_alone_does_not_make_two_types_comparable() {
    assert_eq!(
        errors("local x: integer?, y: string?\nlocal r = x == y"),
        ["x == y: cannot compare `integer?` with `string?`"]
    );
    passes("local x: integer?, y: number?\nlocal r = x == y");
}

#[test]
fn a_literal_is_shown_as_a_string_next_to_other_types() {
    assert_eq!(
        expression_errors("i == '8080'"),
        ["i == '8080': cannot compare `integer` with `string`"]
    );
}

#[test]
fn tables_and_functions_can_be_compared_with_their_kind() {
    assert_eq!(expression_errors("point == list"), none());
    assert_eq!(expression_errors("f ~= f"), none());
    assert_eq!(expression_errors("a == point"), none());
}

#[test]
fn a_string_is_a_literal_in_a_comparison() {
    assert_eq!(expression_errors("state == 'on'"), none());
    assert_eq!(expression_errors("s == 'anything'"), none());
    assert_eq!(
        expression_errors("state == 'onn'"),
        ["state == 'onn': cannot compare `\"on\" | \"off\"` with `\"onn\"`"]
    );
    assert_eq!(
        expression_errors("('of') ~= state"),
        ["('of') ~= state: cannot compare `\"of\"` with `\"on\" | \"off\"`"]
    );
}

#[test]
fn length_works_on_strings_and_sequences() {
    assert_eq!(type_of("#s"), "integer");
    assert_eq!(type_of("#'abc'"), "integer");
    assert_eq!(type_of("#list"), "integer");
    assert_eq!(type_of("#state"), "integer");
}

#[test]
fn length_of_other_values_is_an_error() {
    assert_eq!(expression_errors("#i"), ["i: cannot use `#` on `integer`"]);
    assert_eq!(
        expression_errors("#map"),
        ["map: cannot use `#` on `{ [string]: number }`"]
    );
    assert_eq!(
        expression_errors("#point"),
        ["point: cannot use `#` on `{ x: number }`"]
    );
}

#[test]
fn an_alias_is_looked_through() {
    passes(concat!(
        "type Id = integer\ntype Names = {string}\n",
        "global id: Id, names: Names\n",
        "local next: integer = id + 1\n",
        "local count: integer = #names\n",
        "local same: boolean = id == 2\n",
    ));
}

#[test]
fn a_numeric_loop_counts_in_integers_or_numbers() {
    assert_eq!(
        errors("for i = 1, 10 do local s: string = i end"),
        ["i: expected `string`, found `integer`"]
    );
    assert_eq!(
        errors("for i = 1, 10.5, 2 do local s: string = i end"),
        ["i: expected `string`, found `integer`"]
    );
    assert_eq!(
        errors("for i = 1.0, 10 do local s: string = i end"),
        ["i: expected `string`, found `number`"]
    );
    assert_eq!(
        errors("for i = 1, 10, 0.5 do local s: string = i end"),
        ["i: expected `string`, found `number`"]
    );
}

#[test]
fn the_bounds_of_a_numeric_loop_are_numbers() {
    assert_eq!(
        errors("for i = 'a', true, nil do end"),
        [
            "'a': expected `number`, found `string`",
            "true: expected `number`, found `boolean`",
            "nil: expected `number`, found `nil`"
        ]
    );
}

#[test]
fn an_integer_variable_with_a_number_result_gets_help() {
    assert_eq!(
        errors("local elapsed = 0\nlocal dt: number = 0.5\nelapsed = elapsed + dt"),
        ["elapsed + dt: expected `integer`, found `number`"]
    );
}

const VECTOR: &str = concat!(
    "type Vector = {\n",
    "  x: number,\n",
    "  __add: (a: Vector, b: Vector) -> Vector,\n",
    "  __mul: (a: Vector | number, b: Vector | number) -> Vector,\n",
    "  __unm: (a: Vector) -> Vector,\n",
    "  __lt: (a: Vector, b: Vector) -> boolean,\n",
    "  __len: (a: Vector) -> number,\n",
    "  __concat: (a: Vector | string, b: Vector | string) -> string,\n",
    "}\n",
    "local v = {} as Vector\n",
);

#[test]
fn an_operator_calls_the_metamethod_of_a_table() {
    assert_eq!(type_after(VECTOR, "v + v"), "Vector");
    assert_eq!(type_after(VECTOR, "2 * v"), "Vector");
    assert_eq!(type_after(VECTOR, "-v"), "Vector");
    assert_eq!(type_after(VECTOR, "#v"), "number");
    assert_eq!(type_after(VECTOR, "'v = ' .. v"), "string");
}

#[test]
fn an_ordering_calls_lt_and_gives_a_boolean() {
    assert_eq!(type_after(VECTOR, "v < v"), "boolean");
    assert_eq!(type_after(VECTOR, "v > v"), "boolean");
    assert_eq!(
        errors(&format!("{VECTOR}local a = 1 > v")),
        ["1: expected `Vector`, found `integer`"]
    );
    assert_eq!(
        errors(&format!("{VECTOR}local a = v <= v")),
        ["v <= v: cannot compare `Vector` with `Vector`"]
    );
}

#[test]
fn a_metamethod_checks_its_operands() {
    assert_eq!(
        errors(&format!("{VECTOR}local a = v + 1")),
        ["1: expected `Vector`, found `integer`"]
    );
    assert_eq!(
        errors(&format!("{VECTOR}local a: string = v + v")),
        ["v + v: expected `string`, found `Vector`"]
    );
}

#[test]
fn a_table_without_the_metamethod_takes_no_operator() {
    assert_eq!(
        errors(&format!("{VECTOR}local a = v - 1")),
        ["v: cannot use `-` on `Vector`"]
    );
    assert_eq!(
        errors("local map: { [string]: (a: any, b: any) -> number } = {}\nlocal a = map + 1"),
        ["map: cannot use `+` on `{ [string]: (any, any) -> number }`"]
    );
}
