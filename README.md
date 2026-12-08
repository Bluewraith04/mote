# Mote

Mote is a statically typed, compiled programming language for Linux and Windows (`x86_64`). It aims to sit between low-level systems languages and scripting languages—giving you fast native binaries, straightforward concurrency, and a ready-to-use standard library without the usual boilerplate.

```mote
struct User {
    name: String
    visits: Int

    fn greet(self) -> String {
        return "Hello, ${self.name} (visit #${self.visits})"
    }
}

fn main() {
    let user = User { name: "Ada", visits: 1 }
    println(user.greet())
}
```

## Why Mote

* **One toolchain**: Run code directly with the JIT (`mote run`), build standalone executables (`mote build`), run tests (`mote test`), read local docs (`mote docs`), and connect editors via `mote lsp`.
* **Batteries included**: Like Python, Mote comes with a diverse range of tools included in the standard library for ease of use, without needing external packages.
* **Predictable by default**: Mote avoids hidden behavior by letting you explicitly define how your data is treated—mutability (`let` vs `var`), value vs. reference semantics (`struct` vs `class`), explicit error handling, and opt-in off-heap memory when you need direct control.

## Install

Requires:

* Rust (pinned by `rust-toolchain.toml`).
* Zig, CMake and Ninja, to build the natives of the core libraries. Skip them with `--skip-natives` / `-SkipNatives`.
* On Windows, the MSVC build tools (`link.exe`, `lib.exe`).
* Optionally, mdBook, for the local docs that `mote docs` serves. Skip them with `--skip-docs` / `-SkipDocs`.

```bash
# Linux (x86_64)
./install.sh
```

```powershell
# Windows (x86_64)
.\install.ps1
```

The installer builds and installs the `mote` binary and standard library (along with local documentation and the language server).

Create and run a new package:

```bash
mote init hello
cd hello
mote run
```

## Documentation

* [Getting Started](docs/getting_started.md) — language tour and first project
* `mote docs` — browse the full local reference book
* [llms.txt](llms.txt) / [llms-full.txt](llms-full.txt) — single-file LLM references

## License

MIT. See [LICENSE](LICENSE).
