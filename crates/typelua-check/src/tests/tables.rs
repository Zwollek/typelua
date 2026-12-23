use super::narrowing::found;
use super::{errors, helps, passes, type_after};

const POINT: &str = "type Point = { x: number, y: number, label: string? }\n";

const RESULT: &str =
    "type Result = { kind: 'ok', value: number } | { kind: 'err', message: string }\n";

#[test]
fn names_give_fields() {
    assert_eq!(
        type_after("local p = { x = 1, name = 'a', done = false }", "p"),
        "{ x: integer, name: string, done: boolean }"
    );
    assert_eq!(
        type_after("local p = { pos = { x = 1.5 } }", "p"),
        "{ pos: { x: number } }"
    );
}

#[test]
fn positions_and_keys_give_an_indexer() {
    assert_eq!(type_after("local t = { 1, 2, 3 }", "t"), "{integer}");
    assert_eq!(type_after("local t = { 1, 2.5 }", "t"), "{number}");
    assert_eq!(
        type_after("local t = { 1, 'a' }", "t"),
        "{integer | string}"
    );
    assert_eq!(
        type_after("local t = { ['a'] = 1, ['b'] = 2 }", "t"),
        "{ [string]: integer }"
    );
    assert_eq!(
        type_after("local t = { x = 1, [3] = 'three' }", "t"),
        "{ x: integer, [integer]: string }"
    );
}

#[test]
fn a_call_at_the_end_of_a_table_gives_all_its_results() {
    let source = "local function f(): (number, string) return 1, 'a' end\nlocal t = { f() }\nlocal u = { f(), true }";
    assert_eq!(type_after(source, "t"), "{number | string}");
    assert_eq!(type_after(source, "u"), "{boolean | number}");
    assert_eq!(
        found("local function f(...: string) local p: never = { ... } end"),
        ["{string}"]
    );
}

#[test]
fn a_table_is_checked_against_its_type() {
    passes(&format!("{POINT}local p: Point = {{ x = 1, y = 2 }}"));
    passes(&format!(
        "{POINT}local p: Point = {{ x = 1, y = 2, label = 'a' }}"
    ));
    assert_eq!(
        errors(&format!("{POINT}local p: Point = {{ x = 'a', y = 2 }}")),
        ["'a': expected `number`, found `string`"]
    );
}

#[test]
fn an_unknown_field_is_an_error() {
    let source = format!("{POINT}local p: Point = {{ x = 1, y = 2, z = 3 }}");
    assert_eq!(errors(&source), ["z: no field `z` in `Point`"]);
    assert!(helps(&source).is_empty());
    let source = format!("{POINT}local p: Point = {{ x = 1, y = 2, lable = 'a' }}");
    assert_eq!(errors(&source), ["lable: no field `lable` in `Point`"]);
    assert_eq!(helps(&source), ["there is a field `label`"]);
}

#[test]
fn a_missing_field_is_an_error() {
    let source = format!("{POINT}local function f(p: Point) end\nf({{ x = 1 }})\nf({{}})");
    assert_eq!(
        errors(&source),
        [
            "{ x = 1 }: missing field `y`",
            "{}: missing fields `x`, `y`"
        ]
    );
}

#[test]
fn elements_are_checked_against_the_indexer() {
    passes("local xs: {number} = { 1, 2.5 }");
    assert_eq!(
        errors("local xs: {number} = { 1, 'a' }"),
        ["'a': expected `number`, found `string`"]
    );
    passes("local m: { [string]: integer } = { a = 1, ['b'] = 2 }");
    assert_eq!(
        errors("local m: { [string]: integer } = { a = 'x', [1] = 2 }"),
        [
            "'x': expected `integer`, found `string`",
            "1: expected `string`, found `integer`"
        ]
    );
}

#[test]
fn a_table_with_entries_its_type_has_no_place_for_does_not_fit() {
    assert_eq!(
        errors(&format!("{POINT}local p: Point = {{ 1, 2 }}")),
        ["{ 1, 2 }: expected `Point`, found `{integer}`"]
    );
    assert_eq!(
        errors("local n: number = { x = 1 }"),
        ["{ x = 1 }: expected `number`, found `{ x: integer }`"]
    );
}

#[test]
fn an_optional_table_type_is_still_expected() {
    passes(&format!("{POINT}local p: Point? = {{ x = 1, y = 2 }}"));
    assert_eq!(
        errors(&format!("{POINT}local p: Point? = {{ x = 1, y = 'a' }}")),
        ["'a': expected `number`, found `string`"]
    );
}

#[test]
fn a_table_picks_the_member_of_a_union_its_entries_point_to() {
    passes(&format!(
        "{RESULT}local r: Result = {{ kind = 'err', message = 'no' }}"
    ));
    passes(&format!(
        "{RESULT}local r: Result = {{ kind = 'ok', value = 1 }}"
    ));
    assert_eq!(
        errors(&format!(
            "{RESULT}local r: Result = {{ kind = 'ok', value = 'a' }}"
        )),
        ["'a': expected `number`, found `string`"]
    );
    assert_eq!(
        errors(&format!(
            "{RESULT}local r: Result = {{ kind = 'ok', message = 'no' }}"
        )),
        [
            "{ kind = 'ok', message = 'no' }: expected `Result`, found `{ kind: string, message: string }`"
        ]
    );
}

#[test]
fn extra_fields_fit_and_missing_ones_do_not() {
    let source = format!("{POINT}local function f(p: Point) end\n");
    passes(&format!(
        "{source}local q = {{ x = 1, y = 2, z = 3 }}\nf(q)"
    ));
    assert_eq!(
        errors(&format!("{source}local q = {{ x = 1 }}\nf(q)")),
        ["q: expected `Point`, found `{ x: integer }`"]
    );
    assert_eq!(
        errors(&format!("{source}local q = {{ x = 1, y = 'a' }}\nf(q)")),
        ["q: expected `Point`, found `{ x: integer, y: string }`"]
    );
}

#[test]
fn elements_fit_a_wider_element_type() {
    passes("local xs = { 1, 2 }\nlocal ys: {number} = xs");
    assert_eq!(
        errors("local xs = { 'a' }\nlocal ys: {number} = xs"),
        ["xs: expected `{number}`, found `{string}`"]
    );
}

#[test]
fn a_table_of_fields_fits_a_map_from_strings() {
    passes("local ages = { alice = 1, bob = 2 }\nlocal m: { [string]: number } = ages");
    assert_eq!(
        errors("local ages = { alice = 1, bob = 'x' }\nlocal m: { [string]: number } = ages"),
        ["ages: expected `{ [string]: number }`, found `{ alice: integer, bob: string }`"]
    );
    assert_eq!(
        errors("local ages = { alice = 1 }\nlocal xs: {number} = ages"),
        ["ages: expected `{number}`, found `{ alice: integer }`"]
    );
}

#[test]
fn a_type_that_did_not_fit_does_not_fit_when_asked_again() {
    let source = concat!(
        "type A = { inner: A, x: string }\n",
        "type B = { inner: B, x: number }\n",
        "local function take(v: B | { inner: B }) end\n",
        "local function give(a: A) take(a) end\n",
    );
    assert_eq!(
        errors(source),
        ["a: expected `B | { inner: B }`, found `A`"]
    );
}

#[test]
fn a_type_that_mentions_itself_can_be_compared() {
    let source = "type Node = { value: number, next: Node? }\ntype Other = { value: number, next: Other? }\nlocal function f(n: Node) local o: Other = n end";
    passes(source);
}

#[test]
fn a_field_has_its_declared_type() {
    let source = format!(
        "{POINT}local function f(p: Point)\n  local a: never, b: never = p.x, p.label\nend"
    );
    assert_eq!(found(&source), ["number", "string?"]);
}

#[test]
fn reading_an_unknown_field_is_an_error() {
    let source = format!("{POINT}local function f(p: Point) return p.z, p.lbel end");
    assert_eq!(
        errors(&source),
        [
            "z: no field `z` in `Point`",
            "lbel: no field `lbel` in `Point`"
        ]
    );
    assert_eq!(helps(&source), ["there is a field `label`"]);
}

#[test]
fn a_value_that_can_be_nil_cannot_be_indexed() {
    let source = format!("{POINT}local function f(p: Point?) return p.x end");
    assert_eq!(errors(&source), ["p: cannot index `Point?`"]);
    assert_eq!(
        helps(&source),
        ["this value can be `nil`; check for `nil` first"]
    );
    passes(&format!(
        "{POINT}local function f(p: Point?) return p and p.x end"
    ));
    passes(&format!(
        "{POINT}local function f(p: Point?) if p then return p.x end return 0 end"
    ));
}

#[test]
fn only_tables_have_fields() {
    assert_eq!(
        errors(
            "local n = 1\nlocal a = n.x\nlocal b = n[1]\nlocal f = function() end\nlocal c = f.x"
        ),
        [
            "n: cannot index `integer`",
            "n: cannot index `integer`",
            "f: cannot index `() -> ()`"
        ]
    );
    passes("local a: any\nlocal b = a.x.y[1]\nlocal s: string = b");
}

#[test]
fn a_field_of_a_union_must_be_in_every_member() {
    let source = "type A = { name: string, age: integer }\ntype B = { name: string }\nlocal function f(v: A | B)\n";
    assert_eq!(
        found(&format!("{source}  local p: never = v.name\nend")),
        ["string"]
    );
    assert_eq!(
        errors(&format!("{source}  return v.age\nend")),
        ["age: no field `age` in `A | B`"]
    );
}

#[test]
fn an_element_has_the_type_of_the_indexer() {
    let source = "local function f(xs: {number}, m: { [string]: boolean }, k: string)\n  local a: never, b: never, c: never = xs[1], m[k], m.flag\nend";
    assert_eq!(found(source), ["number", "boolean", "boolean"]);
}

#[test]
fn a_key_must_fit_the_indexer() {
    let source = "local function f(xs: {number}, k: string) return xs[k] end";
    assert_eq!(errors(source), ["k: cannot index `{number}` with `string`"]);
    let source = format!("{POINT}local function f(p: Point, k: string) return p[k], p[1] end");
    assert_eq!(
        errors(&source),
        [
            "k: cannot index `Point` with `string`",
            "1: cannot index `Point` with `integer`"
        ]
    );
    assert_eq!(
        helps(&source)[0],
        "give the table an indexer, like `{string}` or `{ [string]: number }`"
    );
}

#[test]
fn a_string_key_reads_a_field() {
    let source = format!(
        "{POINT}local function f(p: Point)\n  local a: never = p['x']\n  return p['z']\nend"
    );
    assert_eq!(found(&source), ["number", "'z': no field `z` in `Point`"]);
}

#[test]
fn assigning_a_field_checks_its_type() {
    let source = format!("{POINT}local function f(p: Point)\n");
    passes(&format!(
        "{source}  p.x = 2\n  p.label = nil\n  p.x, p.y = p.y, p.x\nend"
    ));
    assert_eq!(
        errors(&format!("{source}  p.x = 'a'\n  p.y = nil\nend")),
        [
            "'a': expected `number`, found `string`",
            "nil: expected `number`, found `nil`"
        ]
    );
}

#[test]
fn assigning_an_unknown_field_is_an_error() {
    let source = format!("{POINT}local function f(p: Point) p.z = 1 end");
    assert_eq!(errors(&source), ["z: no field `z` in `Point`"]);
    assert_eq!(
        helps(&source),
        ["declare the field in the type of the table first"]
    );
}

#[test]
fn assigning_an_element_checks_its_type() {
    let source = "local function f(xs: {number}, m: { [string]: boolean })\n";
    passes(&format!(
        "{source}  xs[1] = 2\n  xs[#xs + 1] = 3\n  m.done = true\n  m['x'] = false\nend"
    ));
    assert_eq!(
        errors(&format!(
            "{source}  xs[1] = 'a'\n  m.done = 1\n  xs['k'] = 1\nend"
        )),
        [
            "'a': expected `number`, found `string`",
            "1: expected `boolean`, found `integer`",
            "'k': no field `k` in `{number}`"
        ]
    );
}

#[test]
fn an_element_can_always_be_removed() {
    passes("local function f(xs: {number}, m: { [string]: boolean }) xs[1] = nil m['k'] = nil end");
}

#[test]
fn an_empty_table_takes_its_type_from_the_first_element() {
    assert_eq!(
        type_after("local parts = {}\nparts[1] = 'a'", "parts"),
        "{string}"
    );
    assert_eq!(
        type_after("local parts = {}\nparts[#parts + 1] = 1.5", "parts"),
        "{number}"
    );
    assert_eq!(
        type_after("local cache = {}\ncache['k'] = 1", "cache"),
        "{ [string]: integer }"
    );
    assert_eq!(
        errors("local parts = {}\nparts[1] = 'a'\nparts[2] = 2"),
        ["2: expected `string`, found `integer`"]
    );
}

#[test]
fn an_empty_table_takes_the_type_of_its_place() {
    let source = "local function f(xs: {number}) end\nlocal t = {}\nf(t)";
    assert_eq!(type_after(source, "t"), "{number}");
    assert_eq!(
        errors(&format!("{source}\nt[1] = 'a'")),
        ["'a': expected `number`, found `string`"]
    );
    passes("local function f(): {string}\n  local t = {}\n  return t\nend");
    passes("local function f(xs: {number}?) end\nlocal t = {}\nf(t)\nt[1] = 1");
}

#[test]
fn any_says_nothing_about_an_empty_table() {
    let source = "local t = {}\nprint(t)\nt[1] = true";
    assert_eq!(type_after(source, "t"), "{boolean}");
}

#[test]
fn an_empty_table_cannot_get_fields() {
    let source = "local M = {}\nM.version = '1'";
    assert_eq!(errors(source), ["version: no field `version` in `{}`"]);
    assert_eq!(
        helps(source),
        ["declare the field in the type of the table first"]
    );
}

#[test]
fn an_empty_table_cannot_be_read_before_it_has_a_type() {
    assert_eq!(
        errors("local t = {}\nlocal first = t[1]"),
        ["1: cannot index `{}` with `integer`"]
    );
    passes("local t = {}\nlocal n: integer = #t");
}

#[test]
fn an_empty_table_inside_a_table_stays_empty() {
    assert_eq!(
        type_after("local state = { items = {} }", "state"),
        "{ items: {} }"
    );
}

#[test]
fn a_function_is_added_to_the_type_of_its_module() {
    let source = "type M = { version: string }\nlocal M: M = { version = '1' }\nfunction M.greet(name: string): string return 'hi ' .. name end\n";
    passes(&format!("{source}local s: string = M.greet('x')"));
    assert_eq!(type_after(source, "M.greet"), "(string) -> string");
    assert_eq!(
        errors(&format!("{source}M.greet(1)\nM.great('x')")),
        [
            "1: expected `string`, found `integer`",
            "great: no field `great` in `M`"
        ]
    );
}

#[test]
fn a_function_is_visible_after_its_definition() {
    let source = "type M = {}\nlocal M: M = {}\nfunction M.a() return M.b() end\nfunction M.b() return 1 end";
    assert_eq!(errors(source), ["b: no field `b` in `M`"]);
    let source = "type M = { b: () -> integer }\nlocal M: M = {}\nfunction M.a() return M.b() end\nfunction M.b() return 1 end";
    passes(source);
}

#[test]
fn a_method_has_a_typed_self() {
    let source = "type Counter = { count: integer }\nlocal Counter: Counter = { count = 0 }\nfunction Counter:add(n: integer): integer\n  self.count = self.count + n\n  return self.count\nend\n";
    passes(&format!("{source}local n: integer = Counter:add(2)"));
    assert_eq!(
        type_after(source, "Counter.add"),
        "(Counter, integer) -> integer"
    );
    assert_eq!(
        errors(&format!(
            "{source}Counter:add('a')\nCounter:add()\nCounter.add(1)"
        )),
        [
            "'a': expected `integer`, found `string`",
            "Counter:add(): expected 1 argument, found 0",
            "Counter.add(1): expected 2 arguments, found 1",
            "1: expected `Counter`, found `integer`"
        ]
    );
}

#[test]
fn a_method_call_passes_the_object_first() {
    let source = "type Shape = { area: (self: Shape) -> number, side: number }\ntype Other = { area: (self: Shape) -> number }\nlocal function f(s: Shape, o: Other)\n";
    passes(&format!("{source}  local a: number = s:area()\nend"));
    assert_eq!(
        errors(&format!("{source}  return o:area()\nend")),
        ["o: expected `Shape`, found `Other`"]
    );
    assert_eq!(
        errors(&format!("{source}  return s:volume()\nend")),
        ["volume: no field `volume` in `Shape`"]
    );
}

#[test]
fn a_method_call_on_a_function_without_parameters_is_an_error() {
    let source = "local function f(t: { run: () -> () }) t:run() end";
    assert_eq!(errors(source), ["t:run(): expected 0 arguments, found 1"]);
    assert_eq!(
        helps(source),
        ["a call with `:` passes the object as the first argument"]
    );
}

#[test]
fn a_declared_function_field_is_checked() {
    let source = "type M = { double: (n: number) -> number }\nlocal M: M = {}\n";
    passes(&format!("{source}function M.double(n) return n * 2 end"));
    assert_eq!(
        errors(&format!("{source}function M.double(n) return 'x' end")),
        ["'x': expected `number`, found `string`"]
    );
    assert_eq!(
        errors(&format!(
            "{source}function M.double(n: string): number return 1 end"
        )),
        ["double: expected `(number) -> number`, found `(string) -> number`"]
    );
}

#[test]
fn a_table_must_get_its_fields_before_the_block_ends() {
    let source = "type M = { version: string, run: () -> () }\nlocal M: M = {}";
    assert_eq!(errors(source), ["M: missing fields `version`, `run`"]);
    assert_eq!(
        helps(source),
        ["add the field to the table, or assign it before the block ends"]
    );
    passes(&format!("{source}\nM.version = '1'\nfunction M.run() end"));
    assert_eq!(
        errors(&format!("{source}\nfunction M.run() end")),
        ["M: missing field `version`"]
    );
}

#[test]
fn functions_are_added_only_to_a_named_type_in_its_block() {
    let source = "local M: { version: string } = { version = '1' }\nfunction M.run() end";
    assert_eq!(
        errors(source),
        ["run: no field `run` in `{ version: string }`"]
    );
    assert_eq!(
        helps(source),
        [
            "name the type of the table with `type` and declare the table in the same block, so that functions can be added to it"
        ]
    );
    let source = "type M = {}\nlocal M: M = {}\ndo\n  function M.run() end\nend";
    assert_eq!(errors(source), ["run: no field `run` in `M`"]);
    let source = "local M = {}\nfunction M.run() end";
    assert_eq!(errors(source), ["run: no field `run` in `{}`"]);
}

#[test]
fn a_function_of_a_module_can_call_itself() {
    let source = "type M = {}\nlocal M: M = {}\n";
    passes(&format!(
        "{source}function M.fact(n: integer): integer\n  if n <= 1 then return 1 end\n  return n * M.fact(n - 1)\nend"
    ));
    assert_eq!(
        errors(&format!(
            "{source}function M.fact(n: integer)\n  if n <= 1 then return 1 end\n  return n * M.fact(n - 1)\nend"
        )),
        ["M.fact(n - 1): recursive function needs a result type"]
    );
}

#[test]
fn a_class_is_a_table_with_index_set_to_itself() {
    let source = "type Point = { x: number, y: number, __index: Point }\nlocal Point = {} as Point\nPoint.__index = Point\nfunction Point.new(x: number, y: number): Point\n  local self = setmetatable({}, Point)\n  self.x, self.y = x, y\n  return self\nend\nfunction Point:move(dx: number, dy: number)\n  self.x = self.x + dx\n  self.y = self.y + dy\nend\nlocal p = Point.new(1, 2)\np:move(1, 1)\nlocal x: number = p.x";
    passes(source);
    assert_eq!(
        errors(&format!("{source}\np:move('a', 1)\np:jump()")),
        [
            "'a': expected `number`, found `string`",
            "jump: no field `jump` in `Point`"
        ]
    );
}

#[test]
fn a_nested_function_name_assigns_a_declared_field() {
    let source = "type App = { handlers: { start: () -> (), stop: () -> () } }\nlocal function f(app: App)\n";
    passes(&format!("{source}  function app.handlers.start() end\nend"));
    assert_eq!(
        errors(&format!(
            "{source}  function app.handlers.pause() end\n  function app.plugins.start() end\nend"
        )),
        [
            "pause: no field `pause` in `{ start: () -> (), stop: () -> () }`",
            "plugins: no field `plugins` in `App`"
        ]
    );
}

#[test]
fn a_test_narrows_a_field() {
    let source = format!(
        "{POINT}local function f(p: Point)\n  if p.label then local q: never = p.label end\n  if p.label == nil then return end\n  local q: never = p.label\nend"
    );
    assert_eq!(found(&source), ["string", "string"]);
}

#[test]
fn a_test_narrows_a_nested_field() {
    let source = "type Config = { server: { host: string? } }\nlocal function f(c: Config)\n  if c.server.host ~= nil then local q: never = c.server.host end\n  local q: never = c.server.host\nend";
    assert_eq!(found(source), ["string", "string?"]);
}

#[test]
fn an_assignment_narrows_a_field_and_forgets_what_is_below() {
    let source = format!(
        "{POINT}local function f(p: Point, other: Point)\n  p.label = 'a'\n  local q: never = p.label\n  p.label = nil\n  local r: never = p.label\n  if p.label ~= nil then\n    p = other\n    local s: never = p.label\n  end\nend"
    );
    assert_eq!(found(&source), ["string", "nil", "string?"]);
    let source = "type Config = { server: { host: string? } }\nlocal function f(c: Config, other: { host: string? })\n  if c.server.host == nil then return end\n  c.server = other\n  local q: never = c.server.host\nend";
    assert_eq!(found(source), ["string?"]);
}

#[test]
fn a_tag_picks_the_member_of_a_union() {
    let source = format!(
        "{RESULT}local function f(r: Result)\n  if r.kind == 'ok' then\n    local q: never = r.value\n  else\n    local q: never = r.message\n  end\nend"
    );
    assert_eq!(found(&source), ["number", "string"]);
    let source = format!(
        "{RESULT}local function f(r: Result): number\n  if r.kind ~= 'ok' then error(r.message) end\n  return r.value\nend"
    );
    passes(&source);
}

#[test]
fn a_field_outside_the_picked_member_is_an_error() {
    let source = format!(
        "{RESULT}local function f(r: Result)\n  if r.kind == 'ok' then return r.message end\n  return r.value\nend"
    );
    assert_eq!(
        errors(&source),
        [
            "message: no field `message` in `{ kind: \"ok\", value: number }`",
            "value: no field `value` in `{ kind: \"err\", message: string }`"
        ]
    );
}

#[test]
fn a_misspelled_tag_is_an_error() {
    let source = format!("{RESULT}local function f(r: Result) return r.kind == 'okk' end");
    assert_eq!(
        errors(&source),
        ["r.kind == 'okk': cannot compare `\"ok\" | \"err\"` with `\"okk\"`"]
    );
}

#[test]
fn a_loop_forgets_the_fields_its_body_assigns() {
    let source = format!(
        "{POINT}local function f(p: Point, c: boolean)\n  if p.label == nil then return end\n  while c do\n    local q: never = p.label\n    p.label = nil\n  end\n  local r: never = p.label\nend"
    );
    assert_eq!(found(&source), ["string?", "string?"]);
}

#[test]
fn a_function_sees_the_declared_type_of_an_assigned_field() {
    let source = format!(
        "{POINT}local function f(p: Point)\n  if p.label == nil then return end\n  local g = function() local q: never = p.label end\n  p.label = nil\nend"
    );
    assert_eq!(found(&source), ["string?"]);
}

#[test]
fn a_cast_gives_a_table_its_type() {
    assert_eq!(
        type_after(&format!("{POINT}local p = {{}} as Point"), "p"),
        "Point"
    );
}

#[test]
fn a_named_vararg_has_a_count_and_elements() {
    let source =
        "local function f(...args: string)\n  local n: never, first: never = args.n, args[1]\nend";
    assert_eq!(found(source), ["integer", "string"]);
}

#[test]
fn a_float_assigned_to_an_integer_field_gets_help() {
    let source = "local state = { score = 0 }\nstate.score = state.score + 0.5";
    assert_eq!(
        errors(source),
        ["state.score + 0.5: expected `integer`, found `number`"]
    );
    assert_eq!(
        helps(source),
        ["declare it as `number` in the type of the table, or give it a float like `0.0` first"]
    );
    passes("local state = { score = 0.0 }\nstate.score = state.score + 0.5");
}

#[test]
fn a_misspelled_field_is_not_also_missing() {
    let source = format!("{POINT}local p: Point = {{ x = 1, yy = 2 }}");
    assert_eq!(errors(&source), ["yy: no field `yy` in `Point`"]);
}

const CLASS: &str = "type Point = { x: number, y: number, __index: Point }\nlocal Point = {} as Point\nPoint.__index = Point\n";

#[test]
fn setmetatable_with_a_class_gives_the_class() {
    assert_eq!(type_after(CLASS, "setmetatable({}, Point)"), "Point");
    assert_eq!(
        type_after(
            &format!("{CLASS}local o = {{}}\nsetmetatable(o, Point)"),
            "o"
        ),
        "Point"
    );
    assert_eq!(
        type_after(CLASS, "setmetatable({ x = 1 }, { __index = Point })"),
        "{ x: integer }"
    );
}

#[test]
fn setmetatable_takes_an_object_that_can_be_the_class() {
    passes(&format!(
        "{CLASS}local function wrap(p: Point): Point return setmetatable(p, Point) end"
    ));
    assert_eq!(
        errors(&format!("{CLASS}local p = setmetatable(42, Point)")),
        ["42: expected `Point`, found `integer`"]
    );
    assert_eq!(
        errors(&format!(
            "{CLASS}local other: {{ size: integer }} = {{ size = 1 }}\nlocal p = setmetatable(other, Point)"
        )),
        ["other: expected `Point`, found `{ size: integer }`"]
    );
}

#[test]
fn setmetatable_checks_the_fields_it_is_given() {
    assert_eq!(
        errors(&format!(
            "{CLASS}local p = setmetatable({{ x = 'one', z = 2 }}, Point)"
        )),
        [
            "'one': expected `number`, found `string`",
            "z: no field `z` in `Point`"
        ]
    );
}

#[test]
fn true_and_false_tag_a_union() {
    let result = "type Result = { ok: true, value: string } | { ok: false, message: string }\n";
    passes(&format!(
        "{result}local function f(r: Result): string\n  if r.ok then return r.value end\n  return r.message\nend"
    ));
    passes(&format!(
        "{result}local function f(r: Result): string\n  if not r.ok then return r.message end\n  return r.value\nend"
    ));
    passes(&format!(
        "{result}local a: Result = {{ ok = true, value = 'x' }}\nlocal b: Result = {{ ok = false, message = 'x' }}"
    ));
    assert_eq!(
        errors(&format!(
            "{result}local function f(r: Result): string\n  if r.ok then return r.message end\n  return r.value\nend"
        )),
        [
            "message: no field `message` in `{ ok: true, value: string }`",
            "value: no field `value` in `{ ok: false, message: string }`"
        ]
    );
}

#[test]
fn an_empty_table_in_a_field_says_where_to_put_the_type() {
    let source = "local state = { items = {} }\nstate.items[1] = 'a'";
    assert_eq!(errors(source), ["1: cannot index `{}` with `integer`"]);
    assert_eq!(
        helps(source),
        ["declare the type of `state` with a field like `items: {string}`"]
    );
}
