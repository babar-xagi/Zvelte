# 🦀 How Zvelte compiles and runs an app

[Project overview](../summary.md) · [Examples](../examples/summary.md) · [Verification report](../tests/summary.md)

This guide covers the default Rust implementation. For the independent Zig compiler and Linux host, use the [Zig source guide](../zigsrc/README.md#code-map).

Start with [`main.rs`](main.rs). It passes command-line arguments to `zvelte::run`, exported by [`lib.rs`](lib.rs). The [command dispatcher](cli/args.rs) chooses the operation. The [build coordinator](compiler/codegen.rs) starts a clean CLI build or uses the dev server’s per-project cache.

## 🏗️ From source to output

| Stage | Code to read | Responsibility |
| --- | --- | --- |
| Project setup | [Scaffold](cli/scaffold.rs), [defaults](config/types.rs), [TOML parser](config/toml_parser.rs) | Create the two starter files and read a line-oriented subset of TOML. The scaffold chooses Python mode. An omitted app mode defaults to hybrid. |
| Parsing | [Parser](source/parser.rs), [syntax tree](source/ast.rs) | Represent scripts, state, imports, props, derived values, effects, template nodes and styles as a `Component`. |
| Imports | [Component graph](compiler/components.rs) | Resolve relative imports from each parent, reuse files by canonical path and reject cycles. The entry is component zero. The graph supplies the watch list and CSS scope identifiers. |
| Validation | [Analyzer](semantic/analyzer.rs) | Check script modes, state names and types, component tags, bindings and expression references. Track names local to loops and await branches. `check` ends here. |
| Styles | [Tailwind utilities](compiler/tailwind.rs), [UnoCSS and shared compilation](compiler/unocss.rs) | Collect classes and utility attributes across the graph, expand variants, shortcuts and directives, and combine shared rules with scoped component CSS. `:global(...)` opts out of scoping. |
| HTML and JavaScript | [DOM generator](compiler/js_codegen.rs), [prerenderer](compiler/ssr.rs) | Produce the page shell, optional initial markup, client code, component factories, slot functions and routing logic. |
| Output | [Build coordinator](compiler/codegen.rs), [minifier](compiler/minify.rs) | Write artifacts, optionally compress HTML/CSS/JS, remove unused helpers, shorten generated identifiers and hash JS filenames. Return sizes, counts and watch paths in `BuildResult`. |

[`fast_hash.rs`](fast_hash.rs) supplies the maps, sets, ASCII lookup tables and stack-backed identifiers used throughout the compiler. [`components.rs`](compiler/components.rs) also writes source maps. The generator supplies the full source text of each component as `sourcesContent`.

## 🧩 Where scripts run

| Component block | Execution path |
| --- | --- |
| `<script>` | Client JavaScript. The compiler rewrites state references and generates DOM operations in the browser bundle. |
| `<script lang="python">` | Server Python. Server blocks across components share one generated `worker.py` module and its global names. |
| `<script lang="rust">` | Defaults to native. The [native compiler](compiler/native_compiler.rs) invokes `rustc` to build a shared library and generates Python `ctypes` wrappers for C exports. |
| `<script lang="rust" context="wasm">` | Browser WebAssembly. The [WASM compiler](compiler/wasm_compiler.rs) emits `app.wasm` and JavaScript wrappers. The bundle also embeds the module bytes. |

The `python` and `rust` modes both permit client JavaScript. Use `hybrid` to combine Python and Rust. With `renderer = "wasm"`, the build also sends native-context Rust blocks to the WASM compiler. JavaScript still constructs the DOM.

For compatible Rust code the compiler can use an installed `wasm32-unknown-unknown` target. Its built-in compiler handles a Rust-like subset and special operations such as `mem_alloc`, `str_pack` and `wasi_log`. Strings and JSON cross linear memory as a pointer and byte length. Returns pack both values into an `i64`. [Example 10](../examples/10-v040-wasm-memory/app.zvelte) demonstrates the browser bridge.

## 🐍 Follow a click through the system

In [example 03](../examples/03-python-api/app.zvelte), the factorial button assigns `compute_factorial(count)` to `calculation_result`.

1. The parser extracts literal initial state. The analyzer recognizes the Python function, and the generated JavaScript handler awaits the remote call.
2. The [development server](devserver/server.rs) forwards the request to the worker as one line of JSON. For `count = 5`, the worker returns `{"result":"5! = 120"}`.
3. The handler stores the value and calls `update()`. It recomputes derived state and runs a snapshot of registered callbacks. A text callback writes the result into the DOM.

For a Python function named `f`, the generator provides four ways to call it.

| Browser call | Transport | Response |
| --- | --- | --- |
| `f(...)` | `POST /api/rpc` | One JSON result or error |
| `f_stream(..., callback)` | `POST /api/rpc/stream` | Server-sent events for successive chunks |
| `f_ws(...)` | WebSocket at `/api/ws` | Result matched by request ID |
| `f_ws_stream(..., callback)` | Same WebSocket | Chunks and a completion message |

[`ws.rs`](devserver/ws.rs) implements the handshake and frame codec. WebSocket sessions run on separate threads, but access to the single worker is serialized. A long-running generator can delay another call. Reserve worker standard output for JSON and send application diagnostics to standard error.

## 🚀 Production serving

[`zvelte start`](server/mod.rs) binds an exact port and serves [cached public assets](server/assets.rs) from a build. [RPC handlers](server/rpc.rs) check allowed names and select HTTP, SSE or WebSocket delivery. The [access layer](server/access.rs) handles TLS, per-peer buckets, token checks and secure sessions. The [worker pool](server/pool.rs) applies queue limits, optional method serialization, deadlines and process replacement. See [deployment](../docs/PRODUCTION.md) for configuration.

## ⚡ Rendering and development behavior

- **Updates.** The [generated runtime](compiler/runtime/reactivity.js) groups simple text bindings by state property and skips unchanged writes. [List reconciliation](compiler/runtime/keyed.js) reuses rows by key or by position for unkeyed lists. Each row owns its callbacks and cleanup. An unchanged conditional branch updates its children in place.
- **Prerendering.** `[build] ssr = true` or a nonempty `[routing] prerender` list produces initial HTML at build time. The evaluator handles a subset of expressions, skips function calls and renders the pending branch of `{#await}`. On page load, [hydration](compiler/runtime/hydrate.js) matches elements and text under each parent, attaches handlers and removes unmatched leftovers. Matching bound inputs preserve edits made before startup.
- **Routing.** `Router`, `Route` and `Link` support history or hash navigation. The development server looks for an existing route page before falling back to the root for eligible client routes.
- **Reloads.** The Rust dev server watches configuration and resolved components. Its [dev cache](compiler/incremental.rs) reuses unchanged parses and can skip code generation for compatible text edits. The [browser client](devserver/hot.js) patches live text and CSS. After 0.7.0 it also refreshes compatible compiled Python client functions using existing component state. Other changes can restart the worker and reload the document.
