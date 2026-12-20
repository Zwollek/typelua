# Narrowing

A condition can make the type of a variable or a field more exact in the code that follows it.

## `nil` checks

```lua
local function length(text: string?): integer
  if text == nil then
    return 0
  end
  return #text
end

print(length(nil))
```

After the `if`, `text` is a `string`, because the other path returned.

Using the value without a check is an error:

```lua
local function length(text: string?): integer
  return #text
end
```

```text
error: cannot use `#` on `string?`
 --> length.tlua:2:11
  |
2 |   return #text
  |           ^^^^
  |
  = help: this value can be `nil`; check for `nil` first
```

## Truthiness, `and`, `or`

```lua
local function greet(name: string?): string
  local shown = name or "world"
  return "hello, " .. shown
end

local function is_long(text: string?): boolean
  return text ~= nil and #text > 80
end

print(greet(), is_long("short"))
```

## `type`

```lua
local function describe(value: number | string | nil): string
  if type(value) == "number" then
    return "number " .. value
  elseif type(value) == "string" then
    return "string of " .. #value
  end
  return "nothing"
end

print(describe(1))
```

A misspelled type name is reported:

```lua
local function f(x: number | string)
  if type(x) == "nubmer" then
    return x
  end
  return 0
end
```

```text
error: `type` never returns `"nubmer"`
 --> f.tlua:2:17
  |
2 |   if type(x) == "nubmer" then
  |                 ^^^^^^^^
  |
  = help: `type` returns one of `nil`, `boolean`, `number`, `string`, `table`, `function`, `thread`, `userdata`
```

## `assert` and functions that do not return

```lua
local function half(value: number?): number
  assert(value ~= nil, "value is required")
  return value / 2
end

local function parse(text: string): number
  return tonumber(text) or error("not a number: " .. text)
end

print(half(4), parse("1"))
```

## Fields

Narrowing follows field paths like `user.email`.

```lua
type User = { name: string, email: string? }

local function contact(user: User): string
  if user.email then
    return user.name .. " <" .. user.email .. ">"
  end
  return user.name
end

print(contact({ name = "Ada" }))
```

## When narrowing ends

- An assignment gives the variable the type of the new value.
- A loop forgets what was known about the variables its body assigns.
- Inside a nested function, a variable that is assigned anywhere after its declaration has its declared type.

Examples: [`optional.tlua`](../examples/optional.tlua), [`unions.tlua`](../examples/unions.tlua).
