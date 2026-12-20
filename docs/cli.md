# Command line

```text
typelua check <FILES>...
typelua build <FILES>... [-o FILE]
```

## `check`

Reads each file, checks it and prints the errors. Nothing is written.

```sh
typelua check src/*.tlua
```

## `build`

Checks each file and writes the Lua next to it: `main.tlua` becomes `main.lua`. A file with errors is not written.

```sh
typelua build main.tlua
typelua build main.tlua -o out/main.lua
typelua build main.tlua -o -
```

- `-o FILE` picks the output file and takes one input file. `-o -` writes to standard output.
- Only the files named on the command line are written. Required modules are checked, but each has to be built by naming it.
- A `.d.tlua` file is refused, because it has nothing to build.
- The input file is never overwritten.

## Options

| Option | Meaning |
|---|---|
| `--path <DIR>` | look for required modules in `DIR` too, can be repeated |
| `--color <WHEN>` | `auto`, `always` or `never` |
| `-` as a file | read the source from standard input |

## Errors

```text
error: no field `agee` in `User`
 --> user.tlua:3:36
  |
3 | local user: User = { name = "Ada", agee = 36 }
  |                                    ^^^^
  |
  = help: there is a field `age`

error: could not compile `user.tlua` (1 error)
```

Each error shows the file, line and column, the source line, and often a `help:` line with the usual fix. At most 100 errors are printed for a file.

The exit code is `0` when every file passed and `1` otherwise.
