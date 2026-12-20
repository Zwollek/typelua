use typelua_syntax::{lex, parse};

use super::{errors, helps, passes};
use crate::{ModuleLoader, Program, SourceFile};

// Modules by name: `app.geometry` is the file `app/geometry.tlua` or `app/geometry.d.tlua`.
struct Files(Vec<(String, String)>);

impl ModuleLoader for Files {
    fn load(&self, name: &str) -> Option<SourceFile> {
        let base = name.replace('.', "/");
        let paths = [format!("{base}.tlua"), format!("{base}.d.tlua")];
        let (path, source) = self.0.iter().find(|(file, _)| paths.contains(file))?;
        Some(SourceFile {
            path: path.clone(),
            source: source.clone(),
        })
    }
}

struct Run {
    // The errors of `main.tlua`.
    errors: Vec<String>,
    has_broken_module: bool,
    // The errors of the required files, with the path in front.
    modules: Vec<String>,
}

fn run(files: &[(&str, &str)], main: &str) -> Run {
    let files = files
        .iter()
        .map(|&(path, source)| (path.to_string(), source.to_string()))
        .collect();
    let mut program = Program::new(Box::new(Files(files)));
    let lexed = lex(main);
    let parsed = parse(&lexed.tokens, main);
    assert!(lexed.errors.is_empty() && parsed.errors.is_empty());
    let checked = program.check(&parsed.chunk, main, "main.tlua");
    let mut modules = Vec::new();
    for file in program.take_module_errors() {
        for error in file.errors {
            let text = &file.source[error.span.start..error.span.end];
            modules.push(format!("{} {}: {}", file.path, text, error.kind));
        }
    }
    Run {
        errors: checked
            .errors
            .iter()
            .map(|error| format!("{}: {}", error.span.text(main), error.kind))
            .collect(),
        has_broken_module: checked.has_broken_module,
        modules,
    }
}

fn clean(files: &[(&str, &str)], main: &str) {
    let run = run(files, main);
    assert_eq!(run.errors, Vec::<String>::new(), "for {main:?}");
    assert_eq!(run.modules, Vec::<String>::new(), "for {main:?}");
    assert!(!run.has_broken_module);
}

const GEOMETRY: &str = "\
export type Point = { x: number, y: number }
export type Box<T> = { value: T }
type Hidden = { secret: string }
type Geometry = {}
local M: Geometry = {}
function M.origin(): Point
  return { x = 0, y = 0 }
end
function M.length(p: Point): number
  return math.sqrt(p.x * p.x + p.y * p.y)
end
return M
";

#[test]
fn require_gives_what_the_file_returns() {
    let files = [("geometry.tlua", GEOMETRY)];
    clean(
        &files,
        "local geometry = require('geometry')\nlocal n: number = geometry.length(geometry.origin())",
    );
    let run = run(
        &files,
        "local geometry = require('geometry')\nlocal s: string = geometry.length({ x = 1, y = 2 })\ngeometry.area()",
    );
    assert_eq!(
        run.errors,
        [
            "geometry.length({ x = 1, y = 2 }): expected `string`, found `number`",
            "area: no field `area` in `Geometry`"
        ]
    );
    assert!(!run.has_broken_module);
}

#[test]
fn a_dotted_name_is_a_folder() {
    clean(
        &[("app/geometry.tlua", GEOMETRY)],
        "local geometry = require('app.geometry')\nlocal p = geometry.origin()",
    );
}

#[test]
fn a_file_without_return_gives_a_boolean() {
    let run = run(
        &[("setup.tlua", "print('ready')")],
        "local n: number = require('setup')",
    );
    assert_eq!(
        run.errors,
        ["require('setup'): expected `number`, found `boolean`"]
    );
}

#[test]
fn exported_types_are_used_through_the_variable() {
    let files = [("geometry.tlua", GEOMETRY)];
    clean(
        &files,
        "local geometry = require('geometry')\nlocal p: geometry.Point = { x = 1, y = 2 }\nlocal b: geometry.Box<number> = { value = 1 }",
    );
    let run = run(
        &files,
        "local geometry = require('geometry')\nlocal p: geometry.Point = { x = 1 }\nlocal b: geometry.Box = { value = 1 }",
    );
    assert_eq!(
        run.errors,
        [
            "p: missing field `y`",
            "geometry.Box: type `Box` takes 1 type argument, found 0"
        ]
    );
}

#[test]
fn exported_types_can_be_used_above_the_require() {
    clean(
        &[("geometry.tlua", GEOMETRY)],
        "type Path = { points: {geometry.Point} }\nlocal geometry = require('geometry')\nlocal path: Path = { points = { geometry.origin() } }",
    );
}

#[test]
fn a_type_without_export_is_private() {
    let files = [("geometry.tlua", GEOMETRY)];
    let run = run(
        &files,
        "local geometry = require('geometry')\nlocal a: geometry.Hidden\nlocal b: geometry.Pont\nlocal c: other.Point\nlocal d: geometry.a.Point",
    );
    assert_eq!(
        run.errors,
        [
            "Hidden: module `geometry` exports no type `Hidden`",
            "Pont: module `geometry` exports no type `Pont`",
            "other: `other` is not a required module",
            "geometry: `geometry` is not a required module"
        ]
    );
}

#[test]
fn export_must_be_at_the_top_of_a_file() {
    assert_eq!(
        errors("export type A = number\ndo\n  export type B = number\nend"),
        ["export: `export type` must be at the top of a file"]
    );
}

#[test]
fn a_missing_module_is_an_error() {
    let source = "local json = require('vendor.json')";
    assert_eq!(
        errors(source),
        ["'vendor.json': module `vendor.json` not found"]
    );
    assert_eq!(
        helps(source),
        [
            "no `vendor/json.tlua`, `vendor/json.d.tlua` or `vendor/json/init.tlua` was found; a cast like `require(\"vendor.json\") as any` needs no file"
        ]
    );
}

#[test]
fn a_type_of_a_missing_module_is_not_a_second_error() {
    assert_eq!(
        errors("local json = require('json')\nlocal value: json.Value"),
        ["'json': module `json` not found"]
    );
}

#[test]
fn a_cast_says_what_the_module_is() {
    passes("local json = require('cjson') as any\njson.encode({})");
    passes(
        "type Json = { encode: (value: any) -> string }\nlocal json = require('cjson') as Json\nlocal s: string = json.encode(1)",
    );
    assert_eq!(
        errors("local json = require(5) as any"),
        ["5: expected `string`, found `integer`"]
    );
}

#[test]
fn require_needs_a_literal() {
    let source = "local name = 'a'\nlocal m = require(name)";
    assert_eq!(errors(source), ["name: `require` needs a string literal"]);
    assert_eq!(
        helps(source),
        ["say what the module is: `require(name) as Type`"]
    );
    passes("local name = 'a'\nlocal m = require(name) as any");
    assert_eq!(
        errors("require()"),
        ["require(): expected 1 argument, found 0"]
    );
}

#[test]
fn a_hidden_require_is_a_plain_function() {
    passes(
        "local function require(name: string): integer return 1 end\nlocal n: integer = require('x')",
    );
}

#[test]
fn files_that_require_each_other_are_an_error() {
    let run = run(
        &[
            ("a.tlua", "local b = require('b')\nreturn {}"),
            ("b.tlua", "local a = require('a')\nreturn {}"),
        ],
        "local a = require('a')",
    );
    assert_eq!(run.errors, Vec::<String>::new());
    assert!(run.has_broken_module);
    assert_eq!(
        run.modules,
        ["b.tlua require('a'): circular require: `a.tlua` requires `b.tlua` requires `a.tlua`"]
    );
}

#[test]
fn a_file_that_requires_its_main_file_is_an_error() {
    let run = run(
        &[
            ("main.tlua", "local a = require('a')"),
            ("a.tlua", "local main = require('main')\nreturn {}"),
        ],
        "local a = require('a')",
    );
    assert_eq!(
        run.modules,
        [
            "a.tlua require('main'): circular require: `main.tlua` requires `a.tlua` requires `main.tlua`"
        ]
    );
}

#[test]
fn the_errors_of_a_module_are_reported_once_under_its_file() {
    let run = run(
        &[
            ("broken.tlua", "local n: number = 'a'\nreturn { value = n }"),
            (
                "middle.tlua",
                "local broken = require('broken')\nreturn broken",
            ),
        ],
        "local one = require('broken')\nlocal two = require('middle')\nlocal three = require('broken')\nlocal n: number = one.value",
    );
    assert_eq!(run.errors, Vec::<String>::new());
    assert!(run.has_broken_module);
    assert_eq!(
        run.modules,
        ["broken.tlua 'a': expected `number`, found `string`"]
    );
}

#[test]
fn syntax_errors_of_a_module_are_reported_under_its_file() {
    let run = run(
        &[("broken.tlua", "local = 1")],
        "local broken = require('broken')\nlocal n: number = broken.value\nlocal p: broken.Point",
    );
    assert_eq!(run.errors, Vec::<String>::new());
    assert!(run.has_broken_module);
    assert_eq!(run.modules.len(), 1);
    assert!(run.modules[0].starts_with("broken.tlua "));
}

#[test]
fn a_module_is_checked_once() {
    let run = run(
        &[
            ("shared.tlua", "export type Id = { id: integer }\nreturn {}"),
            (
                "a.tlua",
                "local shared = require('shared')\ntype A = {}\nlocal M: A = {}\nfunction M.make(): shared.Id return { id = 1 } end\nreturn M",
            ),
        ],
        "local shared = require('shared')\nlocal a = require('a')\nlocal id: shared.Id = a.make()",
    );
    assert_eq!(run.errors, Vec::<String>::new());
    assert_eq!(run.modules, Vec::<String>::new());
}

#[test]
fn only_a_declaration_file_can_return_a_local_without_a_value() {
    let socket = "local socket: { connect: (host: string) -> integer }\nreturn socket";
    let main = "local socket = require('socket')\nsocket.connect('localhost')";
    clean(&[("socket.d.tlua", socket)], main);
    let run = run(&[("socket.tlua", socket)], main);
    assert_eq!(
        run.modules,
        ["socket.tlua socket: variable `socket` is used before it is assigned"]
    );
}

#[test]
fn a_declaration_file_describes_a_module() {
    let socket = "\
export type Socket = { send: (self: Socket, data: string) -> integer }
local socket: { connect: (host: string, port: integer) -> Socket }
return socket
";
    let files = [("socket.d.tlua", socket)];
    clean(
        &files,
        "local socket = require('socket')\nlocal s: socket.Socket = socket.connect('localhost', 80)\nlocal sent: integer = s:send('hi')",
    );
    let run = run(
        &files,
        "local socket = require('socket')\nsocket.connect('localhost', '80')",
    );
    assert_eq!(run.errors, ["'80': expected `integer`, found `string`"]);
}

#[test]
fn a_file_is_not_checked_twice_as_main_and_as_module() {
    let files = vec![(
        "a.tlua".to_string(),
        "local n: number = 'a'\nreturn {}".to_string(),
    )];
    let mut program = Program::new(Box::new(Files(files)));
    let main = "local a = require('a')";
    let lexed = lex(main);
    let parsed = parse(&lexed.tokens, main);
    let first = program.check(&parsed.chunk, main, "main.tlua");
    assert!(first.has_broken_module);
    assert_eq!(program.take_module_errors().len(), 1);

    let a = "local n: number = 'a'\nreturn {}";
    let lexed = lex(a);
    let parsed = parse(&lexed.tokens, a);
    let again = program.check(&parsed.chunk, a, "a.tlua");
    assert_eq!(again.errors.len(), 1);
    assert!(program.take_module_errors().is_empty());
}
