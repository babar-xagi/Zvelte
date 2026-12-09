# 🗺️ Zvelte Technical Roadmap

> Official technical roadmap for **Zvelte** — a **Svelte-inspired Python reactive web framework powered by a deep-optimized, zero-dependency Rust (`edition = "2024"`) compiler & runtime engine**.
> Our goal: give Python developers the ergonomic reactive authoring experience of Svelte (`.zvelte` SFCs, `$:` derived state, scoped DOM updates, Tailwind & UnoCSS, native Python/WASM integration) with a single blazing-fast native binary.

---

## 🎯 Release Milestones

| Version | Milestone Scope | Status |
|---|---|---|
| **`v0.0.1`** | CLI (`new`, `check`, `build`, `dev`, `clean`), Deterministic 2-File Scaffold, TOML Loader, SFC Parser | **✅ Released** |
| **`v0.0.2`** | Conditional Rendering (`{#if}`/`{:else}`), Lists (`{#each}`), Two-Way Bindings (`bind:value`, `bind:checked`) | **✅ Released** |
| **`v0.0.3`** | Supervised CPython Server Worker (`worker.py`) & JSON-RPC Bridge (`POST /api/rpc`) | **✅ Released** |
| **`v0.0.4`** | Native C-ABI Shared Library (`cdylib`) Compilation, Python `ctypes` Linker & Dev Port Fallback | **✅ Released** |
| **`v0.0.5`** | Zero-Dependency Rust (`std`-only) Engine Evaluation & Python-First Scaffold | **✅ Released** |
| **`v0.0.6`** | Live Hot Reload File Watcher, Hierarchical Scoped Cleanup, Server Secret Isolation & Test Suite | **✅ Released** |
| **`v0.0.7`** | Built-In Zero-Node Tailwind CSS Engine, Variants, `@apply`, Gradients & Dynamic Classes | **✅ Released** |
| **`v0.0.8`** | Built-In Zero-Node UnoCSS Engine, Attributify Mode, Nested Variant Groups, Shortcuts & `--at-apply` | **✅ Released** |
| **`v0.0.9`** | Svelte-Parity Reactivity (`$:`, Client `<script>`, `on:event\|modifiers`, `{:else if}`, `{#each item, idx}`, Python `async def`, `await` RPC, `minify`) | **✅ Released** |
| **`v0.1.0`** | Component Imports (`import`), Props & `<slot />`, Component-Scoped CSS & Source Maps | **✅ Released** |
| **`v0.2.0`** | Deep-Optimized Zig (`0.17.1`) Evaluation + `{@html}`, `{#await}`, Lifecycle Hooks (`onMount`), `transition:*`, Python SSE Streaming & `wasm32` Target | **✅ Released** |
| **`v0.2.1`** | **Deep-Optimized Rust (`edition = "2024"`, `std`-only) Core Rewrite** (`FxHash`, Zero-Copy Parser, Zero-Clone Graph/CSS, Disk-First WASM, `opt-level = 3` + `release-small`) & Zig Removal | **✅ Released** |
| **`v0.3.0`** | **Client-Side Router (`<Router>`, `<Route>`, `<Link>`, `navigate()`, `[slug]`), Multi-Page SSR/SSG Pre-Rendering, RFC 6455 WebSocket RPC (`ws://`) & Full Token-Level JS/CSS Minifier (DCE + Mangling)** | **✅ Released** |
| **`v0.4.0`** | **Rich WebAssembly Linear-Memory Strings/JSON & WASI Preview 1, C-ABI String Marshaling, Static Musl Release CI/CD & `pip install zvelte` PEP 427 Wheel Packaging** | **✅ Released** |
| **`v1.0.0`** | Production Standalone Server (`zvelte start`), Multi-Worker Pool & LSP / VS Code Extension | **🎯 Next** |

---

## ✅ What We Have Done

### 1. 🦀 Deep-Optimized Zero-Dependency Rust Core Compiler & CLI (`v0.2.1`)
- [x] Full zero-dependency **Rust (`edition = "2024"`, `std`-only)** engine (`1,203.6 KB` `release` `opt-level = 3` fat-LTO stripped binary, plus `931.1 KB` `release-small` `opt-level = "z"` binary).
- [x] Deep systems optimizations ([`src/fast_hash.rs`](src/fast_hash.rs), [`src/source/parser.rs`](src/source/parser.rs), [`src/compiler/js_codegen.rs`](src/compiler/js_codegen.rs), [`src/compiler/unocss.rs`](src/compiler/unocss.rs), [`src/compiler/wasm_compiler.rs`](src/compiler/wasm_compiler.rs)): word-chunked `FxHasher`, compile-time ASCII LUTs, zero-heap `StackVar`, `&[u8]` zero-copy SFC parsing, zero-clone semantic/CSS passes, O(1) Tailwind/UnoCSS dispatch, hoisted per-component lookup maps, direct-write JS emission, and disk-first `rustc`/`wasm32` sysroot discovery (**50/50 passing tests** across all 10 examples).
- [x] CLI workflow: `zvelte new`, `check`, `build`, `dev`, `clean`, `--version`, `--help`.
- [x] Deterministic **Two-File Contract**: `zvelte new <app>` creates strictly `app.toml` and `app.zvelte` cleanly.
- [x] Custom `[build] output`, `[build] cache`, `[build] minify = true`, `[build] source_maps = true`, `[build] asset_hashing = true`, and `[python] executable` wiring.

### 2. 🧩 Multi-File Component Composition, Props, Slots, Scoped CSS & Source Maps (`v0.1.0`)
- [x] **Multi-File `.zvelte` Imports:** Transitive relative DAG resolution (`import Panel from './components/Panel.zvelte'`) with cycle & missing-file detection, merged Python/native RPC scripts, and live multi-file hot-reload watching.
- [x] **Component Props & Two-Way Bindings:** Svelte 3/4 `export let prop = default` / required `export let prop` and Svelte 5 `let { a = 1, b } = $props()`, reactive `setProp` updates, and loop-free two-way `<Card bind:count={parentVar} />`.
- [x] **Default & Named Slots:** `<slot />`, `<slot name="header">`, fallback child markup, and `slot="name"` distribution with scope cleanup (`__clear_scope` / `destroy()`) on unmount.
- [x] **Component-Scoped CSS:** Automatic `[data-zv-<6hex>]` scoping on `<style>` rules and DOM elements, `:global(...)` opt-out, `:root`/`html`/`body`/`*`/`@keyframes` global preservation, `@media` recursion, and shared utility CSS layers.
- [x] **ECMA-426 Base64 VLQ Source Maps:** Zero-dependency v3 JSON `dist/app.js.map`, `//# sourceMappingURL=app.js.map`, and dev endpoint `GET /app.js.map` across every `.zvelte` source in the graph.

### 3. ⚡ Svelte-Style Component Compiler & Fine-Grained DOM Reactivity
- [x] `.zvelte` parser supporting `<script>`, `<script lang="python">`, optional `<script lang="rust">`, `<state>`, `<style ...>`, and HTML comments (`<!-- ... -->`).
- [x] Client `<script>` reactive hoisting & automatic `state.` rewriting across functions and arrow helpers, avoiding shadowing bugs with local/parameter scope tracking.
- [x] `$: derived = expression` Svelte reactive computed declarations recalculated inside `update()` before subscribers fire.
- [x] Fine-grained virtual-DOM-free updates with hierarchical scope cleanup (`__clear_scope`) preventing subscriber memory leaks inside `{#if}`, `{:else if}`, `{:else}`, `{#each list as item, idx (key)}`, and mounted child component trees.
- [x] Standard Svelte & HTML event syntax (`click={...}`, `on:click={...}`, `onclick={...}`), bare function refs, arrow closures `(e) => ...`, and modifiers (`|preventDefault`, `|stopPropagation`, `|once`).
- [x] Full semantic validation covering mode rules, state/prop/component import checks (`UnknownComponent`), bindings, loops, events, AND template `{expr}` / dynamic attribute expressions.

### 4. 🐍 Python Server Runtime, Security & Optional Native C-ABI
- [x] Safe literal-only state hoisting so Python server secrets (`os.getenv(...)`, API keys) stay isolated inside CPython `worker.py` and never leak into browser `app.js`.
- [x] Supervised CPython child worker over line-buffered `stdin`/`stdout` JSON-RPC (`POST /api/rpc`), including automatic `asyncio.run(...)` support for Python `async def` coroutines.
- [x] Client RPC proxies (`async function`) automatically awaited cleanly when assigned inside event handlers (`summary = analyze(...)`), while preserving explicit `.then(...)` chains.
- [x] Live Hot Reload DevServer (`zvelte dev`) with automatic port probing (`port..port+9`), transitive multi-file mtime watcher, worker restart, `/app.js.map`, and `/__zvelte_version` browser refresh.
- [x] Optional `<script lang="rust">` native `cdylib` compilation via `rustc` linked automatically into Python `worker.py` via `ctypes`.

### 5. 🎨 Zero-Node Tailwind CSS + UnoCSS Engines
- [x] Full built-in Tailwind CSS engine (22 color families, `/0`–`/100` opacity, arbitrary `[...]` values, gradients, keyframes, `@apply`, responsive/dark/hover/group/peer variants).
- [x] Full built-in UnoCSS engine (boolean & grouped Attributify `[attr]` / `[attr~="val"]`, nested `variant:(...)` expansion across CSS and DOM `setAttribute`, TOML `[unocss.shortcuts]`, preset shorthands, `--at-apply:`, `@screen`, `theme()`, and `un-` / `p-6!`).
- [x] Zero CSS overhead when styling utilities are not used and not explicitly enabled.

### 6. 🔥 Rich Svelte Directives, XSS Hardening, Python SSE & `wasm32` (`v0.2.0`+)
- [x] **Async Control & Sanitized Raw HTML:** `{#await expr}...{:then v}...{:catch e}{/await}` (including shorthand `{#await expr then v}`) with stale-promise cancellation tokens, plus `{@html expr}` with automatic `__sanitizeHtml(...)` filtering.
- [x] **Lifecycle Hooks & Statement Effects:** `onMount(() => ...)` (with teardown return cleanup), `onDestroy(() => ...)`, `import { ... } from 'zvelte'`, and `$: { ... }` / `$effect(...)` scoped side effects.
- [x] **Element Actions & Built-In Transitions:** `use:action[={param}]` (`update` + `destroy` hooks) and `transition:fade` / `fly` / `scale` / `slide` (`in:*` / `out:*` / WAAPI + CSS fallback).
- [x] **XSS URL Guarding & Content Hashing:** Compile-time and runtime `__safeUrl` sanitization blocking `javascript:` / `vbscript:` / `data:text/html` on `href`/`src`/`action`/`formaction`, plus `[build] asset_hashing = true` emitting `app.<8hex>.js` + `.js.map`.
- [x] **Python Streaming RPC (SSE):** Chunk-flushed Server-Sent Events (`POST /api/rpc/stream`) streaming sync/async Python generators (`yield`) directly to client `<fn>_stream(...)` callbacks.
- [x] **`wasm32` Target:** `<script lang="rust" context="wasm">` and `renderer = "wasm"` compiled via Zvelte's built-in zero-dependency `.wasm` bytecode emitter ([`src/compiler/wasm_compiler.rs`](src/compiler/wasm_compiler.rs)) or optional `rustc --target wasm32-unknown-unknown` with `WebAssembly` JS bindings and `/app.wasm` dev serving.

### 7. 🧭 Client-Side Router, Multi-Page SSR/SSG, WebSocket RPC & Minifier (`v0.3.0`)
- [x] **Client-Side Router & SPA Fallback:** Built-in `<Router>`, `<Route path="...">`, `<Link to="...">`, `navigate()`, reactive `$route` & `$params`, dynamic `[slug]` / `:slug` / `[...rest]` / `*` routes, History & Hash modes (`[routing]`), route-key DOM caching, and automatic SPA history fallback in `DevServer`.
- [x] **Build-Time SSR & Multi-Page SSG Pre-Rendering ([`src/compiler/ssr.rs`](src/compiler/ssr.rs)):** Static HTML pre-rendering (`[build] ssr = true` + `[routing] prerender = [...]`) emitting SEO-ready `dist/<route>/index.html` with child components, props, slots, `[data-zv-*]` scoped CSS, XSS-sanitized `{@html}`, and clean client hydration.
- [x] **Full Bidirectional WebSocket RPC (`ws://.../api/ws`, [`src/devserver/ws.rs`](src/devserver/ws.rs)):** Zero-dependency RFC 6455 handshake & binary frame codec multiplexing JSON-RPC (`<fn>_ws`) and live Python generator streaming (`<fn>_ws_stream`) with HTTP/SSE fallback.
- [x] **Full Token-Level JS/CSS/HTML Minifier ([`src/compiler/minify.rs`](src/compiler/minify.rs)):** Real CSS minification (preserving `calc(...)` & strings), Dead-Code Elimination (DCE) on unused runtime helpers, collision-free mangling of compiler-internal DOM identifiers, and exact 1:1 ECMA-426 v3 source map line alignment.

### 8. 🧠 Rich WebAssembly Linear Memory, WASI Preview 1 & Cross-Platform Distribution (`v0.4.0`)
- [x] **Shared Linear Memory, String/JSON Marshaling & WASI Preview 1 ([`src/compiler/wasm_compiler.rs`](src/compiler/wasm_compiler.rs)):** Built-in `.wasm` emitter exports `memory` (1..256 pages), `__zvelte_alloc` (auto-growing bump allocator), `__zvelte_reset_heap`, `__zvelte_memcpy`, Section 11 static data segments, `&str`/`String`/`Json` fat-pointer ABI (`TextEncoder`/`TextDecoder`/`JSON`), and conditional `wasi_snapshot_preview1` (`fd_write`, `clock_time_get`) imports + browser WASI shim; native C-ABI `ctypes` supports UTF-8 `*const c_char` string marshaling.
- [x] **Static Musl Releases & `pip install zvelte` Packaging ([`pyproject.toml`](pyproject.toml), [`python/zvelte/`](python/zvelte/), [`scripts/build_wheel.py`](scripts/build_wheel.py), [`.cargo/config.toml`](.cargo/config.toml), [`.github/workflows/`](.github/workflows/release.yml)):** Zero-dependency PEP 427 platform wheel builder, static musl `+crt-static` target config, cross-platform CI, and 6-target GitHub Release + PyPI publishing workflow.

---

## 🔭 What Is Remaining (Roadmap to `v1.0.0`)

### Priority 1 — Production Server & Developer Tooling (`v1.0.0`)
- [ ] **Production Standalone Server (`zvelte start`):** Built-in production HTTP/WS server with gzip/brotli static caching and multi-worker Python pool.
- [ ] **LSP / VS Code Extension:** Syntax highlighting, diagnostics (`zvelte check`), and autocomplete for `.zvelte` files.
