# Getting started

## Install

Typelua is built from source and needs Rust 1.85 or newer.

```sh
git clone https://github.com/Zwollek/typelua
cd typelua
cargo install --path crates/typelua-cli
```

This installs the `typelua` command.

## A first file

Save this as `hello.tlua`:

```lua
local function greet(name: string): string
  return "hello, " .. name
end

print(greet("world"))
```

Check it, then build it:

```sh
typelua check hello.tlua
typelua build hello.tlua
```

`build` writes `hello.lua` next to the source. The output is the same code without the types, on the same lines:

```lua
local function greet(name)
  return "hello, " .. name
end

print(greet("world"))
```

## A first error

```lua
local function area(width: number, height: number): number
  return width * height
end

print(area(2, "3"))
```

```text
error: expected `number`, found `string`
 --> area.tlua:5:15
  |
5 | print(area(2, "3"))
  |               ^^^
```

A file with errors is not built.

## What to expect

Typelua is strict. A plain Lua file usually needs a few annotations before it passes:

- every function parameter needs a type
- a name must be declared before it is used
- a value typed `any` appears only where you wrote `any`

Types of local variables and function results are inferred, so most annotations sit on parameters.

Next: [Types](types.md).
