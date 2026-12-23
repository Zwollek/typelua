# Tables

One table type covers records, arrays and maps: named fields plus an optional indexer.

## Records

```lua
type User = { name: string, age: integer, email: string? }

local user: User = { name = "Ada", age = 36 }

print(user.name, user.email)
```

A field that accepts `nil` can be left out. An unknown field is an error, and so is a missing one.

```lua
type User = { name: string, age: integer }

local user: User = { name = "Ada", agee = 36 }
```

```text
error: no field `agee` in `User`
 --> user.tlua:3:36
  |
3 | local user: User = { name = "Ada", agee = 36 }
  |                                    ^^^^
  |
  = help: there is a field `age`
```

A local can start without a field when the field is assigned later in the same block.

```lua
type User = { name: string, age: integer }

local user: User = { name = "Ada" }
user.age = 36

print(user.name, user.age)
```

## Arrays and maps

`{T}` is an array of `T`. `{ [K]: V }` is a map.

```lua
local names: {string} = { "Ada", "Linus" }
local ages: { [string]: integer } = { ada = 36, linus = 28 }

names[#names + 1] = "Grace"
ages.grace = 45

print(#names, ages.ada)
```

A table can have both: `{ n: integer, [integer]: string }`.

## Empty tables

`local t = {}` has no type yet. The first use decides it.

```lua
local parts = {}
parts[1] = "a"

local cache = {}
cache["key"] = 1

print(#parts, cache.key)
```

This works for a local variable only. An empty table inside another table, like `{ items = {} }`, needs a declared type.

## Modules

A table that collects functions needs a declared type for its data fields. Functions written as `function M.name` are added to that type.

```lua
type Geometry = { unit: string }

local Geometry: Geometry = { unit = "cm" }

function Geometry.area(width: number, height: number): number
  return width * height
end

print(Geometry.area(2, 3), Geometry.unit)
```

## Tagged unions

A union of tables that share a field with literal types is narrowed by testing that field.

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

The tag can be `true` and `false` too:

```lua
type Result = { ok: true, value: number } | { ok: false, message: string }

local function show(result: Result): string
  if result.ok then
    return tostring(result.value)
  end
  return result.message
end

print(show({ ok = true, value = 1 }))
```

Examples: [`records.tlua`](../examples/records.tlua), [`maps.tlua`](../examples/maps.tlua), [`module.tlua`](../examples/module.tlua), [`tagged_union.tlua`](../examples/tagged_union.tlua), [`result.tlua`](../examples/result.tlua).
