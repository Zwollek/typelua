use super::narrowing::found;
use super::{errors, helps, passes, type_after};

const VALUES: &str = "local list: {string}, map: { [string]: number }, s: string = {}, {}, ''\n";

#[test]
fn basic_functions_have_types() {
    assert_eq!(type_after("", "tostring(1)"), "string");
    assert_eq!(type_after("", "tonumber('1')"), "number?");
    assert_eq!(type_after("", "type(1)"), "string");
    assert_eq!(type_after("", "_VERSION"), "string");
    passes("print()\nprint(1, 'a', nil, {})");
}

#[test]
fn calls_of_standard_functions_are_checked() {
    assert_eq!(
        errors("tostring(1, 2)\ntonumber('1', 'x')"),
        [
            "2: expected 0 to 1 argument, found 2",
            "'x': expected `integer?`, found `string`"
        ]
    );
}

#[test]
fn a_misspelled_library_function_gets_help() {
    let source = "local n = math.flor(1.5)";
    assert_eq!(
        errors(source),
        [
            "flor: no field `flor` in `{ abs: <T>(T) -> T, acos: (number) -> number, asin: (number) -> number, atan: (number, number?) -> number, ceil: (number) -> integer, ... }`"
        ]
    );
    assert_eq!(helps(source), ["there is a field `floor`"]);
    assert_eq!(helps("local n = math.pie"), ["there is a field `pi`"]);
}

#[test]
fn ipairs_gives_the_index_and_the_element() {
    let source =
        format!("{VALUES}for i, item in ipairs(list) do local p: never, q: never = i, item end");
    assert_eq!(found(&source), ["integer", "string"]);
    assert_eq!(
        errors(&format!("{VALUES}for i, item in ipairs(map) do end")),
        ["map: expected `{T}`, found `{ [string]: number }`"]
    );
}

#[test]
fn ipairs_on_a_map_points_to_pairs() {
    let help = "use `pairs` for a table without integer keys";
    assert_eq!(
        helps(&format!("{VALUES}for i, item in ipairs(map) do end")),
        [help]
    );
    assert_eq!(
        helps("local point = { x = 1 }\nfor i, item in ipairs(point) do end"),
        [help]
    );
    assert!(helps("for i, item in ipairs(5) do end").is_empty());
}

#[test]
fn pairs_gives_the_key_and_the_value() {
    let source = format!(
        "{VALUES}for key, value in pairs(map) do local p: never, q: never = key, value end"
    );
    assert_eq!(found(&source), ["string", "number"]);
    let source = format!(
        "{VALUES}for key, value in pairs(list) do local p: never, q: never = key, value end"
    );
    assert_eq!(found(&source), ["integer", "string"]);
}

#[test]
fn pairs_over_fields_gives_strings_and_every_field_type() {
    let source = "local point = { x = 1, name = 'a' }\nfor key, value in pairs(point) do local p: never, q: never = key, value end";
    assert_eq!(found(source), ["string", "integer | string"]);
}

#[test]
fn next_gives_an_optional_key() {
    let source =
        format!("{VALUES}local key, value = next(map)\nlocal p: never, q: never = key, value");
    assert_eq!(found(&source), ["string?", "number"]);
}

#[test]
fn a_for_loop_calls_its_iterator_with_the_state() {
    let source =
        format!("{VALUES}for key, value in next, map do local p: never, q: never = key, value end");
    assert_eq!(found(&source), ["string", "number"]);
    assert_eq!(
        errors(&format!("{VALUES}for key in next, s do end")),
        ["s: expected `{ [K]: V }`, found `string`"]
    );
    assert_eq!(
        errors(
            "local function step(limit: integer, i: integer): integer? return nil end\nfor i in step do end"
        ),
        ["step: expected `integer`, found `nil`"]
    );
    passes(
        "local function step(limit: integer, i: integer): integer? return nil end\nfor i in step, 3, 0 do end",
    );
}

#[test]
fn a_for_loop_needs_a_function() {
    assert_eq!(errors("for i in 5 do end"), ["5: cannot call `integer`"]);
    passes("local next_item: any\nfor a, b in next_item do local s: string = a end");
}

#[test]
fn a_for_loop_takes_the_results_of_its_iterator() {
    let source = "local function count(): (() -> (integer?, string))\n  return function() return nil, '' end\nend\nfor i, name in count() do local p: never, q: never = i, name end";
    assert_eq!(found(source), ["integer", "string"]);
}

#[test]
fn the_first_loop_variable_is_read_only() {
    let source = format!("{VALUES}for i, item in ipairs(list) do item = 'x' i = 2 end");
    assert_eq!(
        errors(&source),
        ["i: assignment to a read-only variable `i`"]
    );
}

#[test]
fn a_string_has_the_methods_of_the_string_library() {
    let source =
        format!("{VALUES}local p: never, q: never, r: never = s:upper(), s:len(), ('x'):rep(3)");
    assert_eq!(found(&source), ["string", "integer", "string"]);
    assert_eq!(
        errors(&format!("{VALUES}s:sub('a')\ns:uper()\nlocal n = s.len")),
        [
            "'a': expected `integer`, found `string`",
            "uper: no field `uper` in `string`"
        ]
    );
    assert_eq!(
        helps(&format!("{VALUES}s:uper()")),
        ["there is a field `upper`"]
    );
}

#[test]
fn a_string_has_no_elements() {
    assert_eq!(
        errors(&format!("{VALUES}local c = s[1]")),
        ["s: cannot index `string`"]
    );
}

#[test]
fn gmatch_gives_strings() {
    let source = format!("{VALUES}for word in s:gmatch('%a+') do local p: never = word end");
    assert_eq!(found(&source), ["string"]);
}

#[test]
fn string_functions_have_types() {
    let source =
        format!("{VALUES}local p: never, q: never = string.format('%d', 1), string.byte(s)");
    assert_eq!(found(&source), ["string", "integer"]);
    let source =
        format!("{VALUES}local first, last = s:find('a')\nlocal p: never, q: never = first, last");
    assert_eq!(found(&source), ["integer?", "integer?"]);
}

#[test]
fn table_insert_checks_the_element() {
    passes(&format!(
        "{VALUES}table.insert(list, 'a')\ntable.insert(list, 1, 'b')"
    ));
    assert_eq!(
        errors(&format!(
            "{VALUES}table.insert(list, 1)\ntable.insert(list, 'a', 'b')\ntable.insert(list)"
        )),
        [
            "1: expected `string`, found `integer`",
            "'a': expected `integer`, found `string`",
            "table.insert(list): expected 2 arguments, found 1"
        ]
    );
}

#[test]
fn table_insert_gives_an_empty_table_its_type() {
    let source = "local parts = {}\ntable.insert(parts, 'a')\ntable.insert(parts, 'b')";
    assert_eq!(type_after(source, "parts"), "{string}");
    assert_eq!(type_after(source, "table.concat(parts, ', ')"), "string");
    assert_eq!(
        errors(&format!("{source}\ntable.insert(parts, 1)")),
        ["1: expected `string`, found `integer`"]
    );
}

#[test]
fn table_functions_keep_the_element_type() {
    let source =
        format!("{VALUES}local p: never, q: never = table.remove(list), table.unpack(list)");
    assert_eq!(found(&source), ["string?", "string"]);
    passes(&format!(
        "{VALUES}table.sort(list)\ntable.sort(list, function(a, b) return #a < #b end)"
    ));
    assert_eq!(
        errors(&format!(
            "{VALUES}table.sort(list, function(a, b) return a - b end)"
        )),
        [
            "a: cannot use `-` on `string`",
            "b: cannot use `-` on `string`"
        ]
    );
    assert_eq!(
        type_after("", "table.pack(1, 2)"),
        "{ n: integer, [integer]: integer }"
    );
}

#[test]
fn concat_takes_strings_and_numbers() {
    passes(&format!(
        "{VALUES}local a = table.concat(list)\nlocal b = table.concat({{ 1, 2.5 }}, ', ')"
    ));
    assert_eq!(
        errors("local c = table.concat({ true })"),
        ["true: expected `number | string`, found `boolean`"]
    );
}

#[test]
fn math_functions_have_types() {
    assert_eq!(type_after("", "math.floor(1.5)"), "integer");
    assert_eq!(type_after("", "math.sqrt(2)"), "number");
    assert_eq!(type_after("", "math.pi"), "number");
    assert_eq!(type_after("", "math.abs(-1)"), "integer");
    assert_eq!(type_after("", "math.max(1, 2)"), "integer");
    assert_eq!(type_after("", "math.max(1, 2.5)"), "number");
    assert_eq!(
        errors("local n = math.sqrt('a')\nlocal m = math.max('a', 1)"),
        [
            "'a': expected `number`, found `string`",
            "'a': expected `number`, found `string`"
        ]
    );
}

#[test]
fn select_counts_or_gives_the_rest() {
    let source = "local function f(...: string)\n  local p: never, q: never = select('#', ...), select(2, ...)\nend";
    assert_eq!(found(source), ["integer", "string"]);
    assert_eq!(
        errors("local n = select('x', 1)"),
        ["'x': expected `integer`, found `string`"]
    );
}

#[test]
fn pcall_checks_the_arguments_of_the_function() {
    let source = "local function f(n: number): string return '' end\n";
    passes(&format!(
        "{source}local ok, value = pcall(f, 1)\nlocal b: boolean = ok\nlocal s: string = value"
    ));
    assert_eq!(
        errors(&format!("{source}pcall(f, 'a')\npcall(f)\npcall(5)")),
        [
            "'a': expected `number`, found `string`",
            "pcall(f): expected 1 argument, found 0",
            "5: cannot call `integer`"
        ]
    );
}

#[test]
fn io_read_takes_its_results_from_the_format() {
    assert_eq!(type_after("", "io.read('n')"), "number?");
    assert_eq!(type_after("", "io.read('*n')"), "number?");
    assert_eq!(type_after("", "io.read('l')"), "string?");
    assert_eq!(type_after("", "io.read('a')"), "string");
    assert_eq!(type_after("", "io.read(5)"), "string?");
    assert_eq!(type_after("", "io.read()"), "string?");
    passes("local format = 'n'\nlocal x: integer = io.read(format)");
    passes("local a, b = io.read('n', 'l')\nlocal x: number, y: string = a or 0, b or ''");
}

const OPEN: &str = "local file = assert(io.open('data.txt'))";

#[test]
fn a_file_handle_has_the_type_file() {
    assert_eq!(type_after("", "io.open('data.txt')"), "File?");
    assert_eq!(type_after("", "io.stdout"), "File");
    passes("local function close(file: File) file:close() end\nclose(io.stdin)");
    passes(&format!("{OPEN}\nfile:write('a', 1)\nfile:seek('set', 0)"));
    assert_eq!(
        errors(&format!("{OPEN}\nfile:rewind()")),
        ["rewind: no field `rewind` in `File`"]
    );
    assert_eq!(
        errors("local file = io.open('data.txt')\nfile:close()"),
        ["file: cannot index `File?`"]
    );
}

#[test]
fn a_file_reads_by_its_format() {
    assert_eq!(type_after(OPEN, "file:read('n')"), "number?");
    assert_eq!(type_after(OPEN, "file:read()"), "string?");
    assert_eq!(type_after(OPEN, "file:read('a')"), "string");
    assert_eq!(
        errors(&format!("{OPEN}\nfile:read(true)")),
        ["true: expected `integer | string`, found `boolean`"]
    );
}

#[test]
fn lines_give_what_the_format_reads() {
    passes(&format!(
        "{OPEN}\nfor line in file:lines() do local s: string = line end"
    ));
    passes(&format!(
        "{OPEN}\nfor n in file:lines('n') do local x: number = n end"
    ));
    passes("for line in io.lines('data.txt') do local s: string = line end");
    assert_eq!(
        errors("for line in io.lines(1) do end"),
        ["1: expected `string?`, found `integer`"]
    );
}

#[test]
fn os_date_gives_a_table_for_the_table_format() {
    assert_eq!(type_after("", "os.date()"), "string");
    assert_eq!(type_after("", "os.date('%Y')"), "string");
    assert_eq!(type_after("", "os.date('*t').year"), "integer");
    assert_eq!(type_after("", "os.date('!*t', 0).isdst"), "boolean");
    passes("local format = '%Y'\nlocal x: integer = os.date(format)");
    assert_eq!(
        errors("local t = os.date('*t', 'now')"),
        ["'now': expected `integer?`, found `string`"]
    );
}

#[test]
fn setmetatable_gives_back_its_table() {
    assert_eq!(
        type_after("local t = setmetatable({ x = 1 }, {})", "t"),
        "{ x: integer }"
    );
}

#[test]
fn a_call_that_never_returns_ends_the_path() {
    passes(
        "local function f(x: integer?): integer\n  if x == nil then os.exit(1) end\n  return x\nend",
    );
}

#[test]
fn os_and_io_have_types() {
    assert_eq!(type_after("", "os.time()"), "integer");
    assert_eq!(type_after("", "os.getenv('HOME')"), "string?");
    passes(
        "io.write('a', 1, 2.5)\nlocal file = io.open('x')\nfor line in io.lines('x') do print(line) end",
    );
    assert_eq!(
        errors("io.write({})"),
        ["{}: expected `number | string`, found `{}`"]
    );
}

#[test]
fn a_standard_name_can_be_hidden() {
    assert_eq!(
        errors("local print = 1\nprint('a')"),
        ["print: cannot call `integer`"]
    );
    passes(
        "local function tostring(n: number): number return n end\nlocal n: number = tostring(1)",
    );
}

#[test]
fn a_standard_name_keeps_its_type() {
    assert_eq!(
        errors("print = 5"),
        ["5: expected `(...any) -> ()`, found `integer`"]
    );
    passes("print = function(...: any) end");
}

#[test]
fn table_create_takes_the_type_of_its_place() {
    passes("local xs: {number} = table.create(8)\nxs[1] = 1.5");
    assert_eq!(
        errors("local xs: {number} = table.create(8)\nxs[1] = 'a'"),
        ["'a': expected `number`, found `string`"]
    );
}
