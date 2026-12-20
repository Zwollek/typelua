# Typelua

> **Status:** This project was created for fun. It is not meant for production.

Typelua is a typed language that compiles to Lua. It checks `.tlua` files and writes plain Lua 5.4 or 5.5 code with the types removed.

## Relation to Lua

Typelua is an independent project. It is not affiliated with or endorsed by Lua.org or PUC-Rio, and it contains no code from the Lua distribution. [Lua](https://www.lua.org) is designed and maintained at PUC-Rio and is distributed under the MIT license.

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

`typelua build` writes the same program without the types. The `type` lines become empty, so line numbers stay the same:

<!-- output -->

```lua




local function area(shape)
  if shape.kind == "circle" then
    return math.pi * shape.radius ^ 2
  end
  return shape.width * shape.height
end

print(area({ kind = "circle", radius = 1 }))
```

A mistake is reported with its place in the source and, where there is a usual fix, a hint:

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
- Inference for local variables and function results
- `nil` safety with optional types and narrowing by `if`, `type()`, `assert` and `or`
- Records, arrays, maps and tagged unions
- Generic functions and aliases, with constraints
- Classes through metatables, including operators like `__add` and `__call`
- A typed standard library
- Modules with `require`, `export type` and `.d.tlua` declaration files
- Output that keeps the line numbers of the source

## Install

Typelua is built from source and needs Rust 1.85 or newer.

```sh
git clone https://github.com/Zwollek/typelua
cd typelua
cargo install --path crates/typelua-cli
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

|                                            |                                    |
| ------------------------------------------ | ---------------------------------- |
| [Getting started](docs/getting-started.md) | [Generics](docs/generics.md)       |
| [Types](docs/types.md)                     | [Classes](docs/classes.md)         |
| [Functions](docs/functions.md)             | [Modules](docs/modules.md)         |
| [Tables](docs/tables.md)                   | [Standard library](docs/stdlib.md) |
| [Narrowing](docs/narrowing.md)             | [Command line](docs/cli.md)        |

Runnable programs for every topic are in [`examples/`](examples), and files with deliberate mistakes in [`examples/errors/`](examples/errors).

## Project layout

| Crate                                         | Role                                                 |
| --------------------------------------------- | ---------------------------------------------------- |
| [`typelua-syntax`](crates/typelua-syntax)     | lexer, parser and syntax tree                        |
| [`typelua-check`](crates/typelua-check)       | name and type checker, standard library declarations |
| [`typelua-compiler`](crates/typelua-compiler) | runs the checks and removes the types                |
| [`typelua-cli`](crates/typelua-cli)           | the `typelua` command                                |

## License

[MIT](LICENSE)
