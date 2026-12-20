# Generics

## Generic functions

Type parameters are written in `<...>` after the function name. They are found from the arguments of each call.

```lua
local function map<T, U>(items: {T}, transform: (item: T) -> U): {U}
  local out: {U} = {}
  for i = 1, #items do
    out[i] = transform(items[i])
  end
  return out
end

local labels = map({ 1, 2, 3 }, function(n) return "#" .. n end)
print(labels[1]:upper())
```

Here `T` is `integer` and `U` is `string`, so `labels` is `{string}`.

When the arguments say nothing about a type parameter, the expected type is used:

```lua
local function empty<T>(): {T}
  return {}
end

local names: {string} = empty()
print(#names)
```

There is no syntax for passing type arguments at the call.

## Constraints

`T: Type` limits what `T` can be. Inside the function, a value of type `T` can be used like the constraint.

```lua
type Named = { name: string }

local function longest_name<T: Named>(items: {T}): T?
  local best: T? = nil
  for i = 1, #items do
    if best == nil or #items[i].name > #best.name then
      best = items[i]
    end
  end
  return best
end

local longest = longest_name({ { name = "Ada", age = 36 }, { name = "Grace", age = 45 } })
print(longest and longest.age)
```

The result keeps the full type of the argument, so `longest.age` is known.

## Generic aliases

```lua
type Pair<A, B> = { first: A, second: B }

local pair: Pair<string, integer> = { first = "a", second = 1 }
print(pair.first, pair.second)
```

Examples: [`generics.tlua`](../examples/generics.tlua), [`constraints.tlua`](../examples/constraints.tlua).
