# Limitations

TypeLua was created for fun and is not meant for production. This page lists what the checker accepts although it can fail at run time, and what is not there yet.

## Known holes

- **Indexing gives `T`, not `T?`.** `list[10]` on a `{number}` has the type `number`, even when the element is missing.
- **A loop or an inner function counts as an assignment.** After `local x: number`, a loop that assigns `x` may not run, but `x` can be read after it.
- **Arrays and maps are covariant.** A `{integer}` fits where a `{number}` is expected, although the receiver could then store a float in it.
- **Narrowing survives function calls.** A call that changes a narrowed variable does not reset what the checker knows.
- **Incomplete tables can be used early.** `local t: T = {}` is fine when the missing fields are assigned before the block ends, but the table can be read before that.
- **`setmetatable` is trusted.** The fields of the object are not checked for completeness, and a table is believed to have a metamethod when its type declares one.
- **Casts are trusted.** `value as T` only needs one of the two types to fit the other.
- **Globals are per file.** The type of a global is taken from its declaration in the same file.

## Not supported

- function overloads
- type arguments at a call, like `f<number>()`
- a project file and building a whole project in one command
- choosing the Lua version of the output: the Lua 5.5 `global` statement is kept as written
- a type for file handles: values from `io.open` are `any`
- editor integration
