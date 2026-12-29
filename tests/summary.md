# 🧪 Zvelte verification report

[Project overview](../summary.md) · [Compiler and runtime](../src/summary.md) · [Examples](../examples/summary.md)

**Earlier baseline** · All 53 Rust tests passed on Linux x86-64 for [fb4a512](https://github.com/babar-xagi/Zvelte/commit/fb4a512). The local toolchain was Rust 1.100.1 and Python 3.15.2. Node.js 26.15.0 was used for additional checks on generated files.

The current checkout passed **65 Cargo tests** on WSL2. Two Rust tests run eight [server checks](production.py) and five [HTTPS and database checks](secure.py). The HTTPS checks require the OpenSSL CLI. Chromium verified all 12 examples, including the order ledger. The release binary also served the 1,000-row list and completed HTTP, SSE and WebSocket calls in Chromium. Run `cargo fetch --locked` before the first offline build.

## 🔁 Repeat the main checks

Run from the repository root with `python3` and `rustc` available.

```bash
cargo test --locked --offline -- --test-threads=1
cargo build --locked --offline --release
./target/release/zvelte --version
PYTHONPATH=python python3 -m zvelte --version
```

The Rust binary and Python launcher should both report `zvelte version 0.8.0`. The suite requires local loopback access even when Cargo runs offline.

## ✅ Automated coverage

| Suite | Passed | What it exercises |
| --- | ---: | --- |
| [Library tests](../src/lib.rs) | 2 | Mixed Python/Rust parsing and analysis, JavaScript defaults and extracted state |
| [Worker framing](../src/server/pool.rs) | 1 | LF and CRLF startup and response frames, exact size boundary, truncated input and invalid UTF-8 |
| [Integration tests](comprehensive_tests.rs) | 50 | Python browser alerts, configuration, parsing, validation, scaffolding, builds, cleanup, CSS, components, rendering, server protocols, native code, WebAssembly and wheel packaging |
| [Production host](production.rs) | 2 | HTTP, SSE, WebSocket, public files, exports, parallel workers, recovery, overload, keep-alive, shutdown, serialized writes, TLS, authentication, rate limits and transaction isolation |
| [Python frontend](python_frontend.rs) | 5 | Generated handlers, scoping, Python helpers and invalid programs |
| [Dependency scanner](../src/compiler/dependencies.rs) | 2 | Arithmetic, multiple keys, nested paths, conditionals and fallback for unsupported calls and dynamic indexes |
| [Runtime generation tests](runtime_tests.rs) | 3 | Each-key parsing and validation, optional generated helpers and prerendered whitespace |

Separate Chromium checks cover [nested and derived updates](../benchmark/checks/dependencies.mjs), [function replacement, focus and worker behavior](../benchmark/checks/hot.mjs) and [incremental compilation](../benchmark/checks/incremental.mjs).

The integration suite copies the twelve apps into temporary directories before checking and building them. Several tests start real Python workers and local HTTP or WebSocket servers. Others inspect generated files, execute WASM instructions in a test interpreter, or verify wheel contents, checksums and launcher behavior.

## ⚡ Zig verification

The Zig build passed **26 unit tests**, the same **8 production** and **5 security** checks as Rust, and the [integration suite](../zigsrc/tests/integration.py). Chromium exercised all twelve examples and the four SSR and minification combinations. The [RPC regression test](../zigsrc/tests/rpc.mjs) checks that a failed WebSocket call is never replayed over HTTP after sending.

Run the following commands from the repository root with the [Zig prerequisites](../zigsrc/README.md) installed.

```bash
(cd zigsrc && zig build test --summary all && zig build -Doptimize=ReleaseFast -Dstrip=true)
(cd zigsrc && python3 tests/integration.py)
python3 tests/production.py zigsrc/zig-out/bin/zvelte
python3 tests/secure.py zigsrc/zig-out/bin/zvelte
```

## 🔐 Database load test

The [four-way comparison](../benchmark/four/RESULTS.md) recorded 307,200 verified requests across two 10-minute runs with zero errors. All four isolated SQLite copies passed integrity, foreign key and audit checks in each run. The [reproduction guide](../benchmark/four/README.md) explains the separate short throughput trials.

An [earlier three-way experiment](../benchmark/secure/README.md) exposed a SQLite lock timeout on a delete. Both Zvelte servers now queue the selected write methods with `--serialize`.

## 🌐 Additional release checks

The [getting-started guide](../docs/GETTING_STARTED.md) was exercised in temporary projects on WSL Ubuntu. Chromium verified the starter counter, Python square result, keyed input reorder and example 03 factorial. A static HTTP preview served the counter build. The runtime checks also passed 100 repeatable list edits in each of four SSR and minification combinations.

The earlier release checks below used temporary projects. The [current release checks](../benchmark/checks/integration.py) also exercise direct string forwarding in WASM, memory growth, C strings, WebSockets, streaming RPC, fallback routes and child-file reloads. The [Chromium tests](../benchmark/checks/runtime.mjs) exercise reuse, focus, actions, item replacement, mutation, slots and input edits before startup, with SSR and minification independently enabled or disabled.

| Check | Observed result |
| --- | --- |
| Release CLI | All ten examples passed `check` and `build`. Every root HTML file referenced its generated JavaScript bundle. |
| JavaScript and Python syntax | `node --check` accepted all ten bundles. Python compiled all eight generated workers. |
| Source maps | Every example emitted a map. The embedded component text matched the corresponding source files, including server code. |
| WebAssembly | Node instantiated both modules from examples 08 and 10. Each returned `55` for `fib_wasm(10)`. |
| Python RPC | Example 03's worker returned `5! = 120` for `compute_factorial(5)` over standard input and output. |
| Native Rust | A temporary Rust-mode app built `libnative.so`. Its Python worker returned `11` from the exported `add(4, 7)` function. |

## 🔎 Limits and follow-up

- Live chatbot provider requests, publishing and non-Linux targets were outside this run. The [CI workflow](../.github/workflows/ci.yml) defines jobs for Linux, macOS and Windows.
- [Native compilation errors](../src/compiler/codegen.rs) can produce a warning while the overall build succeeds. Verify the library and exercise an exported function when an app depends on native code.
- The [configuration parser](../src/config/toml_parser.rs) accepts some options that currently have no effect on execution. For example, `dev.open_browser` is stored but the server does not open a browser, and `app.strict` does not switch off semantic checks.
- This checkout has no standalone `LICENSE` file. Both [Cargo](../Cargo.toml) and [Python package metadata](../pyproject.toml) specify MIT. The [wheel builder](../scripts/build_wheel.py) includes a license file only when present.
