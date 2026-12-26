# Zvelte 🦀 ⚡

Zvelte is a full-stack web framework. Write the UI and optional Python server functions in a single `.zvelte` component. The compiler generates HTML, CSS and JavaScript. Browser-only apps can run on static hosting. For an API, the Zvelte server forwards calls to Python workers.

Choose the default [Rust implementation](src/summary.md) or the independent [Zig implementation](zigsrc/README.md). Both use the same app format and CLI commands. Each builds its own executable.

[🚀 Get started](docs/GETTING_STARTED.md) · [🧩 Examples](examples/summary.md) · [📊 Four-way results](benchmark/four/RESULTS.md) · [🗺️ Progress](ROADMAP.md) · [📜 Changes](CHANGELOG.md)

**Current status** · The Rust CLI and Python package are at `0.6.0`. The separate Zig build reports `0.4.0`. Use `dev` locally and `start` to serve a completed build.

## 💡 Why use Zvelte?

Suppose you have a Python calculation and want a small dashboard around it. In Zvelte, the calculation, the button that calls it and the result can live in one file. You can start with two project files and add reusable components as the app grows.

```html
<script lang="python">
count = 2
result = 0

def square(n):
    return int(n) ** 2
</script>

<button click={count++}>Count {count}</button>
<button click={result = square(count)}>Square on server</button>
<p>Result {result}</p>
```

Click **Count** once and the browser displays `3`. Click **Square on server** and the development server sends `3` to Python. The result becomes `9`. [Try this example step by step](docs/GETTING_STARTED.md).

### 💬 Show a browser alert with Python syntax

In Zvelte 0.6.0, put this in `app.zvelte`, run `zvelte dev` and click the button.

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
python -m pip install zvelte==0.6.0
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

On Linux or WSL2, use Zig 0.17.1, a C toolchain and OpenSSL development headers (`libssl-dev` on Ubuntu). Stop the Rust dev server first to reuse its port. From the repository root run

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

Edit `app.zvelte` and save. A successful rebuild reloads the page and can reset its state. Stop the server and run `zvelte build` to write `dist/`.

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

In the [four-way benchmark](benchmark/four/RESULTS.md), Zig Zvelte had the lowest HTTPS P95 in both 10-minute runs. Rust and Zig traded places in the short throughput tests. Rust used the least sampled server memory in the final run. All four apps preserved 1,000 keyed rows on reversal.

[Download or open the interactive HTML locally](benchmark/zvelte-reflex-nextjs.html) for charts, request traces and source files. The [measurement guide](benchmark/four/README.md) explains the workload and limits.

### Earlier comparison with official Svelte

The [runtime update](CHANGELOG.md) passed **53 Rust tests** and browser checks across **10 example apps** on Ubuntu under WSL2. On the measured 1,000-row list, appending a row fell from 20.70 ms to 0.92 ms. All 1,000 original nodes survived reversal. The compressed list app grew from 1.77 to 2.97 KiB.

Official Svelte had lower median times for updating all 300 cells and for showing a saved edit in development. See the [results and ranges](benchmark/REPORT.md), [interactive charts](benchmark/index.html) and [measurement protocol](benchmark/METHOD.md). To interact with the charts, open `benchmark/index.html` locally.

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
