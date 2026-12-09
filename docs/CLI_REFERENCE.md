# 🛠️ Zvelte CLI Reference Manual

> Command-line interface documentation for `zvelte` (`0.4.0`, deep-optimized Rust core). Also invocable as `python3 -m zvelte` or via `pip install zvelte`.

---

## 💻 Synopsis

```bash
zvelte <command> [path]
```

---

## 📑 Command Summary

| Command | Arguments | Description |
|---|---|---|
| `zvelte new` | `<project-name>` | Creates a new Python-first Zvelte project with strictly `app.toml` and `app.zvelte`. |
| `zvelte check` | `[path]` | Parses `app.toml` + entry/imported `.zvelte` graph and runs semantic validation without generating outputs. |
| `zvelte build` | `[path]` | Compiles production assets (`index.html`, `app.js`, `app.js.map`, `worker.py`) into `[build] output` (default: `dist/`). |
| `zvelte dev` | `[path]` | Starts the Rust HTTP dev server with port fallback, multi-file hot reload watching, and CPython RPC supervisor. |
| `zvelte clean` | `[path]` | Removes configured build output, cache (`.zvelte/`), and legacy `.rustby/` while preserving source files. |
| `zvelte --version` | None | Prints `zvelte version 0.4.0`. |
| `zvelte --help` | None | Displays usage help. |

---

## 📌 Detailed Command Specifications

### `zvelte new <project-name>`
Scaffolds a workspace conforming strictly to the **Two-File Contract**:
- Allows only ASCII alphanumeric characters, `-`, and `_` (1–128 chars; rejects `/`, `\`, `.`, `..`).
- Refuses to overwrite an existing directory.
- Emits strictly `app.toml` (`mode = "python"`) and `app.zvelte`.

### `zvelte check [path]`
- Parses `[path]/app.toml` and recursively resolves the component import graph from `[project] entry` (catching missing files or circular imports).
- Validates mode compatibility (`python`, `rust`, `hybrid`), `<state>` types and uniqueness, `export let` / `$props()` declarations, `$:` derived & reactive effect blocks, component tags/imports, `{#await}`/`{@html}`/`use:action`/`transition:*` directives, `bind:*` targets, `{#each}` collections/index scopes, and identifiers inside event/`{#if}`/`{#each}`/`{#await}`/`{expr}` expressions.

### `zvelte build [path]`
Writes production artifacts to `[build] output` (default `dist/`), honoring `[build] ssr = true`, `[routing] prerender = [...]`, `[build] minify = true`, `[build] source_maps = true`, and `[build] asset_hashing = true`:
- `index.html`: HTML5 shell with injected `<style>` CSS (preflights + component-scoped `[data-zv-*]` `<style>` blocks + unified Tailwind / UnoCSS utility & attributify rules; no dev reload script). When `ssr = true` or `prerender` is set, pre-renders initial HTML into `<div id="app" data-zvelte-ssr="true">`. CLI output prints exact byte size, compiled Tailwind/UnoCSS counts, and pre-rendered route count.
- `<route>/index.html`: Multi-page SSG pre-rendered HTML files for every extra route in `[routing] prerender` (e.g. `dist/about/index.html`, `dist/posts/rust-core/index.html`) referencing `/<js_filename>`.
- `app.js` *(or `app.<8hex>.js` when `asset_hashing = true`)*: Multi-component reactive DOM runtime, optional client-side router, child component factories, slot builders, XSS URL/HTML sanitizers (DCE-pruned when unused under `minify = true`), lifecycle/transition runtime, HTTP RPC / SSE / WebSocket (`ws://.../api/ws`) client proxies, optional embedded `wasm32` bindings, and trailing `//# sourceMappingURL=...`.
- `app.js.map` *(or `app.<8hex>.js.map`)*: ECMA-426 Base64 VLQ Source Map v3 JSON mapping generated JS (including minified JS 1:1!) back to all resolved `.zvelte` source files (emitted when `[build] source_maps = true`).
- `app.wasm`: Standalone `wasm32` WebAssembly module compiled via Zvelte's built-in zero-dependency WebAssembly binary compiler (supporting linear memory, `__zvelte_alloc`, static data segments, `&str`/`String`/`Json` fat-pointer ABI, and WASI Preview 1) or optional `rustc --target wasm32-unknown-unknown` when `<script context="wasm">` or `renderer = "wasm"` is used.
- `worker.py`: Standalone CPython stdio JSON-RPC & generator SSE/WS streaming worker (emitted when Python server or native Rust scripts exist across any component in the graph).
- `libnative.so` / `libnative.dylib` / `native.dll`: Compiled shared library (emitted only when `<script lang="rust" context="native">` is used in `hybrid`/`rust` mode).

### `zvelte dev [path]`
- Compiles the project into `.zvelte/dev/` (including pre-rendered SSG pages, `/app.js.map`, `/app.wasm`, and hashed assets when configured).
- Launches supervised CPython worker (`[python] executable`, fallback `python3` / `python`) if `worker.py` is generated.
- Binds `host:port` (automatically probing `port..port+9` if busy).
- Exposes `POST /api/rpc` (JSON-RPC), `POST /api/rpc/stream` (`text/event-stream` SSE), `GET /api/ws` (pure-Rust RFC 6455 bidirectional WebSocket RPC + generator push streaming), `GET /app.wasm` (`application/wasm`), `/app.js.map`, pre-rendered SSG routes, and automatic SPA history fallback on routed apps.
- Watches `app.toml`, entry `.zvelte`, and all imported child `.zvelte` files when `hot_reload = true`, recompiling `.zvelte/dev/`, restarting the Python worker, and triggering browser reload via `/__zvelte_version`.

### `zvelte clean [path]`
- Deletes configured `[build] output` (`dist/`), `[build] cache` (`.zvelte/`), and `.rustby/` safely without modifying `app.toml` or `app.zvelte`.
