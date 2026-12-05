use super::{errors, helps, passes, type_after};

/// The type each `local p: never = x` line finds; other errors come back whole.
pub(super) fn found(source: &str) -> Vec<String> {
    let mut types = Vec::new();
    for error in errors(source) {
        let found = error
            .split_once("expected `never`, found `")
            .and_then(|(_, rest)| rest.strip_suffix('`'));
        types.push(found.unwrap_or(&error).to_string());
    }
    types
}

/// The types found inside `local function f(parameters) body end`.
fn inside(parameters: &str, body: &str) -> Vec<String> {
    found(&format!("local function f({parameters})\n{body}\nend"))
}

#[test]
fn a_condition_narrows_to_the_true_values() {
    let body = "if x then local p: never = x else local p: never = x end\nlocal p: never = x";
    assert_eq!(inside("x: string?", body), ["string", "nil", "string?"]);
}

#[test]
fn a_comparison_with_nil_narrows() {
    let body = "if x ~= nil then local p: never = x else local p: never = x end";
    assert_eq!(inside("x: string?", body), ["string", "nil"]);
    let body = "if nil == x then local p: never = x else local p: never = x end";
    assert_eq!(inside("x: string?", body), ["nil", "string"]);
}

#[test]
fn not_swaps_the_sides() {
    let body = "if not x then local p: never = x else local p: never = x end";
    assert_eq!(inside("x: string?", body), ["nil", "string"]);
    let body = "if not (x == nil) then local p: never = x end";
    assert_eq!(inside("x: string?", body), ["string"]);
}

#[test]
fn a_branch_that_ends_leaves_the_other_side() {
    assert_eq!(
        inside(
            "x: string?",
            "if x == nil then return end\nlocal p: never = x"
        ),
        ["string"]
    );
    assert_eq!(
        inside(
            "x: string?",
            "if not x then error('no x') end\nlocal p: never = x"
        ),
        ["string"]
    );
    assert_eq!(
        inside(
            "x: string?",
            "while true do\n  if not x then break end\n  local p: never = x\nend"
        ),
        ["string"]
    );
    assert_eq!(
        inside(
            "x: string?",
            "for i = 1, 3 do\n  if not x then goto continue end\n  local p: never = x\n  ::continue::\nend"
        ),
        ["string"]
    );
}

#[test]
fn a_branch_that_goes_on_joins_the_rest() {
    let body = "if x == nil then print('none') end\nlocal p: never = x";
    assert_eq!(inside("x: string?", body), ["string?"]);
}

#[test]
fn and_narrows_both_sides() {
    let body = "if x and y then local p: never, q: never = x, y end";
    assert_eq!(inside("x: string?, y: number?", body), ["string", "number"]);
}

#[test]
fn the_right_side_runs_under_the_left_one() {
    passes("local function f(n: number?) if n ~= nil and n > 0 then end end");
    passes("local function f(n: number?) if n == nil or n > 0 then end end");
    passes("local function f(s: string?) return s and #s end");
    assert_eq!(
        errors("local function f(n: number?) if n ~= nil or n > 0 then end end"),
        ["n > 0: cannot compare `nil` with `integer`"]
    );
}

#[test]
fn or_narrows_when_it_is_false() {
    let body = "if x == nil or y == nil then return end\nlocal p: never, q: never = x, y";
    assert_eq!(inside("x: string?, y: number?", body), ["string", "number"]);
    let body = "if x or y then local p: never = x else local p: never, q: never = x, y end";
    assert_eq!(
        inside("x: string?, y: number?", body),
        ["string?", "nil", "nil"]
    );
}

#[test]
fn a_variable_tested_on_both_sides_of_or_joins() {
    let body = "if type(x) == 'number' or type(x) == 'string' then local p: never = x else local p: never = x end";
    assert_eq!(
        inside("x: number | string | nil", body),
        ["number | string", "nil"]
    );
}

#[test]
fn or_gives_the_true_part_of_the_left_side() {
    assert_eq!(
        inside("x: string?", "local p: never = x or 'none'"),
        ["string"]
    );
    assert_eq!(
        inside("x: string?, n: integer", "local p: never = x or n"),
        ["integer | string"]
    );
    assert_eq!(
        inside("x: string?", "local p: never = x or nil"),
        ["string?"]
    );
}

#[test]
fn and_gives_the_false_part_of_the_left_side() {
    assert_eq!(
        inside("x: string?", "local p: never = x and 1"),
        ["integer?"]
    );
    assert_eq!(
        inside("c: boolean", "local p: never = c and 'yes' or 'no'"),
        ["string"]
    );
    assert_eq!(
        inside("c: boolean", "local p: never = c and 1 or 'no'"),
        ["integer | string"]
    );
    assert_eq!(
        inside("c: boolean", "local p: never = c and 1"),
        ["boolean | integer"]
    );
}

#[test]
fn type_narrows_a_union() {
    let body = "if type(x) == 'string' then local p: never = x else local p: never = x end";
    assert_eq!(
        inside("x: number | string | nil", body),
        ["string", "number?"]
    );
    let body = "if type(x) ~= 'number' then local p: never = x else local p: never = x end";
    assert_eq!(inside("x: integer | string", body), ["string", "integer"]);
    let body = "if type(x) == 'function' then local p: never = x else local p: never = x end";
    assert_eq!(
        inside("x: string | (() -> ())", body),
        ["() -> ()", "string"]
    );
}

#[test]
fn type_narrows_unknown() {
    let body = "if type(x) == 'string' then local p: never = x else local p: never = x end";
    assert_eq!(inside("x: unknown", body), ["string", "unknown"]);
    let body = "if type(x) == 'table' then local p: never = x end";
    assert_eq!(inside("x: unknown", body), ["{ [unknown]: unknown }"]);
    passes(
        "local function f(x: unknown): number\n  if type(x) == 'number' then return x + 1 end\n  return 0\nend",
    );
}

#[test]
fn a_chain_of_tests_leaves_what_is_left() {
    let body = "if type(x) == 'number' then\nelseif type(x) == 'string' then\n  local p: never = x\nelse\n  local p: never = x\nend";
    assert_eq!(inside("x: number | string | nil", body), ["string", "nil"]);
}

#[test]
fn a_shadowed_type_function_does_not_narrow() {
    let source = "local function type(v: any): string return 'x' end\nlocal function f(x: number | string)\n  if type(x) == 'string' then local p: never = x end\nend";
    assert_eq!(found(source), ["number | string"]);
}

#[test]
fn a_string_narrows_a_union_of_literals() {
    let source = "type State = 'on' | 'off' | 'broken'\nlocal function f(s: State)\n  if s == 'on' then local p: never = s else local p: never = s end\n  if s ~= 'on' and s ~= 'off' then local p: never = s end\nend";
    assert_eq!(
        found(source),
        ["\"on\"", "\"off\" | \"broken\"", "\"broken\""]
    );
}

#[test]
fn a_boolean_narrows_to_its_halves() {
    let body =
        "if x == false then return end\nif x then local p: never = x else local p: never = x end";
    assert_eq!(inside("x: boolean?", body), ["boolean", "nil"]);
    assert_eq!(
        errors("local function f(x: boolean) if x then return x == false end end"),
        ["x == false: cannot compare `true` with `false`"]
    );
}

#[test]
fn assert_narrows_what_follows() {
    assert_eq!(
        inside("x: string?", "assert(x)\nlocal p: never = x"),
        ["string"]
    );
    assert_eq!(
        inside(
            "x: string?",
            "assert(x ~= nil, 'x is missing')\nlocal p: never = x"
        ),
        ["string"]
    );
    assert_eq!(
        inside(
            "x: unknown",
            "assert(type(x) == 'number')\nlocal p: never = x"
        ),
        ["number"]
    );
}

#[test]
fn assert_gives_its_argument_without_nil() {
    assert_eq!(
        inside("x: string?", "local p: never = assert(x)"),
        ["string"]
    );
}

#[test]
fn an_assignment_narrows_a_union() {
    let body = "x = 'a'\nlocal p: never = x\nx = nil\nlocal q: never = x";
    assert_eq!(inside("x: string?", body), ["string", "nil"]);
    assert_eq!(
        found("local x: integer | string = 1\nlocal p: never = x"),
        ["integer"]
    );
}

#[test]
fn a_default_value_removes_nil() {
    assert_eq!(
        inside("n: integer?", "n = n or 0\nlocal p: never = n"),
        ["integer"]
    );
}

#[test]
fn branches_join_after_the_if() {
    let source = "local function f(c: boolean)\n  local x: number? = nil\n  if c then x = 1 end\n  local p: never = x\nend";
    assert_eq!(found(source), ["number?"]);
    let source = "local function f(c: boolean)\n  local x: number | string | nil = nil\n  if c then x = 1 else x = 'a' end\n  local p: never = x\nend";
    assert_eq!(found(source), ["number | string"]);
}

#[test]
fn a_loop_forgets_what_its_body_assigns() {
    let source = "local function f(c: boolean)\n  local x: string? = 'a'\n  local y: string? = 'b'\n  while c do\n    local p: never, q: never = x, y\n    x = nil\n  end\n  local p: never, q: never = x, y\nend";
    assert_eq!(found(source), ["string?", "string", "string?", "string"]);
}

#[test]
fn what_a_loop_body_finds_out_stays_in_it() {
    let body = "for i = 1, 3 do\n  if x == nil then return end\nend\nlocal p: never = x";
    assert_eq!(inside("x: string?", body), ["string?"]);
    let body = "repeat\n  if x == nil then return end\nuntil true\nlocal p: never = x";
    assert_eq!(inside("x: string?", body), ["string?"]);
}

#[test]
fn a_label_forgets_everything() {
    let body = "if x == nil then return end\n::again::\nlocal p: never = x\nx = nil\ngoto again";
    assert_eq!(inside("x: string?", body), ["string?"]);
}

#[test]
fn a_function_sees_the_declared_type_of_an_assigned_variable() {
    let source = "local x: string? = 'a'\nlocal function f() local p: never = x end\nx = nil";
    assert_eq!(found(source), ["string?"]);
}

#[test]
fn a_function_keeps_what_is_known_about_a_variable_nothing_assigns() {
    let body = "if x then\n  local g = function() local p: never = x end\nend";
    assert_eq!(inside("x: string?", body), ["string"]);
    let source = "local x: string? = 'a'\nlocal function f() local p: never = x end";
    assert_eq!(found(source), ["string"]);
}

#[test]
fn what_a_function_body_finds_out_stays_in_it() {
    let body = "local g = function() if x == nil then error('no') end end\nlocal p: never = x";
    assert_eq!(inside("x: string?", body), ["string?"]);
}

#[test]
fn an_optional_value_needs_a_check_before_use() {
    let source = "local function f(n: number?) return n + 1 end";
    assert_eq!(errors(source), ["n: cannot use `+` on `number?`"]);
    assert_eq!(
        helps(source),
        ["this value can be `nil`; check for `nil` first"]
    );
    passes("local function f(n: number?) if n then return n + 1 end return 0 end");
    passes("local function f(n: number?) return (n or 0) + 1 end");
}

#[test]
fn a_literal_is_expected_inside_and_and_or() {
    let source = "type State = 'open' | 'closed'\nlocal function f(s: State?, c: boolean)\n";
    passes(&format!(
        "{source}  local a: State = s or 'open'\n  local b: State = c and 'open' or 'closed'\nend"
    ));
    assert_eq!(
        errors(&format!("{source}  local a: State = s or 'opened'\nend")),
        ["s or 'opened': expected `State`, found `State | \"opened\"`"]
    );
}

#[test]
fn a_function_is_expected_inside_or() {
    passes(
        "local function f(g: ((n: number) -> number)?)\n  local h: (number) -> number = g or function(n) return n end\nend",
    );
}

#[test]
fn a_string_type_compares_decoded_text() {
    passes(
        "type Tab = '\\t'\nlocal a: Tab = '\\9'\nlocal b: Tab = '\\x09'\nlocal c: Tab = '\\u{9}'",
    );
    passes("type Line = 'a\\nb'\nlocal a: Line = [[\na\nb]]");
    assert_eq!(
        errors("type Tab = '\\t'\nlocal a: Tab = '\\\\t'"),
        ["'\\\\t': expected `Tab`, found `\"\\t\"`"]
    );
}

#[test]
fn true_and_false_are_boolean_in_a_variable() {
    passes("local done = false\ndone = true");
    passes("local done\ndone = true\ndone = false");
    assert_eq!(
        type_after("local function f() return true end", "f"),
        "() -> boolean"
    );
    assert_eq!(
        errors("local n: number = true"),
        ["true: expected `number`, found `boolean`"]
    );
    assert_eq!(
        errors("local n = 1 + true"),
        ["true: cannot use `+` on `boolean`"]
    );
}

#[test]
fn a_call_that_never_returns_ends_the_function() {
    assert_eq!(
        type_after(
            "local function f(x: integer?)\n  if x == nil then error('no x') end\n  return x\nend",
            "f"
        ),
        "(integer?) -> integer"
    );
    assert_eq!(
        type_after(
            "local function f(c: boolean)\n  if c then return 1 end\n  error('no')\nend",
            "f"
        ),
        "(boolean) -> integer"
    );
    let source = "local function fail(message: string): never error(message) end\nlocal function f(x: integer?): integer\n  if x == nil then fail('no x') end\n  return x\nend";
    passes(source);
}

#[test]
fn a_function_with_a_result_type_must_return() {
    let source = "local function f(c: boolean): number\n  if c then return 1 end\nend";
    assert_eq!(
        errors(source),
        [": number: function can end without returning a value"]
    );
    assert_eq!(helps(source), ["add a `return` at the end of the function"]);
    assert_eq!(
        errors("local function f(): (number, string) end"),
        [": (number, string): function can end without returning a value"]
    );
}

#[test]
fn a_function_that_always_returns_is_fine() {
    passes("local function f(c: boolean): number\n  if c then return 1 else return 2 end\nend");
    passes("local function f(c: boolean): number\n  if c then return 1 end\n  error('no')\nend");
    passes(
        "local function f(c: boolean): number\n  while true do\n    if c then return 1 end\n  end\nend",
    );
    passes("local function f(c: boolean): number\n  do return 1 end\nend");
    passes("local function f(c: boolean): number?\n  if c then return 1 end\nend");
    passes("local function f(): () end");
}

#[test]
fn a_loop_that_can_break_goes_on() {
    assert_eq!(
        errors(
            "local function f(c: boolean): number\n  while true do\n    if c then break end\n  end\nend"
        ),
        [": number: function can end without returning a value"]
    );
}

#[test]
fn an_anonymous_function_that_can_end_does_not_fit() {
    assert_eq!(
        errors("local f: (c: boolean) -> number = function(c) if c then return 1 end end"),
        [
            "function(c) if c then return 1 end end: expected `(boolean) -> number`, found `(boolean) -> number?`"
        ]
    );
}

#[test]
fn code_after_a_return_is_still_checked() {
    assert_eq!(
        errors("local function f(): number\n  do return 1 end\n  local n: number = 'a'\nend"),
        ["'a': expected `number`, found `string`"]
    );
}

#[test]
fn comparing_twice_is_fine() {
    passes(
        "local function f(x: string?)\n  if x == nil then return end\n  if x == nil then return end\n  if x ~= 'a' then return end\nend",
    );
}

#[test]
fn a_variable_an_inner_function_assigns_is_not_narrowed_by_assignments() {
    let source = "local cache: string? = nil\nlocal function fill() cache = 'x' end\nfill()\nlocal p: never = cache\ncache = nil\nlocal q: never = cache";
    assert_eq!(found(source), ["string?", "string?"]);
    let source = "local cache: string? = nil\nlocal function fill() cache = 'x' end\nif cache ~= nil then local p: never = cache end";
    assert_eq!(found(source), ["string"]);
}

#[test]
fn a_variable_a_function_assigns_to_itself_is_narrowed() {
    let source =
        "local function f()\n  local x: string? = nil\n  x = 'a'\n  local p: never = x\nend";
    assert_eq!(found(source), ["string"]);
}

#[test]
fn a_misspelled_type_name_is_an_error() {
    let source = "local function f(x: unknown) return type(x) == 'nmber' end";
    assert_eq!(
        errors(source),
        ["'nmber': `type` never returns `\"nmber\"`"]
    );
    assert_eq!(
        helps(source),
        [
            "`type` returns one of `nil`, `boolean`, `number`, `string`, `table`, `function`, `thread`, `userdata`"
        ]
    );
    passes("local function f(x: unknown) return 'userdata' ~= type(x) end");
}
