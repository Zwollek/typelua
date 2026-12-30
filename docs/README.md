# Typelua documentation

Typelua is a typed language that compiles to Lua. It uses the syntax of Lua 5.4 and 5.5 with type annotations added. The checker reports type errors in `.tlua` files, and the compiler writes plain Lua with the types removed.

> **Status:** This project was created for fun. It is not meant for production. See [Limitations](limitations.md).

## Guide

1. [Getting started](getting-started.md): install, check and build a file
2. [Types](types.md): annotations, unions, optional values, aliases, casts
3. [Functions](functions.md): parameters, results, varargs, function types
4. [Tables](tables.md): records, arrays, maps, modules, tagged unions
5. [Narrowing](narrowing.md): how conditions change the type of a value
6. [Generics](generics.md): type parameters and constraints
7. [Classes](classes.md): metatables, methods, operators
8. [Modules](modules.md): `require`, `export type`, declaration files
9. [Standard library](stdlib.md): typed globals and functions with special rules
10. [Command line](cli.md): `typelua check` and `typelua build`
11. [Limitations](limitations.md): what the checker does not catch

For the code itself, see [Architecture](architecture.md).

Every topic has a runnable file in [`examples/`](../examples). Files with deliberate mistakes are in [`examples/errors/`](../examples/errors).
