# Standard library

The Lua 5.4 and 5.5 standard library has types: `print`, `pairs`, `string`, `table`, `math`, `io`, `os`, `coroutine`, `utf8` and the rest. The declarations are in [`stdlib.d.tlua`](../crates/typelua-check/src/default/stdlib.d.tlua).

```lua
local words = {}
for word in ("the quick fox"):gmatch("%a+") do
  table.insert(words, word:upper())
end

print(#words, math.max(1, 2.5), string.rep("-", 3))
```

String methods like `word:upper()` come from the `string` table.

## Loops

```lua
local counts: { [string]: integer } = { the = 3, fox = 1 }

for word, count in pairs(counts) do
  print(word:upper(), count + 1)
end

for index, name in ipairs({ "a", "b" }) do
  print(index + 1, name:upper())
end
```

`ipairs` takes a table with integer keys. For a map, use `pairs`.

## Functions with their own rules

| Call | Result |
|---|---|
| `type(x) == "string"` | narrows `x`, see [Narrowing](narrowing.md) |
| `assert(x)` | narrows `x` to a true value |
| `select("#", ...)` | `integer` |
| `pcall(f, ...)` | `boolean`, then values of type `any` |
| `setmetatable(t, Class)` | the class type, see [Classes](classes.md) |
| `io.read("n")` | `number?` |
| `io.read("l")`, `io.read()` | `string?` |
| `io.read("a")` | `string` |
| `io.lines("data.txt")` | an iterator over `string` lines |
| `os.date("*t")` | a table with `year`, `month`, `day`, `hour`, `min`, `sec`, `wday`, `yday`, `isdst` |
| `os.date("%Y")`, `os.date()` | `string` |

## Files

A file handle has the type `File`. `io.open` gives a `File?`, so the handle is checked before it is used. `file:read` and `file:lines` follow the same formats as `io.read`.

```lua
local function count_lines(file: File): integer
  local count = 0
  for line in file:lines() do
    if #line > 0 then
      count = count + 1
    end
  end
  return count
end

local file, message = io.open("data.txt")
if not file then
  error("cannot open: " .. tostring(message))
end
print(count_lines(file))
file:close()
```

## Global names

A name must be declared before it is used. Besides `local`, the Lua 5.5 `global` declaration is supported and can carry a type.

```lua
global counter: integer = 0

global function bump(): integer
  counter = counter + 1
  return counter
end

print(bump())
```

`global *` turns the name check off for the rest of the block. Undeclared names then have the type `any`.

Examples: [`strings.tlua`](../examples/strings.tlua), [`iterators.tlua`](../examples/iterators.tlua), [`files.tlua`](../examples/files.tlua), [`pcall.tlua`](../examples/pcall.tlua).
