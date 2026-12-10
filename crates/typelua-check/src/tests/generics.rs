use super::narrowing::found;
use super::{errors, passes, type_after};

const ID: &str = "local function id<T>(x: T): T return x end\n";

const BOX: &str = "type Box<T> = { value: T }\n";

#[test]
fn a_type_parameter_is_what_the_argument_is() {
    assert_eq!(type_after(ID, "id(1)"), "integer");
    assert_eq!(type_after(ID, "id('a')"), "string");
    assert_eq!(type_after(ID, "id(true)"), "boolean");
    assert_eq!(type_after(ID, "id({ x = 1 })"), "{ x: integer }");
    assert_eq!(type_after(ID, "id"), "<T>(T) -> T");
}

#[test]
fn each_type_parameter_is_found_on_its_own() {
    let source =
        "local function swap<A, B>(a: A, b: B): (B, A) return b, a end\nlocal x, y = swap(1, 'a')";
    assert_eq!(type_after(source, "x"), "string");
    assert_eq!(type_after(source, "y"), "integer");
}

#[test]
fn a_type_parameter_is_found_inside_a_type() {
    let source = "local function first<T>(xs: {T}): T? return xs[1] end\nlocal function keys<K, V>(m: { [K]: V }): {K} return {} end\n";
    assert_eq!(type_after(source, "first({ 1.5, 2 })"), "number?");
    assert_eq!(type_after(source, "keys({ a = true })"), "{unknown}");
    assert_eq!(
        found(&format!(
            "{source}local function f(m: {{ [string]: integer }}) local p: never = keys(m) end"
        )),
        ["{string}"]
    );
}

#[test]
fn candidates_join_when_one_takes_the_others() {
    let source = "local function same<T>(a: T, b: T): T return a end\n";
    assert_eq!(type_after(source, "same(1, 2.5)"), "number");
    assert_eq!(type_after(source, "same(2.5, 1)"), "number");
    assert_eq!(
        errors(&format!("{source}same(1, 'a')")),
        ["'a': expected `integer`, found `string`"]
    );
}

#[test]
fn an_anonymous_function_gets_its_parameters_from_the_other_arguments() {
    let source = "local function map<T, U>(xs: {T}, f: (item: T) -> U): {U}\n  local out: {U} = {}\n  for i = 1, #xs do out[i] = f(xs[i]) end\n  return out\nend\n";
    passes(source);
    assert_eq!(
        type_after(source, "map({ 1, 2 }, function(n) return n .. '!' end)"),
        "{string}"
    );
    assert_eq!(
        errors(&format!(
            "{source}map({{ 'a' }}, function(s) return s + 1 end)"
        )),
        ["s: cannot use `+` on `string`"]
    );
    assert_eq!(
        type_after(
            source,
            "map({ 1 }, function(n: number): boolean return n > 0 end)"
        ),
        "{boolean}"
    );
}

#[test]
fn a_function_argument_must_fit_what_was_found() {
    let source = "local function apply<T, U>(x: T, f: (T) -> U): U return f(x) end\nlocal function length(s: string): integer return #s end\n";
    assert_eq!(type_after(source, "apply('abc', length)"), "integer");
    assert_eq!(
        errors(&format!("{source}apply(1, length)")),
        ["length: expected `(integer) -> integer`, found `(string) -> integer`"]
    );
}

#[test]
fn a_type_parameter_nothing_says_comes_from_the_place_of_the_call() {
    let source = "local function empty<T>(): {T} return {} end\n";
    passes(&format!(
        "{source}local xs: {{number}} = empty()\nxs[1] = 1.5"
    ));
    assert_eq!(type_after(source, "empty()"), "{unknown}");
    passes(&format!(
        "{source}local function f(): {{string}} return empty() end"
    ));
}

#[test]
fn a_type_parameter_is_opaque_in_its_function() {
    assert_eq!(
        errors("local function f<T>(x: T): T return 1 end"),
        ["1: expected `T`, found `integer`"]
    );
    assert_eq!(
        errors("local function f<T>(x: T) return x + 1, x.name end"),
        ["x: cannot use `+` on `T`", "x: cannot index `T`"]
    );
    passes("local function f<T>(x: T): (T, unknown) local y: T = x return y, x end");
}

#[test]
fn a_constraint_says_what_a_type_parameter_can_do() {
    passes("local function add<T: number>(a: T, b: T): number return a + b end");
    let source = "type Shape = { area: number }\nlocal function bigger<S: Shape>(a: S, b: S): S\n  if a.area > b.area then return a end\n  return b\nend\n";
    passes(source);
    assert_eq!(
        type_after(
            source,
            "bigger({ area = 1.5, name = 'a' }, { area = 2.5, name = 'b' })"
        ),
        "{ area: number, name: string }"
    );
}

#[test]
fn an_argument_must_fit_the_constraint() {
    let source =
        "type Shape = { area: number }\nlocal function show<S: Shape>(s: S): S return s end\n";
    assert_eq!(
        errors(&format!("{source}show(1)\nshow({{ name = 'a' }})")),
        [
            "1: expected `Shape`, found `integer`",
            "{ name = 'a' }: expected `Shape`, found `{ name: string }`"
        ]
    );
}

#[test]
fn a_generic_alias_puts_its_arguments_in() {
    passes(&format!("{BOX}local b: Box<number> = {{ value = 1 }}"));
    assert_eq!(
        errors(&format!("{BOX}local b: Box<number> = {{ value = 'a' }}")),
        ["'a': expected `number`, found `string`"]
    );
    let source = format!(
        "{BOX}local function f(b: Box<string>, c: Box<Box<integer>>)\n  local p: never, q: never, r: never = b, b.value, c.value.value\nend"
    );
    assert_eq!(found(&source), ["Box<string>", "string", "integer"]);
}

#[test]
fn uses_of_a_generic_alias_are_compared_by_what_they_hold() {
    let source = format!("{BOX}local function f(b: Box<integer>)\n");
    passes(&format!(
        "{source}  local n: Box<number> = b\n  local t: {{ value: integer }} = b\nend"
    ));
    assert_eq!(
        errors(&format!("{source}  local s: Box<string> = b\nend")),
        ["b: expected `Box<string>`, found `Box<integer>`"]
    );
}

#[test]
fn a_type_parameter_is_found_inside_a_generic_alias() {
    let source = format!(
        "{BOX}local function unbox<T>(b: Box<T>): T return b.value end\nlocal function wrap<T>(value: T): Box<T> return {{ value = value }} end\n"
    );
    passes(&source);
    assert_eq!(
        found(&format!(
            "{source}local function f(b: Box<string>) local p: never = unbox(b) end"
        )),
        ["string"]
    );
    assert_eq!(type_after(&source, "unbox({ value = 1 })"), "integer");
    assert_eq!(type_after(&source, "wrap('a')"), "Box<string>");
    assert_eq!(type_after(&source, "unbox(wrap(true))"), "boolean");
}

#[test]
fn a_generic_alias_can_mention_itself() {
    let source = "type List<T> = { value: T, next: List<T>? }\nlocal function head<T>(list: List<T>): T return list.value end\nlocal list: List<string> = { value = 'a', next = { value = 'b' } }\n";
    passes(source);
    assert_eq!(type_after(source, "head(list)"), "string");
    assert_eq!(
        found(&format!(
            "{source}local function f(l: List<integer>)\n  if l.next then local p: never = l.next.value end\nend"
        )),
        ["integer"]
    );
    assert_eq!(
        errors(&format!(
            "{source}local other: List<string> = {{ value = 'a', next = {{ value = 1 }} }}"
        )),
        ["1: expected `string`, found `integer`"]
    );
}

#[test]
fn generic_aliases_can_mention_each_other() {
    let source = "type Tree<T> = { value: T, children: Forest<T> }\ntype Forest<T> = {Tree<T>}\nlocal function f(t: Tree<number>)\n  local p: never = t.children[1].children[1].value\nend";
    assert_eq!(found(source), ["number"]);
}

#[test]
fn a_constraint_of_an_alias_is_checked() {
    let source = "type Range<T: number> = { low: T, high: T }\n";
    passes(&format!(
        "{source}local r: Range<integer> = {{ low = 1, high = 2 }}"
    ));
    assert_eq!(
        errors(&format!("{source}local r: Range<string>")),
        ["Range<string>: expected `number`, found `string`"]
    );
}

#[test]
fn an_empty_table_takes_its_type_from_a_generic_call() {
    let source = "local function push<T>(xs: {T}, x: T) xs[#xs + 1] = x end\nlocal parts = {}\npush(parts, 'a')";
    assert_eq!(type_after(source, "parts"), "{string}");
    assert_eq!(
        errors(&format!("{source}\npush(parts, 1)")),
        ["1: expected `string`, found `integer`"]
    );
}

#[test]
fn a_table_argument_is_checked_against_what_was_found() {
    let source = "type Point = { x: number, y: number }\nlocal function push<T>(xs: {T}, x: T) xs[#xs + 1] = x end\nlocal points: {Point} = {}\n";
    passes(&format!("{source}push(points, {{ x = 1, y = 2 }})"));
    assert_eq!(
        errors(&format!("{source}push(points, {{ x = 1 }})")),
        ["{ x = 1 }: missing field `y`"]
    );
}

#[test]
fn an_optional_parameter_keeps_nil_out_of_the_type_parameter() {
    let source = "local function or_else<T>(x: T?, fallback: T): T\n  if x == nil then return fallback end\n  return x\nend\n";
    passes(source);
    assert_eq!(
        found(&format!(
            "{source}local function f(s: string?) local p: never = or_else(s, 'none') end"
        )),
        ["string"]
    );
    assert_eq!(type_after(source, "or_else(nil, 1)"), "integer");
}

#[test]
fn the_number_of_arguments_is_checked() {
    assert_eq!(
        errors(&format!("{ID}id()\nid(1, 2)")),
        [
            "id(): expected 1 argument, found 0",
            "2: expected 1 argument, found 2"
        ]
    );
}

#[test]
fn the_results_of_a_call_fill_a_generic_call() {
    let source = "local function pair(): (integer, string) return 1, 'a' end\nlocal function swap<A, B>(a: A, b: B): (B, A) return b, a end\nlocal x, y = swap(pair())";
    assert_eq!(type_after(source, "x"), "string");
    assert_eq!(type_after(source, "y"), "integer");
}

#[test]
fn a_generic_function_can_call_itself() {
    let source = "local function count<T>(list: { value: T, next: any }, n: integer): integer\n  if list.next == nil then return n end\n  return count(list.next, n + 1)\nend";
    passes(source);
}

#[test]
fn a_method_can_be_generic() {
    let source = "type Stack = { items: {any} }\nlocal Stack: Stack = { items = {} }\nfunction Stack:peek<T>(fallback: T): T return fallback end\n";
    assert_eq!(type_after(source, "Stack:peek('none')"), "string");
}

#[test]
fn any_stays_any() {
    passes(&format!(
        "{ID}local a: any\nlocal s: string = id(a)\nlocal n: number = id(a)"
    ));
}

#[test]
fn an_argument_of_the_wrong_shape_is_one_error() {
    let source = "local function map<T, U>(xs: {T}, f: (item: T) -> U): {U} return {} end\n";
    assert_eq!(
        errors(&format!(
            "{source}local out = map(5, function(n) return n end)\nlocal s: string = out"
        )),
        ["5: expected `{T}`, found `integer`"]
    );
}

#[test]
fn a_table_before_the_other_arguments_has_its_own_say() {
    let source =
        "local function replace<T>(items: {T}, index: integer, item: T) items[index] = item end\n";
    assert_eq!(
        errors(&format!("{source}replace({{ 1, 2 }}, 1, 'one')")),
        ["'one': expected `integer`, found `string`"]
    );
}
