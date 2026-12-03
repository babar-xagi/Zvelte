# 🏗️ Zvelte Architecture & Internal Design

> A deep dive into the Zvelte Zig compiler pipeline, fine-grained reactive DOM runtime, live hot reload dev server, and Python JSON-RPC/SSE execution model.

---

## 🧭 System Overview

Zvelte is implemented in pure, zero-dependency **Zig (`0.17.1`, `std` only)** and designed around three principles:
1. **Python-First Developer Experience:** Write Python server logic (`<script lang="python">`) and Svelte-style reactive markup in one `.zvelte` file without needing npm or Node.js.
2. **Deterministic Two-File Scaffold:** `zvelte new` generates strictly `app.toml` and `app.zvelte`.
3. **Fine-Grained Scoped DOM Reactivity:** Eliminates Virtual DOM reconciliation; state changes surgically update bound text cells, attributes, conditionals, `{#await}` blocks, and loops with hierarchical subscriber cleanup.

```mermaid
flowchart TD
    subgraph Inputs["📄 Developer Source Files"]
        TOML["app.toml (Configuration)"]
        SFC["app.zvelte + Imported .zvelte Graph"]
    end

    subgraph Core["⚡ Zvelte Compiler Engine (Zig 0.17.1 std-only)"]
        CFG["TOML Parser (toml_parser.zig)"]
        PAR["SFC Parser & Graph Loader (parser.zig / components.zig)"]
        SEM["Semantic Analyzer (analyzer.zig)"]
        JSGEN["Multi-Component DOM & Source Map Codegen (js_codegen.zig / components.zig)"]
        TW["Tailwind CSS Compiler (tailwind.zig)"]
        UNO["UnoCSS Engine (unocss.zig)"]
        PYGEN["Merged Python + SSE Worker Gen (codegen.zig)"]
        NAT["Native C-ABI & wasm32 Compilers (native_compiler.zig / wasm_compiler.zig)"]
    end

    subgraph Runtime["🚀 Runtime & Dev Server"]
        DEV["HTTP DevServer + SSE & WASM Serving (server.zig)"]
        PY["CPython Worker Supervisor (worker.py)"]
        DOM["Browser Scoped DOM + WebAssembly + /app.js.map"]
    end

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

The parser in [`src/source/parser.zig`](../src/source/parser.zig) and component resolver in [`src/compiler/components.zig`](../src/compiler/components.zig) run on a single-threaded `page_allocator`-backed `ArenaAllocator` paired with compile-time `std.StaticStringMap` LUTs to load entry + transitive relative `.zvelte` imports (detecting cycles and deduplicating shared modules) into structured ASTs:

| Region | Syntax | Parser Behavior | Output Target |
|---|---|---|---|
| Imports & Props | `import Card from '...'`, `export let ...`, `$props()` | Relative DAG resolution with cycle checks + prop extraction | `__comp_<id>` factories + `setProp` / `__bindings` |
| Python Server Script | `<script lang="python">` / `context="server"` | Raw Python extraction up to `</script>`; `yield` generators supported cleanly | Merged `worker.py` + `POST /api/rpc` & `/api/rpc/stream` (SSE) |
| Client JS Script | `<script>` / `lang="js"` | `onMount`/`onDestroy`/`$effect`, statement `$: { ... }`, literal hoisting & top-level var tracking | Compiled lifecycle + reactivity inside `app.js` |
| Native / WebAssembly Compute | `<script lang="rust" [context="wasm"]>` | Built-in zero-dep WebAssembly (`wasm_compiler.zig`) bytecode or native C-ABI (`native_compiler.zig`) | Executable `app.wasm` + JS wrappers or optional `libnative.so`/`native.dll` |
| Explicit State | `<state>` / `$:` | Typed declarations (`count: i32 = 0`) & Svelte `$: derived` / `$: { effect }` | `const state = { ... }` + `__recompute_derived()` + `$effect(...)` |
| Template, Slots & Directives | Markup, `<slot>`, `{@html}`, `{#if}`, `{#each}`, `{#await}`, `use:*`, `transition:*`, `bind:*` | Recursive AST + quote-aware `{}` scanner + XSS URL/HTML filtering | Scoped DOM updates, stale-safe `{#await}`, WAAPI/CSS transitions & actions |
| Styles | `<style ...>` | Multi-component `<style>` scoping (`[data-zv-<6hex>]`, `:global(...)`, `@media`) + Tailwind/UnoCSS directives | Unified Preflight + scoped custom + shared utility/attributify `<style>` inside `index.html` |
| Source Maps & Hashing | `[build] source_maps` / `asset_hashing` | Line-level Base64 VLQ Source Map v3 + FNV-1a content hashing | `dist/app[.8hex].js` + `.js.map` |

### Server Secret Isolation
`extractScriptStateVariables` strictly filters top-level assignments through `normalizeSafeLiteral`:
- Safe literals (`"Babar"`, `0`, `true`, `null`, `["a", "b"]`) become reactive UI `state`.
- Non-literal server expressions (`GEMINI_KEY = os.getenv(...)`, database connections, class instances) are **never** emitted into client `app.js`, keeping secrets inside CPython `worker.py`.

---

## ⚡ 2. Scoped Fine-Grained Reactive DOM Model

Instead of Virtual DOM diffing:
1. Dynamic text cells `{expr}` register a subscriber closure tied to their parent scope (`__curr_scope`).
2. Dynamic control blocks (`{#if}`, `{#each}`) create child scope prefixes (`root/if_...`, `root/each_...`).
3. Before re-rendering a block, `__clear_scope(scopeId)` removes all stale child subscribers recursively (including nested blocks), then renders fresh DOM nodes under that scope.
4. `update()` iterates over a `subscribers.slice()` snapshot, avoiding re-render leaks or infinite subscriber growth loops.

---

## 🔌 3. Dev Server, Hot Reload & Python IPC

Implemented in [`src/devserver/server.zig`](../src/devserver/server.zig):
- **Port Fallback:** Probes `port..port+9` cleanly using cross-platform `std.Io.net` TCP listeners.
- **CPython Supervisor:** Spawns `python3 -u .zvelte/dev/worker.py` (falling back to configured `[python] executable` or `python`) communicating over unbuffered `stdin`/`stdout` JSON-RPC (`POST /api/rpc`) and chunked SSE (`POST /api/rpc/stream`).
- **Live Hot Reload:** When `hot_reload = true`, monitors file mtimes of `app.toml`, the entry `.zvelte`, and all transitively imported `.zvelte` components, rebuilds `.zvelte/dev/`, restarts `worker.py`, serves `/app.wasm` and `/app.js.map`, increments `/__zvelte_version`, and injects a lightweight reload poller into dev responses (leaving `dist/index.html` clean).

---

## 📁 4. Current Scope Boundaries (See [ROADMAP.md](../ROADMAP.md))

- **Client-Side Router & SSR (`v0.3.0+`):** Built-in SPA routing (`navigate()`, dynamic `[slug]` routes), pre-rendered multi-page SSG/SSR, and WebSocket bidirectional RPC are next on the `v0.3.0+` roadmap.
- **Standalone `wasm32` Emission:** Zvelte's built-in zero-dependency `wasm32` emitter compiles numeric/control-flow exports (`i32`, `i64`, `f32`, `f64`, loops, recursion) with zero external tools; when a `wasm32-unknown-unknown` `rustc` sysroot is detected on disk via [`src/compiler/wasm_compiler.zig`](../src/compiler/wasm_compiler.zig), full `#![no_std]` Rust modules can also be compiled seamlessly.
