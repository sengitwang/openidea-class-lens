# ClassLens

Decompile Java `.class` files without leaving OpenIDEA. Right-click any `.class` file in the project view and ClassLens opens it in a read-only tab with Java syntax highlighting.

The class file is parsed in the plugin itself — no external decompiler, no build step, no language server, no `javap` on the path.

## What it shows

- The package, the class modifiers and the interfaces it implements.
- The annotations, with their element values (`@Marker(value = "sample", count = 3)`).
- The fields with their modifiers and their compile-time constant values.
- The methods with their real parameter names (from the local variable table), the exceptions they declare and the generic signature.
- The full bytecode listing of every method, with the source line numbers and the exception table.

The declarations and the constants are exact — they are read from the class file. The method bodies are the original bytecode, not a reconstruction, so nothing is invented.

## Commands

| Command | What it does |
| --- | --- |
| `ClassLens: Decompile Class File` | The class with its bytecode listing |
| `ClassLens: Show Class Declarations Only` | The declarations without the bytecode |
| `ClassLens: Show Class With String Constants` | The class plus every string constant of the pool |

The first command is also on the context menu of a `.class` file in the project view.

## Requirements

- OpenIDEA with plugin API `^1.24` (compiled with the v0.1.61 SDK).
- Only the `project.read` capability is used.

## Limitations

- Archives (`.jar`, `.zip`) are not read yet; open the `.class` file inside them.
- The view is a skeleton of the source, not Java that compiles again: the method bodies stay bytecode.

## Build

```bash
cargo test
cargo build --target wasm32-wasip2 --release
```

The tests run against class files compiled by a real JDK, in `tests/fixtures`.

## License

MIT
