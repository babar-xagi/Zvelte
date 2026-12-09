# 🏗️ Zvelte Architecture & Internal Design

> A deep dive into the Zvelte deep-optimized Rust (`edition = "2024"`, `std`-only) compiler pipeline, fine-grained reactive DOM runtime, live hot reload dev server, and Python JSON-RPC/SSE execution model.

---

## 🧭 System Overview

Zvelte is implemented in pure, zero-dependency **Rust (`edition = "2024"`, `std` only)** and designed around three principles:
1. **Python-First Developer Experience:** Write Python server logic (`<script lang="python">`) and Svelte-style reactive markup in one `.zvelte` file without needing npm or Node.js.
2. **Deterministic Two-File Scaffold:** `zvelte new` generates strictly `app.toml` and `app.zvelte`.
3. **Fine-Grained Scoped DOM Reactivity:** Eliminates Virtual DOM reconciliation; state changes surgically update bound text cells, attributes, conditionals, `{#await}` blocks, and loops with hierarchical subscriber cleanup.

```mermaid
flowchart TD
    subgraph Inputs["📄 Developer Source Files"]
        TOML["app.toml (Configuration)"]
        SFC["app.zvelte + Imported .zvelte Graph"]
    end

    subgraph Core["🦀 Zvelte Compiler Engine (Deep-Optimized Rust 2024 std-only)"]
        HASH["Fast Hash, ASCII LUTs & StackVar (fast_hash.rs)"]
        CFG["TOML Parser (toml_parser.rs)"]
        PAR["Zero-Copy SFC Parser & Graph Loader (parser.rs / components.rs)"]
        SEM["Zero-Clone Semantic Analyzer (analyzer.rs)"]
        JSGEN["Multi-Component DOM & Source Map Codegen (js_codegen.rs / components.rs)"]
        TW["Tailwind CSS Compiler (tailwind.rs)"]
        UNO["UnoCSS Engine (unocss.rs)"]
        PYGEN["Merged Python + SSE Worker Gen (codegen.rs)"]
        NAT["Native C-ABI & wasm32 Compilers (native_compiler.rs / wasm_compiler.rs)"]
    end

    subgraph Runtime["🚀 Runtime & Dev Server"]
        DEV["HTTP DevServer + SSE & WASM Serving (server.rs)"]
        PY["CPython Worker Supervisor (worker.py)"]
        DOM["Browser Scoped DOM + WebAssembly + /app.js.map"]
    end

    HASH -.-> PAR
    HASH -.-> SEM
    HASH -.-> UNO
    HASH -.-> JSGEN
    TOML --> CFG --> SEM
    SFC --> PAR --> SEM
    SEM --> TW --> UNO --> JSGEN
    SEM --> PYGEN
    SEM --> NAT
    NAT -. "ctypes / app.wasm" .-> PY
    NAT -. "WebAssembly.instantiate" .-> DOM
    JSGEN --> DEV --> DOM
    PYGEN --> PY
    DEV == "POST /api/rpc & /api/rpc/stream (SSE)" ==> PY
```

---

## 🧩 1. Component Graph & `.zvelte` Pipeline

The zero-copy byte-slice parser in [`src/source/parser.rs`](../src/source/parser.rs) and component resolver in [`src/compiler/components.rs`](../src/compiler/components.rs) use word-chunked `FxHasher` maps/sets ([`src/fast_hash.rs`](../src/fast_hash.rs)), compile-time 256-entry ASCII LUTs, and zero-clone passes (`validate_component`, `compile_all_styles_multi`, generic `SourceMapBuilder::build`) to load entry + transitive relative `.zvelte` imports (detecting cycles and deduplicating shared modules) into structured ASTs:

| Region | Syntax | Parser Behavior | Output Target |
|---|---|---|---|
| Imports & Props | `import Card from '...'`, `export let ...`, `$props()` | Relative DAG resolution with cycle checks + prop extraction | `__comp_<id>` factories + `setProp` / `__bindings` |
| Python Server Script | `<script lang="python">` / `context="server"` | Raw Python extraction up to `</script>`; `yield` generators supported cleanly | Merged `worker.py` + `POST /api/rpc` & `/api/rpc/stream` (SSE) |
| Client JS Script | `<script>` / `lang="js"` | `onMount`/`onDestroy`/`$effect`, statement `$: { ... }`, literal hoisting & top-level var tracking | Compiled lifecycle + reactivity inside `app.js` |
| Native / WebAssembly Compute | `<script lang="rust" [context="wasm"]>` | Built-in zero-dep WebAssembly (`wasm_compiler.rs`) bytecode or native C-ABI (`native_compiler.rs`) with disk-first sysroot discovery | Executable `app.wasm` + JS wrappers or optional `libnative.so`/`native.dll` |
| Explicit State | `<state>` / `$:` | Typed declarations (`count: i32 = 0`) & Svelte `$: derived` / `$: { effect }` | `const state = { ... }` + `__recompute_derived()` + `$effect(...)` |
| Template, Slots & Directives | Markup, `<slot>`, `{@html}`, `{#if}`, `{#each}`, `{#await}`, `use:*`, `transition:*`, `bind:*` | Recursive AST + quote-aware `{}` scanner + XSS URL/HTML filtering | Scoped DOM updates, stale-safe `{#await}`, WAAPI/CSS transitions & actions |
| Styles | `<style ...>` | Zero-clone multi-component `<style>` scoping (`[data-zv-<6hex>]`, `:global(...)`, `@media`) + O(1) Tailwind/UnoCSS engines | Unified Preflight + scoped custom + shared utility/attributify `<style>` inside `index.html` |
| Source Maps & Hashing | `[build] source_maps` / `asset_hashing` | Line-level Base64 VLQ Source Map v3 + stack FNV-1a content hashing | `dist/app[.8hex].js` + `.js.map` |

### Server Secret Isolation
`extract_script_state_variables` strictly filters top-level assignments through `normalize_safe_literal`:
- Safe literals (`"Babar"`, `0`, `true`, `null`, `["a", "b"]`) become reactive UI `state`.
- Non-literal server expressions (`GEMINI_KEY = os.getenv(...)`, database connections, class instances) are **never** emitted into client `app.js`, keeping secrets inside CPython `worker.py`.

---

## ⚡ 2. Scoped Fine-Grained Reactive DOM Model

Instead of Virtual DOM diffing:
1. Dynamic text cells `{expr}` register a subscriber closure tied to their parent scope (`__curr_scope`).
2. Dynamic control blocks (`{#if}`, `{#each}`, `{#await}`) create child scope prefixes (`root/if_...`, `root/each_...`, `root/await_...`).
3. Before re-rendering a block, `__clear_scope(scopeId)` removes all stale child subscribers and runs scope cleanups recursively (including nested blocks and child components), then renders fresh DOM nodes under that scope.
4. `update()` iterates over a `subscribers.slice()` snapshot, avoiding re-render leaks or infinite subscriber growth loops.

---

## 🔌 3. Dev Server, Hot Reload & Python IPC

Implemented in [`src/devserver/server.rs`](../src/devserver/server.rs):
- **Port Fallback:** Probes `port..port+9` cleanly using `std::net::TcpListener`.
- **CPython Supervisor:** Spawns `python3 -u .zvelte/dev/worker.py` (falling back to configured `[python] executable` or `python`) communicating over unbuffered `stdin`/`stdout` JSON-RPC (`POST /api/rpc`) and chunked SSE (`POST /api/rpc/stream`).
- **Live Hot Reload:** When `hot_reload = true`, monitors file mtimes of `app.toml`, the entry `.zvelte`, and all transitively imported `.zvelte` components, rebuilds `.zvelte/dev/`, restarts `worker.py`, serves `/app.wasm` and `/app.js.map`, increments `/__zvelte_version`, and injects a lightweight reload poller into dev responses (leaving `dist/index.html` clean).

---

## 📁 4. Current Scope Boundaries (See [ROADMAP.md](../ROADMAP.md))

- **Client-Side Router & SSR (`v0.3.0+`):** Built-in SPA routing (`navigate()`, dynamic `[slug]` routes), pre-rendered multi-page SSG/SSR, and WebSocket bidirectional RPC are next on the `v0.3.0+` roadmap.
- **Standalone `wasm32` Emission:** Zvelte's built-in zero-dependency `wasm32` emitter compiles numeric/control-flow exports (`i32`, `i64`, `f32`, `f64`, loops, recursion) with zero external tools; when a `wasm32-unknown-unknown` `rustc` sysroot is detected on disk via [`src/compiler/wasm_compiler.rs`](../src/compiler/wasm_compiler.rs), full `#![no_std]` Rust modules can also be compiled seamlessly.
