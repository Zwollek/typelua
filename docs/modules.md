# Modules

## `require`

`require("name")` checks the other file and gives the type of the value it returns.

`geometry.tlua`:

```lua
export type Point = { x: number, y: number }

type Geometry = { origin: Point }

local M: Geometry = { origin = { x = 0, y = 0 } }

function M.distance(a: Point, b: Point): number
  local dx, dy = a.x - b.x, a.y - b.y
  return math.sqrt(dx * dx + dy * dy)
end

return M
```

`main.tlua`:

```lua
local geometry = require("geometry")

local corner: geometry.Point = { x = 3, y = 4 }
print(geometry.distance(geometry.origin, corner))
```

- `export type` makes an alias visible to other files as `module.Type`. It is allowed only at the top level of a file.
- The argument of `require` must be a string literal.
- Two files that require each other are an error.
- A file without `return` gives a `boolean`.

## Where modules are found

For `require("app.geometry")` the checker tries, in this order:

1. `app/geometry.tlua`
2. `app/geometry.d.tlua`
3. `app/geometry/init.tlua`

It looks in the working directory first, then in every folder given with `--path`. This matches how Lua resolves `package.path` from the directory it is started in.

## Declaration files

A `.d.tlua` file describes a module that is not written in TypeLua. It uses the normal syntax and is never built. A local in it needs no value.

`vendor/json.d.tlua`:

```lua
export type Value = string | number | boolean | { [string]: any } | {any}

local json: {
  encode: (value: Value) -> string,
  decode: (text: string) -> Value?,
}

return json
```

## Modules without types

A cast says what a module is, and then no file is looked for:

```lua
local socket = require("socket") as { gettime: () -> number }
print(socket.gettime())
```

Without a cast, a module that cannot be found is an error.

## Errors in a required file

Errors are printed once, under the name of the file they are in. A file is not built while a module it requires has errors.

Example: [`examples/modules/`](../examples/modules).
