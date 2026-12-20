mod core;
mod functions;
mod generics;
mod modules;
mod names;
mod narrowing;
mod operators;
mod stdlib;
mod tables;

use typelua_syntax::{lex, parse};

use crate::{CheckError, CheckErrorKind, check};

fn check_source(source: &str) -> Vec<CheckError> {
    let lexed = lex(source);
    let parsed = parse(&lexed.tokens, source);
    assert!(
        lexed.errors.is_empty() && parsed.errors.is_empty(),
        "syntax errors for {source:?}: {:?} {:?}",
        lexed.errors,
        parsed.errors
    );
    check(&parsed.chunk, source)
}

/// `local x: number = "a"` gives ``"a": expected `number`, found `string` ``.
fn errors(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .map(|error| format!("{}: {}", error.span.text(source), error.kind))
        .collect()
}

fn helps(source: &str) -> Vec<String> {
    check_source(source)
        .into_iter()
        .filter_map(|error| error.help)
        .collect()
}

fn passes(source: &str) {
    assert_eq!(errors(source), Vec::<String>::new(), "for {source:?}");
}

const DECLARATIONS: &str = concat!(
    "global i: integer, n: number, s: string, b: boolean\n",
    "global a: any, u: unknown, maybe: number?, either: integer | number\n",
    "global list: {string}, map: { [string]: number }, point: { x: number }\n",
    "global state: \"on\" | \"off\", f: () -> ()\n",
);

/// The type of an expression over the variables in `DECLARATIONS`.
fn type_of(expression: &str) -> String {
    type_after(DECLARATIONS, expression)
}

/// The type of an expression at the end of `source`.
fn type_after(source: &str, expression: &str) -> String {
    let source = format!("{source}\nlocal probe: never = {expression}");
    let mut found_types = Vec::new();
    for error in check_source(&source) {
        match error.kind {
            CheckErrorKind::Mismatch { found, .. } => found_types.push(found),
            other => panic!("unexpected error for {expression:?}: {other}"),
        }
    }
    assert_eq!(found_types.len(), 1, "for {expression:?}");
    found_types.remove(0)
}

/// The errors of an expression over the variables in `DECLARATIONS`.
fn expression_errors(expression: &str) -> Vec<String> {
    let source = format!("{DECLARATIONS}local probe: any = {expression}");
    errors(&source)
}

fn expression_helps(expression: &str) -> Vec<String> {
    let source = format!("{DECLARATIONS}local probe: any = {expression}");
    helps(&source)
}
