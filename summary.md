# 🧭 Zvelte project overview

Zvelte is a framework for building reactive web apps with Svelte-style templates and optional Python server functions. Either the default Rust compiler or the standalone Zig compiler turns `.zvelte` components into HTML, inline CSS and JavaScript. The browser updates the DOM directly. Apps can also run Rust code in the browser through WebAssembly or on the server through a native library.

**Release and source** · [PyPI 0.8.0](https://pypi.org/project/zvelte/0.8.0/) compiles Python UI code and supports compatible text and CSS edits. The Rust CLI in the wheel also watches nested scalar fields, groups arithmetic updates and swaps compatible Python function bodies. In the [local comparison](benchmark/REPORT.md) a 300-cell grid needed 4.42 KiB of JavaScript, down from 34.71 KiB. Full-grid timings varied between runs.

This repository contains the **framework and its CLI**. Each directory under [examples](examples/summary.md) is a separate app with its own `app.toml`. Run app commands against one of those directories or a project created with `zvelte new`.

| Read next | What it covers |
| --- | --- |
| [Zig compiler and Linux server](zigsrc/README.md) | Build, run and test the independent Zig implementation |
| [Bun + Svelte comparison](benchmark/bun/REPORT.md) | Python frontend builds, HMR, output and browser timing in both compilers |
| [Four-way performance results](benchmark/four/RESULTS.md) | Browser, JSON and authenticated SQLite tests against Reflex and Next.js |
| [Compiler and runtime](src/summary.md) | Where parsing, validation, rendering, Python calls and Rust compilation happen |
| [Example guide](examples/summary.md) | All twelve apps, their ports, and what to try in each |
| [Verification report](tests/summary.md) | Test results, release checks, coverage and remaining gaps |
| [Runtime and compiler changes](benchmark/README.md#implementation-notes) | List reconciliation, hydration, scope cleanup and development server changes |
| [Zvelte Python frontend vs Svelte](benchmark/REPORT.md) | Six matched apps, browser checks and [interactive charts](benchmark/index.html) |

## 🚀 Run from a checkout

Use Rust 1.85+ with Cargo for the 2024 edition and Python 3.10+ for the Python examples and test suite. The default [Rust build](Cargo.toml) includes dependencies for the HTTP server and TLS. Use `--no-default-features` to omit the production server. The built-in CSS engines work without Node.js or npm.

Run these commands from the repository root on Linux or macOS.

```bash
cargo build --locked --release
./target/release/zvelte --version
./target/release/zvelte check examples/03-python-api
./target/release/zvelte build examples/03-python-api
./target/release/zvelte dev examples/03-python-api
```

Open the URL printed by the server, usually `http://127.0.0.1:3000/` for this example. Click **Compute Factorial** to send the current counter value to Python. The result appears on the page. Stop the server with Ctrl+C.

## 🛠️ What the commands do

| Command | Effect |
| --- | --- |
| `new my-app` | Creates `my-app/app.toml` and `my-app/app.zvelte` in Python mode. Existing directories are refused. |
| `check [dir]` | Reads configuration, follows component imports and validates template references and script modes. Embedded programs still need runtime testing. |
| `build [dir]` | Writes to the app's configured output directory, normally `dist/`. |
| `start [dir]` | Serves compiled output and runs an optional pool of Python workers. [Production guide](docs/PRODUCTION.md) |
| `dev [dir]` | Serves `.zvelte/dev/`, starts a worker when needed and patches compatible client text and styles. Both source builds also replace compatible Python client functions. Other changes can reload the page. |
| `clean [dir]` | Recursively removes configured output and cache directories plus `dist/`, `.zvelte/` and `.rustby/`. Check custom paths first. |

## 📦 What to deploy

The browser needs `index.html`, `app.js` or its hashed equivalent, and any generated route pages and `app.wasm`. The counter and to-do examples work as static apps. For apps that call Python or native Rust, a server must also connect the browser's RPC requests to `worker.py`. The worker reads and writes JSON over standard input and output. Static hosting alone cannot handle those requests.

**Review build output before publishing.** Keep the worker, native source and libraries on the server. Source maps are enabled by default and include the full component text, including server blocks. Set `source_maps = false` under `[build]` to omit them. Keep credentials in environment variables because top-level literal assignments can become browser state.

## 📍 Packaging and project status

- The [Python launcher](python/zvelte/cli.py) exposes `python3 -m zvelte` and a small Python API. Both invoke a CLI executable. The default build is Rust. On Linux you can select Zig with `ZVELTE_BIN="$PWD/zigsrc/zig-out/bin/zvelte"` from the repository root. It searches `ZVELTE_BIN`, the bundled binary, local Cargo builds and then `PATH`.
- [Cargo](Cargo.toml) defines speed-oriented `release` and size-oriented `release-small` builds. The [artifact script](scripts/build_release_artifacts.sh) produces an archive, a [platform wheel](scripts/build_wheel.py) and checksums. The [release workflow](.github/workflows/release.yml) targets Linux, macOS and Windows. Tagged releases can publish wheels when `PYPI_PUBLISH` is enabled.
- The [changelog](CHANGELOG.md) records the return to Rust in 0.2.1, routing and WebSockets in 0.3.0, and WebAssembly memory and Python packaging in 0.4.0. [Benchmark figures](docs/BENCHMARKS.md) and the [Rust/Zig comparison](comparison.md) describe 0.2.1.
- The [production server](docs/PRODUCTION.md) can terminate TLS and authenticate API calls. The [order ledger](examples/11-orders-api/README.md) scopes records to the verified account and serializes SQLite writes. Review the [local comparison](benchmark/zvelte-reflex-nextjs.html) and validate capacity with your own workload.

**Local verification** passed 65 Cargo tests and 26 Zig unit tests. Both servers passed the same eight production checks and five security and database checks. Chromium checks exercised all 12 examples including the authenticated orders API page. See the [verification report](tests/summary.md) for scope and limitations.

## 📚 Reference guides

[Getting started](docs/GETTING_STARTED.md) · [Windows setup](docs/WINDOWS_SETUP.md) · [CLI](docs/CLI_REFERENCE.md) · [Configuration](docs/CONFIGURATION.md) · [Component syntax](docs/COMPONENT_FORMAT.md) · [Architecture](docs/ARCHITECTURE.md)
