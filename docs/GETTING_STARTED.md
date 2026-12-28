# 🚀 Your first Zvelte app

[Home](../README.md) · [CLI commands](CLI_REFERENCE.md) · [Configuration](CONFIGURATION.md) · [Windows PowerShell](WINDOWS_SETUP.md)

This walkthrough starts with a working project, calls Python from a button, then builds a browser-only example for static preview. The commands use Bash on Linux, WSL Ubuntu or macOS.

## 📦 Quick start with the PyPI wheel

From an empty folder with Python 3.10+ and uv installed, run the following commands.

```bash
uv venv
source .venv/bin/activate
uv pip install zvelte==0.7.0
zvelte new my-app
cd my-app
zvelte dev
```

Open the printed address. See [Python frontend](PYTHON_FRONTEND.md) for a client-only example. The steps below cover building from source.

## 🧰 1. Check your tools

Use a current stable Rust toolchain with the 2024 edition, Cargo, Git and Python 3.10 or newer. Inside WSL, run the checks in your Ubuntu shell. A Windows-only Python or Rust installation might not be available there.

```bash
git --version
rustc --version
cargo --version
python3 --version
```

The default Rust build includes HTTP and TLS dependencies for the production server. The built-in app workflow requires no Node.js installation. Node and npm are used by the separate [benchmark suite](../benchmark/README.md).

## 🦀 2. Build the CLI

If you have already cloned the repository, start in its root and skip the first two commands.

```bash
git clone https://github.com/babar-xagi/Zvelte.git
cd Zvelte
cargo build --locked --release
export PATH="$PWD/target/release:$PATH"
zvelte --version
```

Expect `zvelte version 0.7.0` from the Rust CLI. See the [release notes](../CHANGELOG.md). To install a persistent copy, run `cargo install --locked --path .` from the repository root and ensure Cargo's bin directory is on your PATH.

**Zig option on Linux or WSL2** · With [the Zig prerequisites](../zigsrc/README.md) installed, use the commands below from the checkout root in place of the Cargo build and PATH commands. The remaining app commands use whichever binary is first on your PATH.

```bash
(cd zigsrc && zig build -Doptimize=ReleaseFast -Dstrip=true)
export PATH="$PWD/zigsrc/zig-out/bin:$PATH"
command -v zvelte
```

**Quick check** · Run `zvelte dev examples/01-counter`. Open the URL from the terminal, increment the counter, then press **Ctrl+C** in the terminal. This app runs entirely in the browser.

## 📦 3. Create and run a project

Start in the repository root. Moving to its parent keeps your new app outside the framework checkout.

```bash
cd ..
zvelte new my-app
cd my-app
zvelte check
zvelte dev
```

Open [http://127.0.0.1:3000/](http://127.0.0.1:3000/) or the address the CLI prints. A busy port can change the address. Click the counter and check that the displayed square follows it. The app uses two source files.

| File | What to edit |
| --- | --- |
| `app.toml` | Project entry, Python executable, host, port and output options |
| `app.zvelte` | Server functions, initial values, markup, event handlers and styles |

Keep the server running while editing. Zvelte 0.7.0 patches static text and compatible CSS in client-only apps. Try incrementing a counter and editing its heading. Scripts, structural edits and apps with a Python worker still trigger full reloads, which can reset unsaved form data. The Rust source after 0.7.0 also supports [compatible Python function edits](PYTHON_FRONTEND.md#editing-a-running-app).

## 🐍 4. Call Python from a button

With Zvelte 0.7.0, try [the Python-only counter and async API example](PYTHON_FRONTEND.md). The walkthrough below also works with the published 0.6.0 wheel and Zig.

In the new tutorial app, replace `app.zvelte` with this small example.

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

1. Click **Count** once. The client changes `2` to `3` without calling Python.
2. Click **Square on server**. A generated helper sends a request to `POST /api/rpc`. The worker calls `square(3)` and the page shows **Result 9**.
3. Open the browser's Network tab to inspect the response. Try another value.

Literal assignments can become browser state. Keep secrets in server environment variables and validate function arguments. Treat helpers exposed over RPC as server endpoints.

## 🧩 5. Add a reorderable list

Append this separate client script and markup below the result. Save, type a note into the first input and select **Reverse**. The note should follow its original row.

```html
<script>
let tasks = [{id: 1, title: "Review"}, {id: 2, title: "Ship"}];
function reverseTasks() { tasks = tasks.slice().reverse(); }
</script>

<button click={reverseTasks}>Reverse</button>
{#each tasks as task (task.id)}
  <label>{task.title} <input></label>
{/each}
```

The key identifies a task across positions. Use a unique ID that stays with that task. Without a key, Zvelte reuses rows by position. See [list syntax and bindings](COMPONENT_FORMAT.md).

## 📦 6. Build and inspect output

Stop the server with **Ctrl+C**. In the existing `[build]` section of `app.toml`, change the matching keys and add missing keys. Keep the other settings.

```toml
[build]
output = "dist"
minify = true
asset_hashing = true
source_maps = false
ssr = true
```

```bash
zvelte check
zvelte build
ls -la dist
```

The HTML contains prerendered markup. The hashed JavaScript file attaches listeners to matching nodes when the page starts. Incompatible markup may be replaced. Python calls still require a running backend. The [router example](../examples/09-v030-router-ssr-ws/app.toml) shows how to generate additional pages.

> [!WARNING]
> Keep `worker.py`, native source and libraries on the server. Source maps can include entire components. Turning maps off does not remove old files from a previous output directory. Publish only reviewed browser assets from a fresh build.

### 🚀 Start the compiled Python app

In the tutorial app directory, run `zvelte start --allow square --workers 2`. Open [the production build](http://127.0.0.1:3000/) and click the same buttons. Stop with **Ctrl+C**. Rebuild after edits. Review [deployment and access control](PRODUCTION.md) before allowing external traffic.

### 🌐 Preview a static app

Return to the **framework repository root** for this separate example. The counter has no server calls.

```bash
zvelte build examples/01-counter
python3 -m http.server 8080 --bind 127.0.0.1 --directory examples/01-counter/dist
```

Visit [http://127.0.0.1:8080/](http://127.0.0.1:8080/) and click the counter. Stop the preview with **Ctrl+C**. This local preview does not implement RPC. For the tutorial's Python app, use `zvelte dev` locally. Use `zvelte start` for the built app.

## 🛠️ Troubleshooting

| Symptom | What to check |
| --- | --- |
| `zvelte: command not found` | Repeat the PATH export from the repository root in this shell, or run `./target/release/zvelte --version` there. |
| `failed to read app.toml` | Run inside an app directory or supply a directory such as `zvelte check examples/03-python-api` from the repository root. |
| Worker fails to start | Run `python3 --version`. Check `[python] executable` and install application dependencies in the same Python environment. |
| A button cannot reach Python | Use the dev server URL and inspect the terminal and Network tab. Static previews cannot answer `/api/rpc`. |
| An edit reloads the page | The 0.7.0 wheel reloads on script changes. In newer Rust source, keep the template, state and function signatures stable. Check the terminal for compile errors or a reload message. |
| `check` passes but JavaScript fails | Inspect the browser console. The template checker does not cover all embedded JavaScript errors. |

Only run `zvelte clean` after reviewing the configured output and cache paths. It deletes those directories recursively. [Review the cleanup rules](CLI_REFERENCE.md#cleanup) before using custom paths.
