# 🏗️ How Zvelte works

[Home](../README.md) · [Source guide](../src/summary.md) · [Component format](COMPONENT_FORMAT.md) · [Verification](../tests/summary.md)

The CLI compiles an app on the developer's machine. The browser runs generated JavaScript. When a page calls a Python function, the selected server forwards the request to a Python process.

```mermaid
flowchart TD
    Config["app.toml"] --> Compiler["Rust or Zig compiler"]
    Source["Entry and imported .zvelte files"] --> Compiler
    Compiler --> Client["HTML, styles and JavaScript"]
    Compiler --> Worker["Optional worker.py"]
    Compiler --> Wasm["Optional app.wasm"]
    Compiler --> Native["Optional native library"]
    Client --> Browser["Browser DOM"]
    Wasm --> Browser
    Browser <-->|HTTP, SSE or WebSocket| Dev["Rust or Zig server"]
    Dev <-->|JSON over stdin and stdout| Worker
    Worker -->|ctypes| Native
```

## ⚡ Two implementations

Rust is the default toolchain. The [Zig source tree](../zigsrc/README.md) builds a separate CLI with the same app layout. Each compiler embeds its own copy of the JavaScript runtime. The browser executes JavaScript for both builds.

The [Rust server](../src/server/mod.rs) uses Tokio, Axum and Rustls. The [Zig server](../zigsrc/src/server/main.zig) uses Linux sockets and OpenSSL through a C adapter with a bounded number of connection threads. Both supervise Python workers. The SQLite orders example runs its database logic in Python in both cases.

## 🦀 Rust compilation

1. The [CLI](../src/cli/args.rs) reads `app.toml`. The [resolver](../src/compiler/components.rs) loads relative imports, detects cycles and records the files the dev server should watch.
2. The [parser](../src/source/parser.rs) collects scripts, state, templates and styles. The [analyzer](../src/semantic/analyzer.rs) checks names in scope, including list keys and index variables. `zvelte check` ends after validation.
3. The [JavaScript generator](../src/compiler/js_codegen.rs) writes the root and child factories into a common buffer. Factories share runtime helpers. Disabled source maps skip line tracking. CSS rules are collected across components.
4. The [prerenderer](../src/compiler/ssr.rs) evaluates supported template expressions for configured routes. Route rendering reuses a string buffer. The [minifier](../src/compiler/minify.rs) reuses scratch storage and preserves prerendered whitespace.
5. The [build coordinator](../src/compiler/codegen.rs) writes browser files and any server artifacts. The [WASM compiler](../src/compiler/wasm_compiler.rs) supports bulk memory copy and packed string returns. The [native compiler](../src/compiler/native_compiler.rs) invokes `rustc` for shared libraries.

## ⚡ Browser updates

[Reactivity](../src/compiler/runtime/reactivity.js) gives each block a collection of update jobs and cleanup callbacks. Simple text expressions that depend on one state property share a comparison. An unrelated counter can skip all 300 bindings in the grid benchmark. Objects can change in place, so complex expressions take a more conservative path.

[List reconciliation](../src/compiler/runtime/keyed.js) checks the unchanged prefix, looks up remaining keys and reuses matching rows. It moves nodes into the new order, updates item and index bindings, and disposes removed rows. Unkeyed lists use positions. Simple rows displaying only their primitive key can discard temporary update jobs. Rows with actions or nested components keep their own cleanup state.

[Hydration](../src/compiler/runtime/hydrate.js) walks the prerendered children of each parent in order. Compatible nodes stay connected. Handlers attach to those nodes, bound inputs can preserve early edits and stale nodes are removed. HTML normalization or a different initial branch can require new nodes. Prerendering takes place at build time and does not execute Python server calls.

## 🐍 Worker and development server

The [server](../src/devserver/server.rs) uses socket readiness on Linux, buffers worker output and serializes exchanges with one worker. WebSocket sessions have separate threads, but a long worker request can still delay other clients. The [CLI reference](CLI_REFERENCE.md) lists the endpoints.

A successful rebuild updates the watch list and version, restarts the worker when necessary and sends a reload event. Browsers without EventSource poll the version endpoint. The resulting page load can reset client state.

## 🔐 Publishing boundaries

Top-level literal assignments in Python scripts can become client state. Source maps can contain complete server blocks. Use environment variables for secrets, validate server inputs and publish only reviewed client files. The [production host](PRODUCTION.md) reads a prebuilt manifest and preloads specific assets. Its bounded queue dispatches each call to one persistent Python worker. Each worker owns its pipes until the final frame or replacement. Global Python state is local to each process. The [access layer](../src/server/access.rs) accepts TLS connections, checks per-peer rate limits, verifies Bearer tokens or session cookies and passes identity to Python. The optional shared write queue acquires a permit before dispatch so waiting writes do not hold workers.
