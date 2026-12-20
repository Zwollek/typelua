# Classes

Typelua has no class syntax. A class is the usual Lua pattern: a table whose `__index` points to itself, used as a metatable.

## A class

The type lists the fields of an object and `__index`. Methods are added to the type as they are defined.

```lua
type Account = { owner: string, balance: number, __index: Account }

local Account = {} as Account
Account.__index = Account

function Account.new(owner: string): Account
  local self = setmetatable({}, Account)
  self.owner = owner
  self.balance = 0
  return self
end

function Account:deposit(amount: number)
  self.balance = self.balance + amount
end

local account = Account.new("Ada")
account:deposit(120.5)
print(account.balance)
```

`setmetatable(t, Class)` gives a value of the class type when the type of `Class` has `__index` set to itself. In a method written with `:`, `self` has the class type.

## Operators

An operator on a table is checked as a call of the matching metamethod field.

```lua
type Vector = {
  x: number,
  y: number,
  __index: Vector,
  __add: (a: Vector, b: Vector) -> Vector,
  __mul: (a: Vector, scale: number) -> Vector,
}

local Vector = {} as Vector
Vector.__index = Vector

function Vector.new(x: number, y: number): Vector
  return setmetatable({ x = x, y = y }, Vector)
end

function Vector.__add(a: Vector, b: Vector): Vector
  return Vector.new(a.x + b.x, a.y + b.y)
end

function Vector.__mul(a: Vector, scale: number): Vector
  return Vector.new(a.x * scale, a.y * scale)
end

local moved = (Vector.new(1, 2) + Vector.new(3, 4)) * 2
print(moved.x, moved.y)
```

| Operator | Field |
|---|---|
| `+` `-` `*` `/` `//` `%` `^` | `__add` `__sub` `__mul` `__div` `__idiv` `__mod` `__pow` |
| unary `-`, `#`, `..` | `__unm`, `__len`, `__concat` |
| `&` `\|` `~` `<<` `>>`, unary `~` | `__band` `__bor` `__bxor` `__shl` `__shr`, `__bnot` |
| `<` `<=` `>` `>=` | `__lt`, `__le` (`a > b` calls `__lt(b, a)`) |
| `object(...)` | `__call` |

`==` between two tables is always allowed and gives a `boolean`.

Examples: [`class.tlua`](../examples/class.tlua), [`vector.tlua`](../examples/vector.tlua).
