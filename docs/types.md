# Types

## Basic types

| Type | Values |
|---|---|
| `nil` | `nil` |
| `boolean` | `true`, `false` |
| `integer` | whole numbers, like `1` |
| `number` | any number, like `1.5` |
| `string` | strings |
| `any` | anything, with no checks |
| `unknown` | anything, but it must be checked before use |
| `never` | no value, the result of a function that does not return |

## Annotations

A type follows the name after a colon. Without one, the type comes from the value.

```lua
local name: string = "Ada"
local age = 36
local ratio = 0.5
local <const> limit: integer = 10

print(name, age, ratio, limit)
```

Here `age` is an `integer` and `ratio` is a `number`.

A local without a value has to be assigned on every path before it is read, unless its declared type accepts `nil`. Without a declared type, it takes the type of its first assignment.

```lua
local total: number
print(total)
```

```text
error: variable `total` is used before it is assigned
 --> total.tlua:2:7
  |
2 | print(total)
  |       ^^^^^
  |
  = help: assign a value first, or declare it as `total: number?`
```

## `integer` and `number`

An `integer` fits where a `number` is expected. The other direction is an error.

```lua
local count = 0
count = count + 0.5
```

```text
error: expected `integer`, found `number`
 --> count.tlua:2:9
  |
2 | count = count + 0.5
  |         ^^^^^^^^^^^
  |
  = help: declare `count` with a type that accepts both: `count: number`
```

`/` and `^` always give a `number`. `//` gives an `integer` when both sides are integers.

## `any` and `unknown`

`any` turns the checker off for a value. `unknown` accepts every value too, but nothing can be done with it until its type is tested.

```lua
local function to_number(value: unknown): number
  if type(value) == "number" then
    return value
  end
  return 0
end

local raw: any = to_number("x")
print(raw.anything)
```

## Optional values and unions

`T?` is `T` or `nil`. `A | B` is either type.

```lua
local nickname: string? = nil
local id: integer | string = "a-1"

print(nickname, id)
```

A value that can be `nil` has to be tested before it is used. See [Narrowing](narrowing.md).

## Literal types

A string, `true` or `false` can be a type of its own.

```lua
type Level = "debug" | "info" | "error"

local level: Level = "info"
local done: true = true

print(level, done)
```

```lua
local level: "debug" | "info" = "warn"
```

```text
error: expected `"debug" | "info"`, found `"warn"`
 --> level.tlua:1:33
  |
1 | local level: "debug" | "info" = "warn"
  |                                 ^^^^^^
```

## Aliases

`type` gives a name to a type. An alias can be used above its own line and can refer to itself.

```lua
type Point = { x: number, y: number }
type Tree = { value: number, children: {Tree}? }

local origin: Point = { x = 0, y = 0 }
local tree: Tree = { value = 1, children = { { value = 2 } } }

print(origin.x, tree.value)
```

Types and values have separate names, so `type Point` and `local Point` can live side by side.

## Casts

`value as T` tells the checker to treat a value as `T`. Nothing happens at run time.

```lua
local port = tonumber(os.getenv("PORT")) as integer
local config = { port = port } as { port: integer, host: string }

print(config.port + 1)
```

One of the two types has to fit the other, so a cast cannot turn a `string` into a `number`. A table written in a cast can leave fields out.

```lua
local size = "12" as integer
```

```text
error: cannot cast `string` to `integer`
 --> size.tlua:1:14
  |
1 | local size = "12" as integer
  |              ^^^^^^^^^^^^^^^
  |
  = help: when this is meant, cast to `any` first: `as any as integer`
```

Examples: [`aliases.tlua`](../examples/aliases.tlua), [`casts.tlua`](../examples/casts.tlua), [`unions.tlua`](../examples/unions.tlua).
