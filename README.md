# Zvelte 🦀 ⚡

Zvelte is a full-stack web framework. Write the UI and optional Python server functions in a single `.zvelte` component. The compiler generates HTML, CSS and JavaScript. Browser-only apps can run on static hosting. For an API, the Zvelte server forwards calls to Python workers.

Choose the default [Rust implementation](src/summary.md) or the independent [Zig implementation](zigsrc/README.md). Both use the same app format and CLI commands. Each builds its own executable.

[🚀 Get started](docs/GETTING_STARTED.md) · [🧩 Examples](examples/summary.md) · [📊 Four-way results](benchmark/four/RESULTS.md) · [🗺️ Progress](ROADMAP.md) · [📜 Changes](CHANGELOG.md)

**Current status** · The Rust CLI and Python package are at `0.7.0`. The separate Zig build reports `0.4.0`. Use `dev` locally and `start` to serve a completed build.

**New in 0.7.0** · The Rust compiler builds Python UI handlers into JavaScript, tracks scalar dependencies and reuses unchanged component parses in development. In the [0.7.0 benchmark](benchmark/baseline/v070/summary.csv), saving a heading went from 175.27 ms to 30.33 ms. The 300-cell grid script shrank from 80.91 to 34.71 KiB. Updating all 300 cells still took 164.20 µs versus 147.97 µs in the previous run.

**On main after 0.7.0** · The Rust compiler groups matching arithmetic elements and tracks nested fields and derived values. The dev server can [replace compatible Python functions](docs/PYTHON_FRONTEND.md#editing-a-running-app) while keeping the current state. Build from this checkout to try these changes. The PyPI wheel still reloads on script edits.

## 🐍 Build a UI in Python

**Zvelte 0.7.0** supports Python event handlers, reactive state, lists, components and async API calls. Try this `app.zvelte` with the PyPI wheel or the Rust CLI. The [Zig source build](zigsrc/README.md) also supports this example.

```html
<script lang="py">
    count = 0

    def increment():
        count += 1

    def reset():
        count = 0
</script>

<button onclick={increment}>Clicked {count} times</button>
<button onclick={reset}>Reset</button>
```

The counter runs in the browser without a Python worker. Run `cargo run --locked -- dev examples/python-frontend` to try the [task list](examples/python-frontend/app.zvelte). See [Python frontend syntax and limitations](docs/PYTHON_FRONTEND.md) for forms, props and backend calls.

**Upgrading from 0.6.0** — Mark existing Python backend scripts with `context="server"`. Eligible short `lang="py"` blocks in components now compile to public browser code.

### 💬 Show a browser alert with Python syntax

Put this in `app.zvelte`, run `zvelte dev` and click the button.

```html
<script lang="py">
    def greet():
        alert('Welcome to Svelte!')
</script>

<button onclick={greet}>click me</button>

<style>
    button { font-size: 2em; }
</style>
```

Both compilers turn this handler into browser JavaScript. The click works offline and needs no Python worker. See the [runnable example](examples/12-python-alert/app.zvelte) and [supported syntax](docs/COMPONENT_FORMAT.md#browser-alerts). Keep backend functions in a separate `<script context="server">` block.

## 📦 Install the Python package

The platform wheels bundle the Rust CLI and support Python 3.10+. In a virtual environment with a compatible wheel on PyPI, run

```bash
python -m pip install zvelte==0.7.0
zvelte --version
zvelte new my-app
zvelte dev my-app
```

You can also install a matching `.whl` from [GitHub Releases](https://github.com/babar-xagi/Zvelte/releases) with `python -m pip install ./filename.whl`. If your platform has no matching wheel, build the CLI from source below.

## 🚀 Run an example

Use a recent stable Rust toolchain with Cargo and Python 3.10+ for Python apps. These commands work in an Ubuntu or WSL shell. [Windows PowerShell instructions](docs/WINDOWS_SETUP.md) are also available.

```bash
git clone https://github.com/babar-xagi/Zvelte.git
cd Zvelte
cargo build --locked --release
./target/release/zvelte check examples/03-python-api
./target/release/zvelte dev examples/03-python-api
```

Open the printed URL, usually [localhost on port 3000](http://127.0.0.1:3000/). Click **Compute Factorial (5!)** to see `5! = 120`. Stop the server with **Ctrl+C**.

### ⚡ Try the same example with Zig

On Linux or WSL2, use Zig 0.17.1, a C toolchain, pkg-config, OpenSSL and CPython development headers (`pkg-config libssl-dev python3-dev` on Ubuntu). Stop the Rust dev server first to reuse its port. From the repository root run

```bash
(cd zigsrc && zig build -Doptimize=ReleaseFast -Dstrip=true)
./zigsrc/zig-out/bin/zvelte check examples/03-python-api
./zigsrc/zig-out/bin/zvelte dev examples/03-python-api
```

The Zig production server currently targets Linux. See the [Zig guide](zigsrc/README.md) for its HTTP limits and tests.

### 📦 Create your own app

Run these commands from the repository root. The PATH change selects the Rust build for this shell. For Zig, use `$PWD/zigsrc/zig-out/bin` instead of `$PWD/target/release`.

```bash
export PATH="$PWD/target/release:$PATH"
cd ..
zvelte new my-app
cd my-app
zvelte check
zvelte dev
```

Edit `app.zvelte` and save. In 0.7.0, compatible client-only text and CSS edits keep the page and its state. Script or structural changes can reload it. Stop the server with **Ctrl+C** and run `zvelte build` to write `dist/`.

## 🧭 How it differs

| If you want… | What Zvelte offers | Trade-off |
| --- | --- | --- |
| A UI for existing Python logic | Call a Python function directly from a component. The compiler generates a browser helper and worker code. | Calls cross a network boundary. Validate inputs and plan how to host the worker. |
| A small browser-only app | Compile the [counter](examples/01-counter/app.zvelte) to static files with the Rust CLI. | Zvelte has its own syntax and tooling. Svelte components and plugins are not drop-in dependencies. |
| A responsive list | Stable keys preserve existing DOM nodes through insertions and reordering. | Use unique, stable IDs. Complex rows still need binding checks. |
| HTML on first load | Prerender configured routes at build time and attach handlers to matching elements in the browser. | Prerendering evaluates a subset of expressions. Request-time server rendering is outside this workflow. |
| A familiar Svelte-style template | Use `{#if}`, `{#each}`, bindings, props, slots and scoped CSS. The built-in compiler needs no npm install. | The Svelte toolchain has broader editor and diagnostic support. Node is needed to reproduce this repository's comparison suite. |

For optional native Rust, WebAssembly, streaming and routing, see the [example apps](examples/summary.md). The [chatbot demo](examples/04-ai-chatbot/README.md) illustrates a Python-backed interface.

<details>
<summary>🖼️ Chatbot screenshot</summary>

![Chatbot interface with a conversation and provider controls](docs/assets/ai-chatbot-demo.png)

</details>

## 📊 What did the benchmarks show?

### ⚡ Zig compiler update

In [20 runs per app](benchmark/bun/ZIG_BUILDS.md), native Python parsing reduced median build times by 69–74% on five of six apps. The task list still needed CPython and showed little change. Browser assets matched byte for byte. [View the before and after charts](benchmark/bun/zig-builds.html).

### Optimized Zig Zvelte vs Bun + Svelte

In the [two-tool run](benchmark/bun/zig-vs-svelte/index.html), Zig had the lower median build time on all six apps. Reversing 1,000 keyed rows took 24.52 ms with Zig and 65.08 ms with Svelte. Svelte had the lower median for creating 1,000 and 5,000 rows, with overlapping p10–p90 ranges. The compiler optimization preserved the generated Zig browser assets byte for byte. See the [tables](benchmark/bun/zig-vs-svelte/REPORT.md) and [test method](benchmark/bun/zig-vs-svelte/README.md).

### Earlier comparison of Rust Zvelte, Zig Zvelte and Bun + Svelte

[Interactive frontend charts](benchmark/bun/index.html) · [Full measurements](benchmark/bun/REPORT.md) · [Reproduce on WSL2](benchmark/bun/README.md)

Both Zvelte compilers built the same Python UI files. Bun 1.5.0 ran the official Svelte 5.61.0 toolchain. Browser updates ran in Chromium.

| Median | Rust Zvelte | Zig Zvelte | Bun + Svelte |
| --- | ---: | ---: | ---: |
| Build the 300-cell grid | 3.58 ms | 16.43 ms | 520.23 ms |
| Change all 300 values | 136.17 µs | 152.40 µs | 211.85 µs |
| Create 1,000 rows | 23.21 ms | 22.21 ms | 20.88 ms |
| Reverse 1,000 rows | 23.09 ms | 23.27 ms | 64.70 ms |
| Edit a Python or JavaScript function | 32.91 ms | 30.25 ms | 62.76 ms |
| Grid JavaScript after gzip | 1.51 KiB | 1.58 KiB | 16.71 KiB |

The full-grid p10–p90 ranges overlap. All three kept every keyed row during reversal. Both Zvelte source builds kept the counter and original button through six compatible function edits. The Svelte component reset its counter with no page reload. The build commands perform different work. These are results from one machine.

### Backend and full-stack comparison

In the [four-way benchmark](benchmark/four/RESULTS.md), Zig Zvelte had the lowest HTTPS P95 in both 10-minute runs. Rust and Zig traded places in the short throughput tests. Rust used the least sampled server memory in the final run. All four apps preserved 1,000 keyed rows on reversal.

[Download or open the interactive HTML locally](benchmark/zvelte-reflex-nextjs.html) for charts, request traces and source files. The [measurement guide](benchmark/four/README.md) explains the workload and limits.

### Earlier Zvelte Python frontend vs official Svelte on Node

The [six-app benchmark](benchmark/index.html) compares Rust source `47d8cfc` with Svelte 5.61.0 in Chromium on WSL2. Both kept every original keyed row during reversal. These are medians from ten fresh browser contexts per side.

| Workload | Zvelte Python | Svelte |
| --- | ---: | ---: |
| Update all 300 grid cells | 179.15 µs | 209.85 µs |
| Change only the other counter | 6.95 µs | 40.15 µs |
| Update 50 child components | 62.78 µs | 112.85 µs |
| Create 1,000 rows | 34.93 ms | 33.79 ms |
| Reverse those rows | 43.69 ms | 109.66 ms |

The script edit changed a step function from 1 to 3. In eight trials, the source build kept the counter and button every time. Median time from save to DOM update was 23.21 ms for Zvelte and 42.62 ms for Svelte. The 0.7.0 wheel took 148.27 ms in a separate run and reloaded every time. Svelte replaced this component without a page load, resetting its local counter. The next click added three in all trials.

The grid script fell from 34.71 to 4.42 KiB before compression and from 2.46 to 1.51 KiB after gzip. Full-grid time rose from 164.20 µs in the previous run. Svelte's full-grid time rose too. The two tools' timing ranges overlap for both the grid and row creation. Another build ran during part of the benchmark. See [sample ranges and raw data](benchmark/REPORT.md) and the [measurement protocol](benchmark/METHOD.md).

A separate control rotated the wheel, current source and Svelte through every execution order. The checkout updated all 300 cells in 148.35 µs versus 190.43 µs for the wheel and 203.15 µs for Svelte. The checkout beat the wheel in 10 of 12 rounds. Their ranges still overlap. The unrelated counter had a slightly higher median on the checkout (6.85 vs 5.95 µs).

## 🔐 Before deploying

Browser-only apps can use static hosting. Run a compiled Python app with the [Rust server](docs/PRODUCTION.md) or the [Zig server](zigsrc/README.md#-running-a-production-build). From the repository root after building the CLI, try the following commands.

```bash
./target/release/zvelte build examples/03-python-api
./target/release/zvelte start examples/03-python-api --workers 2 --allow compute_factorial,get_server_info,generate_powers
```

Only explicitly allowed methods are callable. The server caches public assets, supports HTTP, SSE and WebSocket RPC, and replaces unhealthy Python workers. Use `--tls-cert`, `--tls-key`, `--auth-file` and `--rate-limit` to protect the API. See the [authenticated SQLite orders API](examples/11-orders-api/README.md) for a working setup with transactions and per-account data. [Compare both Zvelte servers with Reflex and Next.js](benchmark/four/RESULTS.md).

Keep `worker.py`, native libraries and server sources private. Source maps can embed entire components, so review output before publishing.

## 📚 Documentation

| Goal | Read |
| --- | --- |
| Install, run, build or troubleshoot | [User guide](docs/GETTING_STARTED.md) · [CLI reference](docs/CLI_REFERENCE.md) · [Windows](docs/WINDOWS_SETUP.md) |
| Write components and configure an app | [Component format](docs/COMPONENT_FORMAT.md) · [Configuration](docs/CONFIGURATION.md) |
| Understand the codebase | [Project overview](summary.md) · [Architecture](docs/ARCHITECTURE.md) · [Source guide](src/summary.md) |
| Check project readiness | [Roadmap](ROADMAP.md) · [Verification](tests/summary.md) · [Benchmark reproduction](benchmark/README.md) |

## 🧪 Contributing

Run `cargo test --locked -- --test-threads=1` from the repository root. Tests use Python, local sockets and temporary app directories. For Zig, run `(cd zigsrc && zig build test --summary all)`. For runtime changes, also run the [Chromium checks](benchmark/README.md#additional-correctness-checks).

**License** · MIT, as declared in [Cargo.toml](Cargo.toml).
