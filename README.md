# Typelua

Typelua is a typed language that compiles to Lua. It checks `.tlua` files and writes plain Lua 5.4 or 5.5 code with the types removed.

> **Status:** This project was created for fun. It is not meant for production. See [Limitations](docs/limitations.md).

## Example

```lua
type Shape =
  | { kind: "circle", radius: number }
  | { kind: "rect", width: number, height: number }

local function area(shape: Shape): number
  if shape.kind == "circle" then
    return math.pi * shape.radius ^ 2
  end
  return shape.width * shape.height
end

print(area({ kind = "circle", radius = 1 }))
```

Inside the `if`, `shape` is the circle. After it, only the rectangle is left.

`typelua build` writes the same program without the types. Removed lines stay empty, so a line number in a Lua error points at the same line of the `.tlua` file.

With `radius` misspelled on line 7, `typelua check` reports:

```text
error: no field `radus` in `{ kind: "circle", radius: number }`
 --> shapes.tlua:7:28
  |
7 |     return math.pi * shape.radus ^ 2
  |                            ^^^^^
  |
  = help: there is a field `radius`
```

## Features

- Types for locals, functions, tables and globals, in Lua 5.4 and 5.5 syntax
- Strict checks: parameters need types, and nothing becomes `any` unless it is written
- Inference for local variables and function results
- `nil` safety with optional types and narrowing by `if`, `type()`, `assert` and `or`
- Records, arrays, maps and tagged unions
- Generic functions and aliases, with constraints
- Classes through metatables, including operators like `__add` and `__call`
- A typed standard library
- Modules with `require`, `export type` and `.d.tlua` declaration files
- Error messages with a `help:` line for frequent mistakes

## What it catches

A value that can be `nil`:

```lua
local name: string? = os.getenv("USER")
print(name:upper())
```

```text
error: cannot index `string?`
  = help: this value can be `nil`; check for `nil` first
```

A float in a variable that holds integers:

```lua
local count = 0
count = count + 0.5
```

```text
error: expected `integer`, found `number`
  = help: declare `count` with a type that accepts both: `count: number`
```

A result of a generic function used as the wrong type:

```lua
local function first<T>(items: {T}): T?
  return items[1]
end

local n: number = first({ "a", "b" })
```

```text
error: expected `number`, found `string?`
```

## Install

Typelua is built from source and needs Rust 1.85 or newer.

```sh
git clone https://github.com/Zwollek/typelua
cd typelua
cargo install --path crates/typelua-cli
```

Then, in the same folder:

```sh
typelua build examples/tagged_union.tlua -o -   # print the Lua
typelua check examples/errors/tables.tlua       # see some errors
```

## Usage

```sh
typelua check main.tlua            # report errors
typelua build main.tlua            # write main.lua
typelua build main.tlua -o -       # print the Lua
typelua check main.tlua --path lib # look for required modules in lib/ too
```

## Documentation

The guide is in [`docs/`](docs/README.md):

- [Getting started](docs/getting-started.md)
- [Types](docs/types.md), [Functions](docs/functions.md), [Tables](docs/tables.md)
- [Narrowing](docs/narrowing.md), [Generics](docs/generics.md), [Classes](docs/classes.md)
- [Modules](docs/modules.md), [Standard library](docs/stdlib.md), [Command line](docs/cli.md)
- [Limitations](docs/limitations.md): what the checker does not catch
- [Architecture](docs/architecture.md): how the code is laid out

Runnable programs for every topic are in [`examples/`](examples), and files with deliberate mistakes in [`examples/errors/`](examples/errors).

## Project layout

| Crate                                         | Role                                                 |
| --------------------------------------------- | ---------------------------------------------------- |
| [`typelua-syntax`](crates/typelua-syntax)     | lexer, parser and syntax tree                        |
| [`typelua-check`](crates/typelua-check)       | name and type checker, standard library declarations |
| [`typelua-compiler`](crates/typelua-compiler) | runs the checks and removes the types                |
| [`typelua-cli`](crates/typelua-cli)           | the `typelua` command                                |

More in [Architecture](docs/architecture.md).

## Relation to Lua

Typelua is an independent project. It is not affiliated with or endorsed by Lua.org or PUC-Rio, and it contains no code from the Lua distribution. [Lua](https://www.lua.org) is designed and maintained at PUC-Rio and is distributed under the MIT license.

## License

[MIT](LICENSE)
