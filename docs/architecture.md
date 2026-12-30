# Architecture

How the code is laid out, for reading or changing it. The language itself is described in the [guide](README.md).

## The path of a file

```text
source text
  -> lex      tokens         typelua-syntax
  -> parse    syntax tree    typelua-syntax
  -> check    errors         typelua-check
  -> erase    Lua text       typelua-compiler
```

`Compiler::compile` in [`typelua-compiler/src/lib.rs`](../crates/typelua-compiler/src/lib.rs) runs these steps in order. It stops after parsing when there are syntax errors, and it writes Lua only when the checker found nothing.

## Crates

| Crate | Role | Start reading at |
|---|---|---|
| [`typelua-syntax`](../crates/typelua-syntax) | lexer, parser and syntax tree | [`src/ast.rs`](../crates/typelua-syntax/src/ast.rs) |
| [`typelua-check`](../crates/typelua-check) | name and type checker | [`src/checker/mod.rs`](../crates/typelua-check/src/checker/mod.rs) |
| [`typelua-compiler`](../crates/typelua-compiler) | runs the steps and removes the types | [`src/lib.rs`](../crates/typelua-compiler/src/lib.rs) |
| [`typelua-cli`](../crates/typelua-cli) | the `typelua` command | [`src/main.rs`](../crates/typelua-cli/src/main.rs) |

Each crate uses only the ones above it.

## Syntax

- A token or a node holds a `Span` of bytes and no text. The text of a name or a number is read from the source when it is needed.
- The lexer and the parser go on after a mistake and return their errors next to the result. An `Error` node stands where something did not parse.
- Types are parsed in [`parser/types/`](../crates/typelua-syntax/src/parser/types/mod.rs), everything else in [`parser/mod.rs`](../crates/typelua-syntax/src/parser/mod.rs).

## Checker

- A `Program` owns the `TypeTable` and the checked files. Each file gets its own `Checker`, and a file is checked once however many times it is required.
- A type is a `TypeId` into the `TypeTable`, which stores each distinct type once. An alias is kept by name and expanded when its fields are needed.
- The files in [`checker/`](../crates/typelua-check/src/checker) follow the language: `statements.rs`, `expressions.rs`, `functions.rs`, `tables.rs`, `operators.rs`, `generics.rs`, `narrow.rs`. `annotations.rs` turns written types into `TypeId`s.
- [`relations.rs`](../crates/typelua-check/src/relations.rs) decides whether one type fits another. [`scope.rs`](../crates/typelua-check/src/scope.rs) holds the variables with their declared and narrowed types.
- The standard library is a declaration file, [`default/stdlib.d.tlua`](../crates/typelua-check/src/default/stdlib.d.tlua), built into the binary and checked once for a `Program`. Functions whose result depends on the arguments, like `select` and `setmetatable`, are in `builtins.rs`.
- The checker does not read files. `require` asks a `ModuleLoader`, and the command line gives it one that looks in folders ([`loader.rs`](../crates/typelua-cli/src/loader.rs)).

## Compiler

[`erase/mod.rs`](../crates/typelua-compiler/src/erase/mod.rs) walks the tree and collects edits: a piece of the source and what goes in its place. The output is the source with the edits applied. Line breaks inside a removed piece stay, so every line of the Lua has the number it had in the source.

## Command line

[`main.rs`](../crates/typelua-cli/src/main.rs) reads the arguments and the files, [`render.rs`](../crates/typelua-cli/src/render.rs) prints an error with its source line, and [`line_index.rs`](../crates/typelua-cli/src/line_index.rs) turns a byte offset into a line and a column.

## Tests

Every crate keeps its tests in `src/tests/`, one file for a topic. The programs in [`examples/`](../examples) pass the checker, and each file in [`examples/errors/`](../examples/errors) fails it. `cargo test` does not run them.

```sh
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
```
