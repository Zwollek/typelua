use super::{errors, helps, passes, type_after};

#[test]
fn a_function_has_the_type_of_its_annotations() {
    assert_eq!(
        type_after(
            "local f = function(a: number, b: string?): boolean return true end",
            "f"
        ),
        "(number, string?) -> boolean"
    );
    assert_eq!(
        type_after(
            "local function f(...: string): (number, ...string) return 1 end",
            "f"
        ),
        "(...string) -> (number, ...string)"
    );
    assert_eq!(type_after("global function f() end", "f"), "() -> ()");
}

#[test]
fn results_are_inferred_from_the_returns() {
    assert_eq!(
        type_after("local function f(x: integer) return x, 'a' end", "f"),
        "(integer) -> (integer, string)"
    );
    assert_eq!(
        type_after("local f = function() return 1.5 end", "f"),
        "() -> number"
    );
}

#[test]
fn each_result_is_the_union_over_the_returns() {
    let source = "local function f(c: boolean)\n  if c then return 1 end\n  return 'a', true\nend";
    assert_eq!(
        type_after(source, "f"),
        "(boolean) -> (integer | string, boolean?)"
    );
}

#[test]
fn reaching_the_end_of_the_body_returns_nil() {
    assert_eq!(
        type_after(
            "local function f(c: boolean) if c then return 1 end end",
            "f"
        ),
        "(boolean) -> integer?"
    );
    assert_eq!(
        type_after(
            "local function f(c: boolean) if c then return 1 else return 2 end end",
            "f"
        ),
        "(boolean) -> integer"
    );
    assert_eq!(
        type_after("local function f(c: boolean) do return 'a' end end", "f"),
        "(boolean) -> string"
    );
}

#[test]
fn a_return_inside_a_nested_function_belongs_to_it() {
    let source =
        "local function outer()\n  local inner = function() return 1 end\n  return 'a'\nend";
    assert_eq!(type_after(source, "outer"), "() -> string");
}

#[test]
fn a_call_gives_the_first_result() {
    let source = "local function f(): (number, string) return 1, 'a' end";
    assert_eq!(type_after(source, "f()"), "number");
    assert_eq!(type_after(source, "(f())"), "number");
    assert_eq!(type_after("local function g() end", "g()"), "nil");
}

#[test]
fn arguments_must_fit_the_parameters() {
    assert_eq!(
        errors("local function f(a: number, b: string) end\nf('x', 2)"),
        [
            "'x': expected `number`, found `string`",
            "2: expected `string`, found `integer`"
        ]
    );
    passes("local function f(a: number, b: string) end\nf(1, 'x')");
}

#[test]
fn too_many_arguments_are_an_error() {
    assert_eq!(
        errors("local function f(a: number) end\nf(1, 2, 3)"),
        ["2: expected 1 argument, found 3"]
    );
    assert_eq!(
        errors("local function f() end\nf(nil)"),
        ["nil: expected 0 arguments, found 1"]
    );
}

#[test]
fn a_missing_argument_is_an_error_unless_nil_fits() {
    assert_eq!(
        errors("local function f(a: number, b: string) end\nf(1)"),
        ["f(1): expected 2 arguments, found 1"]
    );
    passes("local function f(a: number, b: string?, c: any) end\nf(1)\nf(1, 'x')\nf(1, nil, 2)");
    assert_eq!(
        errors("local function f(a: number, b: string?) end\nf()\nf(1, 'x', 2)"),
        [
            "f(): expected 1 to 2 arguments, found 0",
            "2: expected 1 to 2 arguments, found 3"
        ]
    );
}

#[test]
fn extra_arguments_go_to_the_vararg() {
    passes("local function f(a: string, ...: number) end\nf('x')\nf('x', 1, 2.5)");
    assert_eq!(
        errors("local function f(a: string, ...: number) end\nf('x', 1, 'y')\nf()"),
        [
            "'y': expected `number`, found `string`",
            "f(): expected at least 1 argument, found 0"
        ]
    );
}

#[test]
fn the_vararg_has_its_annotated_type() {
    let source = "local function f(...: string)\n  local first, second = ...\n  local n: number = first\n  local m: number = (...)\nend";
    assert_eq!(
        errors(source),
        [
            "first: expected `number`, found `string`",
            "(...): expected `number`, found `string`"
        ]
    );
}

#[test]
fn a_named_vararg_is_a_table_with_a_count() {
    assert_eq!(
        errors("local function f(...args: string) local probe: never = args end"),
        ["args: expected `never`, found `{ n: integer, [integer]: string }`"]
    );
}

#[test]
fn a_call_at_the_end_of_a_list_gives_all_its_results() {
    let source = "local function f(): (number, string) return 1, 'a' end\n";
    assert_eq!(
        errors(&format!("{source}local a: string, b: number = f()")),
        [
            "f(): expected `string`, found `number`",
            "f(): expected `number`, found `string`"
        ]
    );
    passes(&format!(
        "{source}local a, b = f()\nlocal n: number, s: string = a, b"
    ));
    passes(&format!(
        "{source}local x, a, b = true, f()\nlocal s: string = b"
    ));
}

#[test]
fn a_call_in_the_middle_of_a_list_gives_one_result() {
    let source = "local function f(): (number, string) return 1, 'a' end\n";
    assert_eq!(
        errors(&format!(
            "{source}local a, b = f(), true\nlocal s: string = b"
        )),
        ["b: expected `string`, found `boolean`"]
    );
}

#[test]
fn a_name_past_the_results_waits_for_its_type() {
    let source = "local function f() return 1 end\nlocal a, b = f()\nb = 'x'\nlocal s: string = b";
    passes(source);
}

#[test]
fn the_results_of_a_call_fill_the_arguments() {
    let source = "local function pair(): (number, string) return 1, 'a' end\nlocal function f(a: number, b: string) end\n";
    passes(&format!("{source}f(pair())"));
    assert_eq!(
        errors(&format!("{source}f(pair(), pair())")),
        ["pair(): expected `string`, found `number`"]
    );
    assert_eq!(
        errors(&format!("{source}f('x', pair())")),
        [
            "'x': expected `number`, found `string`",
            "pair(): expected `string`, found `number`"
        ]
    );
}

#[test]
fn results_past_the_parameters_are_dropped() {
    passes("local function pair() return 1, 'a' end\nlocal function f(a: number) end\nf(pair())");
}

#[test]
fn the_vararg_fills_the_arguments() {
    let source = "local function f(a: number, b: number) end\n";
    passes(&format!(
        "{source}local function g(...: number) f(...) f(1, ...) end"
    ));
    assert_eq!(
        errors(&format!(
            "{source}local function g(...: string) f(1, ...) end"
        )),
        ["...: expected `number`, found `string`"]
    );
}

#[test]
fn a_return_must_fit_the_result_type() {
    assert_eq!(
        errors("local function f(): number return 'a' end"),
        ["'a': expected `number`, found `string`"]
    );
    assert_eq!(
        errors("local function f(): (number, string) return 1, 2 end"),
        ["2: expected `string`, found `integer`"]
    );
    passes("local function f(): (number, string?) return 1 end");
}

#[test]
fn a_return_has_the_declared_number_of_values() {
    assert_eq!(
        errors("local function f(): number return 1, 2 end"),
        ["2: expected 1 result, found 2"]
    );
    assert_eq!(
        errors("local function f(): (number, string) return 1 end"),
        ["return 1: expected 2 results, found 1"]
    );
    assert_eq!(
        errors("local function f(): () return 1 end"),
        ["1: expected 0 results, found 1"]
    );
    passes("local function f(): (number, ...string) return 1, 'a', 'b' end");
}

#[test]
fn a_recursive_function_needs_a_result_type() {
    let source = "local function fact(n: integer)\n  if n <= 1 then return 1 end\n  return n * fact(n - 1)\nend";
    assert_eq!(
        errors(source),
        ["fact(n - 1): recursive function needs a result type"]
    );
    assert_eq!(
        helps(source),
        ["write the result type after the parameters, like `): number`"]
    );
    passes(
        "local function fact(n: integer): integer\n  if n <= 1 then return 1 end\n  return n * fact(n - 1)\nend",
    );
}

#[test]
fn a_recursive_call_as_a_statement_needs_nothing() {
    let source =
        "local function walk(depth: integer)\n  if depth > 0 then walk(depth - 1) end\nend";
    passes(source);
    assert_eq!(type_after(source, "walk"), "(integer) -> ()");
    assert_eq!(
        errors("local function walk(depth: integer) walk('deep') end"),
        ["'deep': expected `integer`, found `string`"]
    );
}

#[test]
fn a_function_is_checked_after_its_body() {
    let source = "local function f(a: number) return a end\nlocal s: string = f(1)";
    assert_eq!(errors(source), ["f(1): expected `string`, found `number`"]);
}

#[test]
fn an_anonymous_function_takes_parameter_types_from_its_place() {
    let source = "local function each(f: (item: string, index: integer) -> ()) end\n";
    passes(&format!(
        "{source}each(function(item, index) local s: string, i: integer = item, index end)"
    ));
    assert_eq!(
        errors(&format!(
            "{source}each(function(item) local n: number = item end)"
        )),
        ["item: expected `number`, found `string`"]
    );
    passes("local f: (number) -> number = function(x) return x * 2 end");
}

#[test]
fn an_expected_result_type_checks_the_returns() {
    assert_eq!(
        errors("local f: (number) -> string = function(x) return x end"),
        ["x: expected `string`, found `number`"]
    );
    assert_eq!(
        errors("local function run(f: () -> boolean) end\nrun(function() return 1 end)"),
        ["1: expected `boolean`, found `integer`"]
    );
}

#[test]
fn a_parameter_without_a_place_still_needs_a_type() {
    assert_eq!(
        errors("local f: (number) -> () = function(x, y) end"),
        ["y: parameter needs a type"]
    );
}

#[test]
fn an_optional_function_type_still_gives_parameter_types() {
    passes("local f: ((string) -> ())? = function(s) local t: string = s end");
}

#[test]
fn a_function_with_fewer_parameters_fits() {
    passes("local f: (number, string) -> () = function() end");
    passes("local function g(a: number) end\nlocal f: (number, string) -> () = g");
}

#[test]
fn a_function_with_more_parameters_fits_when_they_take_nil() {
    passes("local function g(a: number, b: string?) end\nlocal f: (number) -> () = g");
    assert_eq!(
        errors("local function g(a: number, b: string) end\nlocal f: (number) -> () = g"),
        ["g: expected `(number) -> ()`, found `(number, string) -> ()`"]
    );
}

#[test]
fn a_parameter_takes_at_least_what_is_expected() {
    passes("local function g(a: number) end\nlocal f: (integer) -> () = g");
    passes("local function g(a: string?) end\nlocal f: (string) -> () = g");
    assert_eq!(
        errors("local function g(a: integer) end\nlocal f: (number) -> () = g"),
        ["g: expected `(number) -> ()`, found `(integer) -> ()`"]
    );
    assert_eq!(
        errors("local function g(...: integer) end\nlocal f: (...number) -> () = g"),
        ["g: expected `(...number) -> ()`, found `(...integer) -> ()`"]
    );
    assert_eq!(
        errors("local function g(a: string) end\nlocal f: (number) -> () = g"),
        ["g: expected `(number) -> ()`, found `(string) -> ()`"]
    );
}

#[test]
fn results_must_fit_the_expected_ones() {
    passes("local function g(): integer return 1 end\nlocal f: () -> number = g");
    assert_eq!(
        errors("local function g(): number return 1 end\nlocal f: () -> integer = g"),
        ["g: expected `() -> integer`, found `() -> number`"]
    );
    assert_eq!(
        errors("local function g() end\nlocal f: () -> number = g"),
        ["g: expected `() -> number`, found `() -> ()`"]
    );
    passes("local function g() end\nlocal f: () -> number? = g");
}

#[test]
fn extra_results_fit_only_where_none_are_expected() {
    passes("local function g(): (number, string) return 1, 'a' end\nlocal f: () -> () = g");
    assert_eq!(
        errors("local function g(): (number, string) return 1, 'a' end\nlocal f: () -> number = g"),
        ["g: expected `() -> number`, found `() -> (number, string)`"]
    );
    passes(
        "local function g(): (number, string) return 1, 'a' end\nlocal f: () -> (number, ...string) = g",
    );
}

#[test]
fn only_functions_can_be_called() {
    assert_eq!(
        errors("local x = 1\nx()\nlocal s: string = 'a'\nlocal y = s(1)"),
        ["x: cannot call `integer`", "s: cannot call `string`"]
    );
}

#[test]
fn calling_an_optional_function_gets_help() {
    let source = "local callback: (() -> ())?\ncallback()";
    assert_eq!(errors(source), ["callback: cannot call `(() -> ())?`"]);
    assert_eq!(
        helps(source),
        ["this value can be `nil`; check for `nil` first"]
    );
}

#[test]
fn any_can_be_called_with_anything() {
    passes("local f: any\nlocal a, b = f(1, 'x')\nlocal s: string = a\nprint(f, a, b)");
}

#[test]
fn an_error_in_an_argument_is_reported_once() {
    assert_eq!(
        errors("local function f(a: number) end\nf(missing)\nmissing(1)"),
        [
            "missing: undefined variable `missing`",
            "missing: undefined variable `missing`"
        ]
    );
}

#[test]
fn a_function_statement_assigns_to_its_variable() {
    passes("local f\nfunction f(a: number) return a end\nlocal n: number = f(1)");
    passes("local f: (number) -> number\nfunction f(a) return a end");
    assert_eq!(
        errors("local f: (number) -> number\nfunction f(a) return 'x' end"),
        ["'x': expected `number`, found `string`"]
    );
    assert_eq!(
        errors("local f = 1\nfunction f() end"),
        ["f: expected `integer`, found `() -> ()`"]
    );
}

#[test]
fn a_cast_of_a_call_takes_the_first_result() {
    let source = "local function f(): (number, string) return 1, 'a' end";
    assert_eq!(type_after(source, "f() as integer"), "integer");
}

#[test]
fn a_function_value_can_be_passed_and_returned() {
    let source = concat!(
        "local function twice(f: (number) -> number): (number) -> number\n",
        "  return function(x) return f(f(x)) end\n",
        "end\n",
        "local add_two = twice(function(x) return x + 1 end)\n",
    );
    passes(source);
    assert_eq!(type_after(source, "add_two(1)"), "number");
}

#[test]
fn the_vararg_of_the_file_is_any() {
    passes("local a, b = ...\nlocal s: string = a\nprint(b)");
}

#[test]
fn a_table_with_call_can_be_called() {
    let source = "type Counter = { count: integer, __call: (self: Counter, step: integer) -> integer }\nlocal counter = {} as Counter\n";
    assert_eq!(type_after(source, "counter(2)"), "integer");
    assert_eq!(
        errors(&format!("{source}counter('a')\ncounter()")),
        [
            "'a': expected `integer`, found `string`",
            "counter(): expected 1 argument, found 0"
        ]
    );
    assert_eq!(
        errors("local point = { x = 1 }\npoint()"),
        ["point: cannot call `{ x: integer }`"]
    );
}
