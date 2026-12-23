# Limitations

Typelua was created for fun and is not meant for production. This page lists what the checker accepts although it can fail at run time, and what is not there yet.

## Known holes

- **Indexing gives `T`, not `T?`.** `list[10]` on a `{number}` has the type `number`, even when the element is missing.
- **A loop counts as an assignment.** After `local x: number`, a loop that assigns `x` may not run, but `x` can be read after it.
- **A function sees a local as assigned.** Inside a function, `local x: number` counts as assigned when any line of the file assigns `x`, also a line that runs after the function is called.
- **A local without a type takes the type of its first assignment.** The type has no `nil`, also when that assignment is inside an `if`, a loop or a function that may not run.
- **Tables are covariant.** A `{integer}` fits where a `{number}` is expected, and a `{ x: integer }` fits a `{ x: integer? }`, although the receiver could then store a float or `nil` in it.
- **Function parameters fit both ways.** A `(s: string) -> string` fits where a `(s: string | number) -> string` is expected, and is then called with a number.
- **Narrowing survives function calls.** A call that changes a narrowed variable does not reset what the checker knows.
- **Incomplete tables are trusted.** `local t: T = {}` is fine when each missing field is assigned somewhere in the block, also inside an `if` or a function that never runs. The table can be read before that.
- **`setmetatable` is trusted.** The fields of the object are not checked for completeness, and a table is believed to have a metamethod when its type declares one.
- **Casts are trusted.** `value as T` only needs one of the two types to fit the other.
- **Globals are not compared.** Two `global` declarations of one name can give it different types, in one file or in two. A `global` without a value counts as assigned.

## Not supported

- function overloads
- type arguments at a call, like `f<number>()`
- a project file and building a whole project in one command
- choosing the Lua version of the output: the Lua 5.5 `global` statement is kept as written
- editor integration
