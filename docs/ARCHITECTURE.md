# 🏗️ Zvelte Architecture & Internal Design

> A deep dive into the Zvelte Rust compiler pipeline, fine-grained reactive DOM runtime, live hot reload dev server, and Python JSON-RPC execution model.

---

## 🧭 System Overview

Zvelte is implemented in pure, zero-dependency **Rust (`edition = "2024"`, `std` only)** and designed around three principles:
1. **Python-First Developer Experience:** Write Python server logic (`<script lang="python">`) and Svelte-style reactive markup in one `.zvelte` file without needing npm, Node.js, or knowing Rust.
2. **Deterministic Two-File Scaffold:** `zvelte new` generates strictly `app.toml` and `app.zvelte`.
3. **Fine-Grained Scoped DOM Reactivity:** Eliminates Virtual DOM reconciliation; state changes surgically update bound text cells, attributes, conditionals, and loops with hierarchical subscriber cleanup.

```mermaid
flowchart TD
    subgraph Inputs["📄 Developer Source Files"]
        TOML["app.toml (Configuration)"]
        SFC["app.zvelte + Imported .zvelte Graph"]
    end

    subgraph Core["🦀 Zvelte Compiler Engine (Rust std-only)"]
        CFG["TOML Parser (toml_parser.rs)"]
        PAR["SFC Parser & Graph Loader (parser.rs / components.rs)"]
        SEM["Semantic Analyzer (analyzer.rs)"]
        JSGEN["Multi-Component DOM & Source Map Codegen (js_codegen.rs / components.rs)"]
        TW["Tailwind CSS Compiler (tailwind.rs)"]
        UNO["UnoCSS Engine (unocss.rs)"]
        PYGEN["Merged Python Worker Gen (codegen.rs)"]
        NAT["Optional Rust C-ABI Compiler (native_compiler.rs)"]
    end

    subgraph Runtime["🚀 Runtime & Dev Server"]
        DEV["HTTP DevServer + Transitive Watcher (server.rs)"]
        PY["CPython Worker Supervisor (worker.py)"]
        DOM["Browser Fine-Grained DOM + /app.js.map"]
    end

    TOML --> CFG --> SEM
    SFC --> PAR --> SEM
    SEM --> TW --> UNO --> JSGEN
    SEM --> PYGEN
    SEM --> NAT
    NAT -. ctypes .-> PY
    JSGEN --> DEV --> DOM
    PYGEN --> PY
    DEV == "POST /api/rpc (stdio JSON-RPC)" ==> PY
```

---

## 🧩 1. Component Graph & `.zvelte` Pipeline

The parser in [`src/source/parser.rs`](../src/source/parser.rs) and component resolver in [`src/compiler/components.rs`](../src/compiler/components.rs) load entry + transitive relative `.zvelte` imports (detecting cycles and deduplicating shared modules) into structured ASTs:

| Region | Syntax | Parser Behavior | Output Target |
|---|---|---|---|
| Imports & Props | `import Card from '...'`, `export let ...`, `$props()` | Relative DAG resolution with cycle checks + prop extraction | `__comp_<id>` factories + `setProp` / `__bindings` |
| Python Server Script | `<script lang="python">` / `context="server"` | Raw Python extraction up to `</script>`; safe JSON/JS literals extracted to reactive `state` | Merged `worker.py` + shared RPC client stubs |
| Client JS Script | `<script>` / `lang="js"` | Raw JavaScript extraction; top-level literal vars extracted to reactive `state` | Compiled per-component / root inside `app.js` |
| Optional Native Rust | `<script lang="rust">` | Raw Rust extraction (`extern "C" fn`) in `hybrid`/`rust` mode | Merged `libnative.so` / `native.dll` + `ctypes` |
| Explicit State | `<state>` / `$:` | Typed declarations (`count: i32 = 0`) & Svelte `$: derived = expr` | `const state = { ... }` + `__recompute_derived()` |
| Template, Slots & Directives | Markup, `<slot>`, `{expr}`, `on:click`, `{#if}`/`{:else if}`, `{#each item, idx}`, `bind:*` | Recursive element/slot/block AST + quote-aware `{}` scanner + `<!-- -->` comment skipping | Scoped DOM updates, slot fallbacks & async/await RPC |
| Styles | `<style ...>` | Multi-component `<style>` scoping (`[data-zv-<6hex>]`, `:global(...)`, `@media`) + Tailwind/UnoCSS directives | Unified Preflight + scoped custom + shared utility/attributify `<style>` inside `index.html` |
| Source Maps | `[build] source_maps = true` | Line-level Base64 VLQ Source Map v3 encoding (`SourceMapBuilder`) | `dist/app.js.map` + `//# sourceMappingURL=app.js.map` |

### Server Secret Isolation
`extract_script_state_variables` strictly filters top-level assignments through `normalize_safe_literal`:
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

Implemented in [`src/devserver/server.rs`](../src/devserver/server.rs):
- **Port Fallback:** Probes `port..port+9` cleanly using standard cross-platform `std::net::TcpListener`.
- **CPython Supervisor:** Spawns `python3 -u .zvelte/dev/worker.py` (falling back to configured `[python] executable` or `python`) communicating over unbuffered `stdin`/`stdout` JSON-RPC (`POST /api/rpc`).
- **Live Hot Reload:** When `hot_reload = true`, monitors file mtimes of `app.toml`, the entry `.zvelte`, and all transitively imported `.zvelte` components, rebuilds `.zvelte/dev/`, restarts `worker.py`, serves `/app.js.map`, increments `/__zvelte_version`, and injects a lightweight reload poller into dev responses (leaving `dist/index.html` clean).

---

## 📁 4. Current Scope Boundaries (See [ROADMAP.md](../ROADMAP.md))

- **Rich Async/Effect Directives (`v0.2.0`):** `{@html}`, `{#await}`, lifecycle hooks (`onMount`/`onDestroy`), statement-level `$: { ... }` / `$effect(...)`, and `transition:*` / `use:action` are next on the `v0.2.0` roadmap.
- **WebAssembly Backend (`renderer = "wasm"` / `context="wasm"`):** Parsed in config/AST enums for forward compatibility (`ROADMAP.md` `v0.2.0+`), not yet wired to a `wasm32` emitter. Use `renderer = "js"` (the default) for active builds.
- **Python Streaming RPC:** RPC requests return single JSON responses (`asyncio.run` supported for `async def`); token streaming via SSE/WebSocket is planned on `ROADMAP.md`.
