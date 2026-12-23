# Functions

## Parameters and results

Every parameter needs a type. The result type is optional and is inferred from the `return` statements.

```lua
local function distance(x: number, y: number): number
  return math.sqrt(x * x + y * y)
end

local function double(n: number)
  return n * 2
end

print(distance(3, 4), double(2))
```

```lua
local function greet(name)
  return "hello, " .. name
end
```

```text
error: parameter needs a type
 --> greet.tlua:1:22
  |
1 | local function greet(name)
  |                      ^^^^
  |
  = help: add a type like `name: number`, or `name: any` to accept any value
```

A function that calls itself and uses the result needs its result type written out.

## Optional parameters

A parameter whose type accepts `nil` can be left out. Too many arguments are an error.

```lua
local function greet(name: string, punctuation: string?): string
  return "hello, " .. name .. (punctuation or "!")
end

print(greet("Ada"), greet("Ada", "?"))
```

## Several results

```lua
local function divide(a: number, b: number): (number?, string?)
  if b == 0 then
    return nil, "division by zero"
  end
  return a / b
end

local half, message = divide(1, 2)
print(half, message)
```

## Varargs

`...: T` gives every extra argument the type `T`. A named vararg (Lua 5.5) is a table with a field `n`.

```lua
local function sum(...: number): number
  local total = 0.0
  for i = 1, select("#", ...) do
    total = total + select(i, ...)
  end
  return total
end

local function count(...items: any): integer
  return items.n
end

print(sum(1, 2, 3), count("a", "b"))
```

## Function types

A function type lists its parameters and results. An anonymous function passed where a function type is expected takes its parameter types from that type.

```lua
type Handler = (event: string) -> boolean

local function on(event: string, handler: Handler): boolean
  return handler(event)
end

print(on("click", function(event) return event == "click" end))
```

A function with fewer parameters fits a type with more, so a callback can ignore arguments it does not need. Each parameter it does have must accept what the type passes: a `(n: number) -> ()` fits a `(integer) -> ()`, and not the other way round.

Example: [`functions.tlua`](../examples/functions.tlua).
