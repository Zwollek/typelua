//! Compiler from TypeLua to Lua.

use typelua_check::check;
use typelua_syntax::{lex, parse};

/// Compiles TypeLua source to Lua.
// IMPORTANT
// - For 5.4, strip `global`.
pub fn compile(source: &str) -> Result<String, String> {
    let lexed = lex(source);
    let parsed = parse(&lexed.tokens, source);
    if !lexed.errors.is_empty() || !parsed.errors.is_empty() {
        return Err(format!("{:?}\n{:?}", lexed.errors, parsed.errors));
    }

    let errors = check(&parsed.chunk, source);
    if !errors.is_empty() {
        return Err(format!("{errors:?}"));
    }

    Ok(source.to_owned())
}
