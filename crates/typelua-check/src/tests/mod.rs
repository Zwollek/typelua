mod core;
mod names;

use crate::{CheckError, check};
use typelua_syntax::{lex, parse};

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
