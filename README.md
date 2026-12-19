# 🦀 Zvelte

Build a reactive web interface around Python functions in a single `.zvelte` component. A Rust compiler generates HTML, CSS and browser JavaScript. A Python worker handles server calls when the app needs them.

[🚀 Get started](docs/GETTING_STARTED.md) · [🧩 Examples](examples/summary.md) · [📊 Benchmarks](benchmark/REPORT.md) · [🗺️ Progress](ROADMAP.md) · [📜 Changes](CHANGELOG.md)

**Current status** · The CLI reports `0.4.0`. The keyed DOM, hydration and compiler updates on `main` are newer than the tagged release. The development server is intended for local use.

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

### 📦 Create your own app

Run these commands from the repository root. The PATH change applies to the current shell.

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

For optional native Rust, WebAssembly, streaming and routing, see the [ten example apps](examples/summary.md). The [chatbot demo](examples/04-ai-chatbot/README.md) illustrates a Python-backed interface.

<details>
<summary>🖼️ Chatbot screenshot</summary>

![Chatbot interface with a conversation and provider controls](docs/assets/ai-chatbot-demo.png)

</details>

## 📊 What changed on main?

The [runtime update](CHANGELOG.md#unreleased) passed **53 Rust tests** and browser checks across **10 example apps** on Ubuntu under WSL2. On the measured 1,000-row list, appending a row fell from 20.70 ms to 0.92 ms. All 1,000 original nodes survived reversal. The compressed list app grew from 1.77 to 2.97 KiB.

Official Svelte had lower median times for updating all 300 cells and for showing a saved edit in development. See the [results and ranges](benchmark/REPORT.md), [interactive charts](benchmark/index.html) and [measurement protocol](benchmark/METHOD.md). To interact with the charts, open `benchmark/index.html` locally.

## 🔐 Before deploying

Browser-only apps can use static hosting. A Python app needs a server that connects browser requests to the worker. A production `zvelte start` command is still planned. Keep `worker.py`, native libraries and server sources private. Source maps can embed entire components, so review output before publishing.

## 📚 Documentation

| Goal | Read |
| --- | --- |
| Install, run, build or troubleshoot | [User guide](docs/GETTING_STARTED.md) · [CLI reference](docs/CLI_REFERENCE.md) · [Windows](docs/WINDOWS_SETUP.md) |
| Write components and configure an app | [Component format](docs/COMPONENT_FORMAT.md) · [Configuration](docs/CONFIGURATION.md) |
| Understand the codebase | [Project overview](summary.md) · [Architecture](docs/ARCHITECTURE.md) · [Source guide](src/summary.md) |
| Check project readiness | [Roadmap](ROADMAP.md) · [Verification](tests/summary.md) · [Benchmark reproduction](benchmark/README.md) |

## 🧪 Contributing

Run `cargo test --locked -- --test-threads=1` from the repository root. Tests use Python, local sockets and temporary app directories. For runtime changes, also run the [Chromium checks](benchmark/README.md#additional-correctness-checks).

**License** · MIT, as declared in [Cargo.toml](Cargo.toml).
