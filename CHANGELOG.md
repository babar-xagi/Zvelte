# 📜 Changelog

All notable changes to the **Zvelte** framework will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

---

## [Unreleased]

## [0.8.0] - 2026-12-29

### ⚡ Zig frontend and Bun comparison

- Measure the optimized Zig compiler against Bun + Svelte on six apps in a [separate two-tool report](benchmark/bun/zig-vs-svelte/index.html) with build, memory, output size, DOM update and HMR measurements.
- Parse common Python scripts and bindings in Zig before starting CPython. Release temporary fallback expression trees after lowering. The [build comparison](benchmark/bun/ZIG_BUILDS.md) covers six apps and a 2,000-expression stress case.
- Compile Python UI scripts with the [Zig frontend](zigsrc/src/source/python.zig). The [AST adapter](zigsrc/src/source/pyast.c) uses the local CPython library for syntax. Building the Zig CLI now requires `python3-embed` through pkg-config.
- Share the browser behavior for nested dependency checks, grouped arithmetic updates, derived values and child components. Cache parsed imports and hot-replace compatible Python function bodies. Use `context="server"` for private Python code.
- Verified 26 Zig unit tests, 13 production and security checks, 12 examples and the shared frontend, HMR and incremental tests. On a 51-component edit the dev server reused 50 parses.
- Compare six apps before the native parser change in [75 charts](benchmark/bun/index.html). Rust had the lowest median build time for every app. Svelte had the lowest 1,000-row creation median. Zig and Rust reversed those rows in roughly 23 ms each. See [ranges and caveats](benchmark/bun/REPORT.md).

### ⚡ Rust CLI and PyPI wheel

- Compile repeated arithmetic elements into a shared loop and share prop setup for display-only children.
- Watch nested fields, constant indexes and conditional expressions. Reuse derived results when the compiler proves their inputs are unchanged.
- Replace compatible Python client function bodies while preserving state, focus and existing DOM nodes. Retain the worker when only client logic changes. Server edits, incompatible state, lifecycle hooks and unsupported components still use a full reload.

### 📊 Local measurements

- The 300-cell grid shipped 4,526 bytes of JavaScript, down from 35,540. The 50-child app went from 55,615 to 31,549 bytes.
- In the step-function test, the Rust checkout preserved the original button and counter in eight of eight edits. The save-to-DOM median was 23.21 ms. PyPI 0.7.0 took 148.27 ms and reloaded eight times in a separate run.
- The main run measured 179.15 µs per full-grid update, up from 164.20 µs. Svelte moved from 191.88 to 209.85 µs. [Ranges and limitations](benchmark/REPORT.md) matter when interpreting these changes.
- In a separate 12-round comparison, the checkout updated all cells in 148.35 µs versus 190.43 µs for the 0.7.0 wheel. It beat the wheel in 10 of 12 rounds. The ranges overlap.

## [0.7.0] - 2026-12-28

### 📊 Local performance

- The 300-cell grid generated 34.71 KiB of JavaScript, down from 80.91 KiB. An unrelated click read zero grid text nodes, down from 300.
- Median heading update time fell from 175.27 ms to 30.33 ms. All eight edits preserved the counter. A child text edit reused 50 of 51 parses.
- Full-grid updates moved from 147.97 to 164.20 µs. Both frameworks had slower fresh builds in the later run. See [timings, ranges and sample counts](benchmark/baseline/v070/summary.csv).

### 🐍 Python frontend compiler for Rust

- Compile reactive state, handlers, loops, list comprehensions, components, lifecycle callbacks and async calls to browser JavaScript. Try the [task list](examples/python-frontend/app.zvelte).
- Generate only referenced helpers and avoid materializing simple ranges and filtered counts. The default Rust starter now uses Python for its click handlers.
- **Migration** — Existing `lang="py"` scripts in components can now run publicly in the browser. Mark backend code with `context="server"`. See [supported syntax and limits](docs/PYTHON_FRONTEND.md).

### ⚡ Rust frontend updates

- Track scalar dependencies in text, attributes and child props. Share generated child lifecycle code and compact common DOM bindings.
- Cache unchanged component parses in the dev server. Patch compatible text and styles in client-only apps while keeping live DOM nodes. Script changes still reload the document.
- Compare the same Python and Svelte fixtures in the [interactive benchmark](benchmark/index.html), with previous Python results and separate JavaScript size charts.

## [0.6.0] - 2026-12-26

### 💬 Browser alerts

- Compile Python-style `def` handlers that only call `alert()` into browser JavaScript in Rust and Zig. [Example 12](examples/12-python-alert/app.zvelte) shows the syntax and scoped CSS.
- Use `context="server"` for server functions named or calling `alert`. Use `lang="py" context="client"` to catch unsupported browser code at build time.

### 🪟 Windows virtual environments

- Use `python` by default in new Windows projects and when the executable is omitted from `app.toml`. Existing projects can change `python3` to `python` in the [Windows setup guide](docs/WINDOWS_SETUP.md).

## [0.5.0] - 2026-12-26

### 🪟 Windows and Python packaging

- Accept both CRLF and LF in worker startup messages and replies. Keep the 1 MiB payload limit on both platforms.
- Exercise the installed Rust CLI from a wheel on Linux, macOS and Windows. Verify the release version and wheel metadata before publication.
- Separate PyPI wheel uploads from GitHub archives and checksums. The Zig build remains a separate source distribution in the repository.

[Runtime and compiler changes](https://github.com/babar-xagi/Zvelte/commit/fb4a512) · [Progress](ROADMAP.md) · [Full measurements](benchmark/REPORT.md)

### ⚡ Zig implementation and four-way verification

- Restore the independent [Zig compiler and CLI](zigsrc/README.md) with keyed DOM updates, hydration, component reloads and generated Python workers.
- Add a Linux production host using Zig, POSIX sockets and OpenSSL. It serves prebuilt assets and supports supervised workers, TLS, authentication, per-peer limits and serialized writes.
- Verify the same orders API on Rust and Zig. Both servers passed eight production and five security checks. All eleven examples ran in Chromium.
- Publish [four-way results](benchmark/four/RESULTS.md) and an [offline report](benchmark/zvelte-reflex-nextjs.html) with both HTTPS runs, browser and API measurements, raw timings and reproduction files.

### 🚀 Production backend

- Add native TLS, authenticated API keys, HTTPS browser sessions, per-IP request limits and per-message WebSocket checks.
- Add a [SQLite ledger](examples/11-orders-api/README.md) with five RPC methods, row ownership, version checks, audit entries and cascading deletes. The new `--serialize` option queues selected write calls across Python workers.

- Serve prebuilt apps with [`zvelte start`](docs/PRODUCTION.md), cached gzip assets, health checks and an explicit RPC allowlist.
- Run multiple supervised Python workers behind a Rust HTTP, streaming and WebSocket server. Bound request sizes, queue depth and execution time.
- Fall back to HTTP only when a WebSocket connection cannot be established. A failed response after sending no longer triggers an automatic repeat call.
- Build with `--no-default-features` to omit the new server dependencies.

### ⚡ Browser behavior

- Keyed lists keep matching DOM nodes through insertions and reordering. Unkeyed lists reuse positions. Removing a row runs its cleanup callbacks.
- Hydration attaches handlers to matching prerendered nodes, preserves early edits to bound inputs and removes unmatched leftovers. Prerendered deep links load their script from the site root.
- Simple text bindings share dependency checks. Unchanged text and dynamic attributes avoid redundant writes. Stable control-flow branches keep their child scopes.

### 🦀 Compiler and development server

- Share runtime helpers across child components, skip disabled source-map work and reuse output buffers in generation, minification and route rendering.
- Validate list keys in the row scope. Support nested calls in keys and unquoted identifier keys in JavaScript object literals.
- Emit WebAssembly bulk memory copy and forward string or JSON slices without allocating another copy.
- Wait for socket readiness on Linux, reuse buffered worker reads and signal development reloads with EventSource. Reloads still reset page state.

### 🧪 Verification and trade-offs

- Keep embedded runtime scripts on LF line endings across Git checkouts. The packaging test now checks the native wheel tag and expects the Windows executable name on Windows.
- Passed 53 Rust tests and checked all ten example apps in Chromium. Added coverage for keyed identity, cleanup, focus, binding updates and hydration with minification enabled and disabled.
- Recorded 82 paired metrics against official Svelte. Appending to 1,000 rows improved from 20.70 to 0.92 ms. The list app grew from 1.77 to 2.97 KiB compressed, and updating all 300 grid cells rose from 127.70 to 158.65 µs. See the [baseline and methodology](benchmark/METHOD.md).
- Updated the [user guide](docs/GETTING_STARTED.md) with a Python round trip, a reorderable list, static preview and deployment boundaries.

## [0.4.0] - 2026-12-09

### 🧠 Rich WebAssembly Linear-Memory Strings/JSON, WASI Preview 1, C-ABI Strings & Cross-Platform `pip` Distribution
- **Shared WASM Linear Memory, Bump Allocator & Static Data Segments ([wasm_compiler.rs](src/compiler/wasm_compiler.rs)):**
  - Extended Zvelte's zero-dependency WebAssembly binary emitter with **Section 5 (Memory: 1..256 pages)**, **Section 6 (Mutable `__heap_ptr` Global)**, **Section 11 (Active Data Segments at offset 64)**, and built-in exported runtime functions `__zvelte_alloc` (8-byte aligned bump allocator with automatic `memory.grow`), `__zvelte_reset_heap`, and `__zvelte_memcpy`.
  - Added linear-memory intrinsics (`mem_alloc`, `mem_reset_heap`, `mem_load_u8`, `mem_store_u8`, `mem_load_i32`, `mem_store_i32`, `mem_load_f64`, `mem_store_f64`, `mem_copy`, `mem_copy_str`, `mem_size`, `mem_grow`), byte/char literals (`b'a'`), `i64` bitwise/shift/extend opcodes, and fat-pointer helpers (`str_pack`, `str_ptr`, `str_len`, `str_lit_ptr`, `str_lit_len`).
  - Added ergonomic `&str`, `String`, and `Json` parameter/return ABI with slice method sugar (`s.len()`, `s.as_ptr()`, `s.byte_at(i)`), emitting automatic `TextEncoder` / `TextDecoder` / `JSON.stringify` / `JSON.parse` browser wrappers while keeping numeric exports zero-overhead.
- **WASI Preview 1 (`wasi_snapshot_preview1`) Support ([wasm_compiler.rs](src/compiler/wasm_compiler.rs)):**
  - Added `wasi_log`, `wasi_log_str`, and `wasi_clock_ms` emitting conditional **Section 2 (Import Section)** (`wasi_snapshot_preview1.fd_write`, `clock_time_get`) only when used (zero imports on pure modules).
  - Added a built-in zero-dependency browser `wasi_snapshot_preview1` shim (`fd_write` capturing to `window.__zvelte_wasi_stdout`, `clock_time_get`, `random_get`, `proc_exit`, `environ_*`, `args_*`) in `generate_wasm_js_bridge`.
- **Native Rust C-ABI String Marshaling ([native_compiler.rs](src/compiler/native_compiler.rs)):**
  - Extended `parse_exported_functions` (skipping commented signatures) and `generate_ctypes_bindings` with `ctypes.c_char_p` UTF-8 encode/decode marshaling for `*const c_char`, `*mut c_char`, `*const i8`, `*const u8`, `&str`, and `String`.
- **Static Musl Releases, GitHub Actions CI/CD & `pip install zvelte` Packaging ([pyproject.toml](pyproject.toml), [python/zvelte/](python/zvelte/cli.py), [scripts/build_wheel.py](scripts/build_wheel.py), [.cargo/config.toml](.cargo/config.toml), [.github/workflows/](.github/workflows/release.yml)):**
  - Added PEP 621 Python package (`zvelte` CLI console script + `python -m zvelte` + programmatic Python API) and zero-dependency stdlib PEP 427 binary platform `.whl` builder with SHA-256 `RECORD` verification.
  - Added static musl `+crt-static` target config (`x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl`), cross-platform artifact builder [`scripts/build_release_artifacts.sh`](scripts/build_release_artifacts.sh), cross-OS `ci.yml`, and automated 6-target GitHub Release + PyPI Trusted Publishing `release.yml`.
- **New Showcase Example & Live WASM 1.0 VM Test Suite ([examples/10-v040-wasm-memory](examples/10-v040-wasm-memory/), [tests/comprehensive_tests.rs](tests/comprehensive_tests.rs)):**
  - Added `examples/10-v040-wasm-memory` (`764 B` `app.wasm` built in `3.62 ms`).
  - Expanded test suite to **50 passing tests** (`2` unit + `48` integration tests), including a real WebAssembly 1.0 binary decoder & stack-machine VM executing generated `.wasm` bytecode live on linear memory pages plus an end-to-end PEP 427 `.whl` build + SHA-256 `RECORD` + `python3 -m zvelte --version` test.

---

## [0.3.0] - 2026-12-09

### 🧭 Client-Side Router, Multi-Page SSR/SSG Pre-Rendering, RFC 6455 WebSocket RPC & Token-Level Minification
- **Built-In Client-Side Router (`[routing]`, `<Router>`, `<Route>`, `<Link>`, `navigate()`, `$route`, `$params`) ([js_codegen.rs](src/compiler/js_codegen.rs), [analyzer.rs](src/semantic/analyzer.rs), [toml_parser.rs](src/config/toml_parser.rs)):**
  - Added conditional zero-overhead router runtime supporting `history` and `hash` modes, optional `base` path, static routes, dynamic `[slug]` / `:slug` segments, `[...rest]` catch-all params, and `*` wildcards with URL percent-decoding.
  - Added `<Link to="...">` (renders `<a href="...">` with unmodified left-click SPA interception calling `navigate()`), `<Route path="...">`, exclusive first-match `<Router>` switch with route-key caching (`__rtkey`) preventing DOM/focus thrashing on unrelated state updates, and reactive `$route` / `$params` bindings recognized across templates and scripts.
  - Added automatic SPA history fallback in `DevServer` when routing is detected (while preserving `404 Not Found` on non-routed apps).
- **Build-Time SSR & Multi-Page SSG HTML Pre-Rendering ([ssr.rs](src/compiler/ssr.rs), [codegen.rs](src/compiler/codegen.rs)):**
  - Added `[build] ssr = true` and `[routing] prerender = [...]` (plus `[ssr]` convenience alias) compiling SEO-ready static HTML directly into `<div id="app" data-zvelte-ssr="true">` and multi-page `dist/<route>/index.html` with root-relative `<script src="/...">` links.
  - Evaluates initial state, top-level client `<script>` expressions, derived values, props, default/named `<slot>`s, child components, `<Router>`/`<Route>`/`<Link>`, scoped `[data-zv-*]` CSS attributes, UnoCSS variant groups, `{#if}`, `{#each}`, `{#await}` pending markup, `bind:value`/`bind:checked`, and XSS-sanitized `{@html}` (`sanitize_html_ssr`), paired with seamless client hydration on `DOMContentLoaded`.
- **Full Bidirectional WebSocket RPC (`ws://.../api/ws`) ([ws.rs](src/devserver/ws.rs), [server.rs](src/devserver/server.rs), [js_codegen.rs](src/compiler/js_codegen.rs)):**
  - Implemented a pure-Rust, zero-dependency RFC 6455 WebSocket handshake (FIPS 180-4 SHA-1 + Base64 `Sec-WebSocket-Accept`) and full binary frame codec (7/16/64-bit lengths, client unmasking, Ping/Pong, Close).
  - Added threaded `GET /api/ws` session handling in `DevServer` multiplexing JSON-RPC (`id`) and live Python generator streaming (`stream: true`) over the shared supervised CPython worker.
  - Added browser client helpers `__zvelte_ws_rpc`, `__zvelte_ws_stream`, `<fn>_ws(...)`, and `<fn>_ws_stream(...args, onChunk)` with automatic fallback to HTTP `/api/rpc` and SSE `/api/rpc/stream`.
- **Full AST/Token-Level JS, CSS & HTML Minifier (`[build] minify = true`) ([minify.rs](src/compiler/minify.rs)):**
  - Added `minify_css` (strips `/* ... */` comments, collapses punctuation whitespace, removes trailing `;` before `}`, preserves strings and `calc(...)`), `minify_html`, and `minify_js_with_mappings`.
  - Performs Dead-Code Elimination (DCE) on unused internal runtime helpers (`__safeUrl`, `__sanitizeHtml`, `__zvelte_transition`), safe collision-free mangling of compiler-internal DOM identifiers (`el_0` → `_a`, etc.), and token-level compression preserving strings, template literals, regex literals, `//# sourceMappingURL=`, and exact 1:1 ECMA-426 v3 source map line alignment (**25.9% smaller JS** & **13.8% smaller HTML/CSS** on `09-v030-router-ssr-ws`).
- **Showcase Example & Test Suite ([examples/09-v030-router-ssr-ws](examples/09-v030-router-ssr-ws/), [tests/comprehensive_tests.rs](tests/comprehensive_tests.rs)):**
  - Added `examples/09-v030-router-ssr-ws` showcasing all 4 `v0.3.0` features together (4 pre-rendered SSG routes, child `<PostBadge>` component, dynamic `/posts/[slug]`, WS RPC & live WS streaming, and minified content-hashed assets).
  - Expanded Cargo test suite to **46 passing tests** (`2` unit + `44` integration tests) covering TOML routing, route matching, router codegen, SSR/SSG multi-page builds & XSS sanitization, live RFC 6455 WebSocket RPC/streaming + SSG/SPA DevServer serving, and minifier DCE/mangling/source-map alignment.

---

## [0.2.1] - 2026-12-09

### 🦀 Deep-Optimized Zero-Dependency Rust (`edition = "2024"`) Core & Zig Removal
- **Deep-Optimized Rust Rewrite Promoted to Root ([Cargo.toml](Cargo.toml), [src/fast_hash.rs](src/fast_hash.rs), [src/lib.rs](src/lib.rs)):** Rebuilt the full `v0.2.0` compiler and runtime in zero-dependency `std`-only Rust with Zig-era and Rust-specific systems optimizations, promoted it to the repository root, and removed all Zig source and build files (`build.zig`, `build.zig.zon`, `src/*.zig`).
- **Dual Optimized Release Profiles ([Cargo.toml](Cargo.toml)):** Added speed-focused `[profile.release]` (`opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true` → **`1,018.7 KB`**, **129 KB smaller** than Zig `ReleaseFast`) alongside size-focused `[profile.release-small]` (`opt-level = "z"` → **`818.3 KB`**).
- **Zero-Copy Parsing & Zero-Clone Pipeline ([parser.rs](src/source/parser.rs), [analyzer.rs](src/semantic/analyzer.rs), [components.rs](src/compiler/components.rs), [codegen.rs](src/compiler/codegen.rs), [args.rs](src/cli/args.rs)):**
  - Eliminated `Vec<char>` whole-file buffering and per-prefix allocations in `.zvelte` parsing in favor of `&[u8]` byte-slice scanning.
  - Replaced SipHash `HashMap`/`HashSet` across hot paths with word-chunked `FxHasher` (`FastMap`/`FastSet`), compile-time 256-entry ASCII lookup tables, and zero-heap `StackVar` (`[u8; 32]`) DOM identifiers.
  - Added zero-clone `validate_component`, `build_project_with_config`, single-`canonicalize` component graph loading, zero-clone `compile_all_styles_multi`, and generic zero-clone `SourceMapBuilder::build`.
- **O(1) CSS Engines, Disk-First WASM Discovery & Direct-Write JS Codegen ([tailwind.rs](src/compiler/tailwind.rs), [unocss.rs](src/compiler/unocss.rs), [wasm_compiler.rs](src/compiler/wasm_compiler.rs), [native_compiler.rs](src/compiler/native_compiler.rs), [js_codegen.rs](src/compiler/js_codegen.rs)):**
  - Switched Tailwind palette/spacing and UnoCSS attributify/variant lookups to O(1) match dispatch, `Cow<'_, str>` borrowed class tokens/escapes, stack-buffer shorthand resolution, and plain-CSS directive fast paths.
  - Made `resolve_rustc_cmd()` and `has_wasm32_target_sysroot()` disk-first (skipping slow `/mnt/` WSL 9P `PATH` entries and avoiding `rustc --version` / `--print target-libdir` subprocess spawns when no `wasm32` sysroot is installed).
  - Hoisted per-component state/RPC/client-function lookup tables once in `JsCodegen` (removing per-element `<script>` re-parsing and O(N) state scans), rewrote `format_expr_cow` and `rewrite_rpc_calls_with_await` on `&[u8]` slices with lazy allocation, and emitted hot-path DOM statements directly into pre-sized output buffers.
- **Verified Benchmarks & 100% Parity ([comparison.md](comparison.md), [docs/BENCHMARKS.md](docs/BENCHMARKS.md)):** Verified **31/31 emitted files 100% byte-for-byte identical** to Zig `0.17.1` across all 8 examples and **41/41 passing Cargo tests**. Achieved **3.12× faster** 8-example builds (`20.662 ms` vs. `64.502 ms`), **4.57× faster** 160-state builds (`3.611 ms` vs. `16.487 ms`), **1.32× faster** 24-component graph builds than Zig `ReleaseFast` (`5.840 ms` vs. `7.705 ms` with lower RSS), **10.5×–10.9× faster** WASM builds (**7.1×–7.6×** faster than live Zig with `rustc` on `PATH`), and **1.25×–1.56× faster pure compiler CPU throughput** than Zig `ReleaseFast` across every benchmark.

---

## [0.2.0] - 2026-12-03

### ⚡ Pure Zig (`0.17.1`) Deep-Optimized Rewrite + `{@html}`, `{#await}`, Lifecycle Hooks, `transition:*`, Python SSE & `wasm32`
- **Zero-Dependency Zig Core Migration (`build.zig`, `src/main.zig`, `src/root.zig`):** Rewrote the entire Zvelte `v0.2.0` compiler, AST/semantic pipeline, Tailwind CSS & UnoCSS engines, component graph bundler, `wasm32` bytecode emitter, JS/Python codegen, and DevServer in Zig (`0.17.1`, `std`-only), promoted Zig to the repository root, and removed the legacy Rust compiler implementation. Achieved **100% byte-for-byte parity across all 31 emitted files in all 8 examples**, `588.0 KB` stripped `ReleaseSmall` footprint (`28.8%` smaller than stripped legacy Rust), **2.52x** faster builds across all 8 examples, **3.48x** faster 160-state builds, **6.63x** faster `wasm32` showcase builds, and **64–96%** lower standalone peak RSS (see [comparison.md](comparison.md)).
- **Deep Compiler Optimizations (`wasm_compiler.zig`, `js_codegen.zig`, `components.zig`, `tailwind.zig`, `unocss.zig`):** Single-threaded page-backed `ArenaAllocator`, compile-time `std.StaticStringMap` LUTs, disk-first `wasm32` sysroot discovery skipping slow `/mnt/` WSL 9P `PATH` probes, hoisted component state/RPC/client lookup maps, lazy scoped locals, stack `bufPrint` JS emission, zero-copy string fast paths, and CSS directive fast paths.
- **Async Control Flow (`{#await}`) (`parser.zig`, `analyzer.zig`, `js_codegen.zig`):** Added full `{#await expr}...{:then val}...{:catch err}{/await}` and shorthand `{#await expr then val}{/await}` parsing, scoped semantic checking for `then`/`catch` bindings, stale-promise cancellation tokens, and recursive template child parsing across all block types.
- **Sanitized Raw HTML (`{@html}`) & XSS Hardening:** Added `{@html expr}` DOM rendering wrapped in runtime `__sanitizeHtml(...)` (stripping `<script>`, `<iframe>`, `<object>`, `<embed>`, inline `on*=` attributes, and dangerous protocols), plus compile-time and runtime `__safeUrl(...)` filtering on `href`, `src`, `action`, and `formaction` attributes (`#blocked`).
- **Lifecycle Hooks, Effects, Actions & Transitions:** Implemented `onMount` (with returned cleanup function execution), `onDestroy`, `$effect(...)`, statement-level `$: { ... }` effect blocks, element actions `use:action[={param}]` (`update` / `destroy`), and built-in `transition:fade|fly|scale|slide` (`in:*`, `out:*`) backed by WAAPI `el.animate(...)` and CSS fallbacks.
- **Python Generator SSE Streaming (`codegen.zig`, `server.zig`):** Added `POST /api/rpc/stream` (`text/event-stream`) flushing Python sync/async generator yields (`yield`) line-by-line from `worker.py`, plus client `<fn>_stream(...args, onChunk)` helpers automatically awaited inside DOM events.
- **WebAssembly (`wasm32`) Compiler (`wasm_compiler.zig`):** Added zero-dependency `.wasm` binary emission (supporting `i32`/`i64`/`f32`/`f64`, recursion, `while` loops, conditionals, casts, and intra-module calls) alongside optional `rustc --target wasm32-unknown-unknown` detection, emitting `dist/app.wasm`, browser `WebAssembly` JS wrappers, and `GET /app.wasm` in `DevServer`.
- **Content-Hashed Assets & Showcase Verification:** Added `[build] asset_hashing = true` emitting `app.<8hex>.js` + `.js.map` with automatic `<script src>` rewriting and stale asset cleanup, added [`examples/08-v020-showcase`](examples/08-v020-showcase/), and verified with **12/12 `zig build test` tests**, all 8 examples, Bun WebAssembly execution (`fib_wasm(10)=55`), and live DevServer SSE + multi-file hot-reload checks.

---

## [0.1.0] - 2026-11-28

### 🧩 Multi-File Components, Props, Slots, Scoped CSS & ECMA-426 v3 Source Maps
- **Multi-File `.zvelte` Component Graph (`components.rs`, `parser.rs`, `codegen.rs`):** Added relative `.zvelte` component imports (`import Panel from './components/Panel.zvelte';`) with DAG loading, diamond deduplication, circular import & missing component error detection, merged Python/Rust RPC workers, unified Tailwind/UnoCSS extraction across all components, semantic `UnknownComponent` checking (`analyzer.rs`), and transitive hot-reload watching (`server.rs`).
- **Component Props & Bidirectional Two-Way Bindings (`js_codegen.rs`):** Added Svelte 3/4 `export let prop = default;` / required `export let prop;` and Svelte 5 `let { a = 1, b } = $props();` parsing, reactive one-way `setProp(...)` subscriptions, and loop-safe two-way `<CounterCard bind:count={totalCount} />` bindings via `__syncing_props` / `__bindings`.
- **Default & Named `<slot />` Composition:** Implemented `<slot />`, `<slot name="...">`, fallback child rendering, and `slot="name"` distribution, paired with `__on_scope_cleanup` / `__clear_scope` child `destroy()` teardown on `{#if}` and `{#each}` unmounts.
- **Component-Scoped CSS (`[data-zv-<6hex>]`):** Deterministic FNV-1a attribute scoping on each component's `<style>` rules and DOM nodes, preserving `:root`/`html`/`body`/`*`/`@keyframes`, recursing into `@media`/`@supports`, and supporting `:global(...)` opt-out while keeping Tailwind/UnoCSS utility layers global and deduplicated; guarded UnoCSS attributify extractor against `<slot>` and PascalCase component props (`unocss.rs`).
- **ECMA-426 Base64 VLQ Source Maps (`[build] source_maps = true`):** Emits multi-file v3 JSON `dist/app.js.map` (`sources`, `sourcesContent`, `mappings`) + `//# sourceMappingURL=app.js.map` in `zvelte build`, removes stale maps when `source_maps = false`, and serves `GET /app.js.map` in `zvelte dev`.
- **New Showcase Example & Expanded Tests:** Added [`examples/07-components-slots`](examples/07-components-slots/) and expanded the test suite to **36 passing tests** (`2` library unit tests + `34` integration tests) plus live JS DOM & Python RPC execution checks.

---

## [0.0.9] - 2026-11-27

### ⚛️ Svelte-Parity Reactivity, 🐍 Async Python RPC & 🧹 Full Audit Hardening
- **Reactive `$:` Derived Declarations (`parser.rs`, `js_codegen.rs`):** Added parsing and automatic recomputation (`__recompute_derived()`) inside `update()` (with re-entrancy guard `__updating`) for `$: doubled = count * 2;`-style reactive statements.
- **Compiled Client `<script>` Reactivity:** Hoisted client `<script>` literal state declarations cleanly, rewritten non-shadowed state references inside helper functions/arrow functions to `state.*`, and auto-triggered `update()` after state-mutating helper execution.
- **Python `async def` Coroutine Execution & Direct Event `await` (`codegen.rs`, `js_codegen.rs`):** Added `asyncio.run(...)` detection (`inspect.iscoroutine(res)`) inside `worker.py` so Python `async def` functions execute cleanly over JSON-RPC, and automatically `await` unchained RPC calls inside DOM event handlers so assigned `state.*` holds the resolved value (not a pending `Promise`) while keeping `.then(...)` chains intact.
- **Standard Svelte Event Syntax & Modifiers:** Support `on:click`, `onclick`, and `click` (across `click`, `input`, `change`, `submit`, `keydown`, `keyup`, `focus`, `blur`, `mouseenter`, `mouseleave`), bare function callbacks (`on:click={increment}`), arrow closures (`onclick={() => ...}`), and modifiers (`|preventDefault`, `|stopPropagation`, `|once`).
- **Control Flow & Style Upgrades:** Added `{:else if ...}` branches, `{#each list as item, idx (key)}` comma index variable extraction (with scoped local protection so `item`/`idx` are never mis-prefixed with `state.`), `<style lang="css">` attribute handling + multiple `<style>` block merging, and complete HTML5 void elements.
- **Full Template Semantic Checks & Working `[build] minify` (`analyzer.rs`):** Extended semantic validation cleanly to `{expr}` dynamic text and attribute bindings (supporting backtick template interpolations and `(a, b) =>` arrow parameters), added `[python] version` TOML key parsing, and wired `[build] minify = true` in production builds.
- **Test Suite:** Expanded to **31 passing tests** (`2` library unit tests + `29` integration tests).

---

## [0.0.8] - 2026-11-25

### ⚡ Full Built-In Zero-Dependency UnoCSS Engine

#### ✨ Core Features
- **Pure Rust UnoCSS Compiler (`unocss.rs`):** Built-in zero-Node UnoCSS engine sharing core palette/variant primitives with `tailwind.rs` for single-pass CSS compilation (`PREFLIGHT_CSS` and `@keyframes` emitted once).
- **Attributify Mode:** Supports both valueless boolean utility attributes (`<header flex items-center pb-6 bg-slate-900/80>`) -> `[attr]` CSS selectors and grouped attributes (`bg="slate-950/60 hover:slate-900"`, `p="x-6 y-8"`, `border="~ slate-800 rounded-xl"`, `hover="bg-sky-500 text-white"`) -> `[attr~="val"]` selectors while guarding standard HTML, `aria-*`, `data-*`, SVG presentation, and `<input size>` attributes.
- **Variant Group Expansion (`variant:(a b c)`):** Expands single and nested variant groups (`dark:(bg-slate-900/90 hover:(border-sky-500/60 scale-105))`) across BOTH compiled CSS rules AND runtime JS `setAttribute` DOM generation (including dynamic ternaries/template expressions), while leaving arbitrary CSS parens (`bg-[rgb(1,2,3)]`, `w-[calc(100%-2rem)]`) untouched.
- **TOML Shortcuts (`[unocss.shortcuts]`):** Supports composable and recursive shortcuts with cycle detection (`pill`, `uno-card`, `uno-btn`, `uno-btn-primary`) configured in `app.toml`, emitted before utility layers so explicit overrides always win.
- **Preset-Uno Shorthands & Variants:** Adds `flex-center`, `inline-flex-center`, `flex-col-center`, `flex-between`, `flex-around`, `grid-center`, `pa-*`, `c-*`, `op-*`, `fw-*`, `lh-*`, `ws-*`, `ta-*`, `fs-*`, `cur-*`, `of-*`, `pos-*`, `rd*`, `b*`/`bx*`/`by*`/`bt*`/`br*`/`bb*`/`bl*`, `ma`/`mxa`/`mya`, `un-` prefix, trailing `!` important modifier (`p-6!`), `lt-sm`..`lt-2xl`, `hocus:`, `children:`, `all:`, and `not-*` variants.
- **CSS Directives & Functions:** Expands `--at-apply:`, `@apply`, `@screen sm..2xl` / `@screen lt-*`, `@unocss;`, `@unocss preflights;`, `@import "unocss";`, and `theme('colors.sky.400')` / `theme('spacing.6')` inside `<style>`, plus optional `mode = "cli"` external `unocss` binary support.
- **Parser Slashed Attribute Fix (`parser.rs`):** Preserves slashes `/` inside valueless attributify attribute names such as `bg-slate-900/80` and `w-1/2` while cleanly stopping at self-closing `/>`.
- **New Showcase Example:** Added [`examples/06-unocss-showcase`](examples/06-unocss-showcase/) featuring Attributify Mode, nested variant groups, shortcuts, `--at-apply:`, `@screen`, `theme()`, and Python JSON-RPC telemetry.

#### 🧪 Test Suite
- Expanded test suite to **29 passing tests** (`cargo test`: 2 lib unit tests + 27 integration tests), adding verification for `[unocss]` / `[unocss.shortcuts]` TOML parsing, nested variant groups + arbitrary parens safety, attributify boolean/grouped selectors, shortcut layering order, JS DOM expansion, HTML/SVG attribute guards, and all 6 repository examples.

---

## [0.0.7] - 2026-11-25

### 🎨 Full Built-In Zero-Dependency Tailwind CSS Engine

#### ✨ Core Features
- **Pure Rust Tailwind CSS Compiler (`tailwind.rs`):** Built-in utility CSS compiler requiring zero Node.js, zero npm, and zero `node_modules` (sub-4ms full component + 98-utility dashboard compilation).
- **Complete Tailwind Color Palette & Opacity:** All 22 standard Tailwind color families (`50`–`950`), `black`/`white`/`transparent`/`current`, `/0`–`/100` opacity modifiers (`bg-sky-500/80`), arbitrary hex/rgb colors (`bg-[#1e293b]/80`), and CSS gradients (`bg-gradient-to-to-*`, `from-*`, `via-*`, `to-*`).
- **Full Utility Coverage & Variants:** Layout, flexbox, grid, spacing (with negatives & `ps`/`pe`/`ms`/`me`), sizing (fractions & `size-*`), typography (`line-clamp-*`, tracking, leading), borders/rounded/rings, shadows, backdrop blur, transitions, `@keyframes` animations (`animate-spin/ping/pulse/bounce`), important (`!`), and arbitrary properties (`[mask-type:alpha]`).
- **Stackable Modifiers:** Responsive breakpoints (`sm:`..`2xl:`, `max-*:`), `dark:` (`media` & `.dark` class modes), pseudo-classes (`hover:`, `focus:`, `focus-visible:`, `disabled:`, `first:`, `odd:`, etc.), `group-*` / `peer-*`, and pseudo-elements (`before:`, `after:`, `placeholder:`, `selection:`).
- **`@apply` & Directives Support:** Expands `@apply ...;` rules inside `<style>` alongside `@tailwind base/components/utilities` and `@import "tailwindcss"`.
- **Dynamic Class Expression Scanning:** Extracts utilities from ternary `class={cond ? "..." : "..."}` and backtick template expressions `` class={`... ${cond ? '...' : '...'}`} `` cleanly (`format_expr` now recursively formats `${...}` inside template literals).
- **Zero-Overhead Auto Preflight & `[tailwind]` Config:** Configured via `[tailwind]` / `[style]` in `app.toml` (`enabled`, `preflight`, `dark_mode`, `mode = "auto" | "builtin" | "cli" | "off"`), automatically skipping Preflight overhead when no Tailwind classes are used unless `[tailwind]` is declared explicitly.
- **New Showcase Example:** Added [`examples/05-tailwind-dashboard`](examples/05-tailwind-dashboard/) demonstrating theme toggling, responsive cards, gradients, `@apply`, and Python RPC.

#### 🧪 Test Suite
- Expanded integration & unit test suite to **26 passing tests** (`cargo test`: 2 lib unit tests + 24 integration tests), verifying Tailwind utilities, stacked variants, gradients, `@apply`, backtick dynamic classes, zero-overhead mode, and all 5 example apps.

---

## [0.0.6] - 2026-11-25

### 🛡️ Security Hardening, Live Hot Reload, Parser Fixes & Comprehensive Test Suite

#### 🐛 Bug Fixes
- **Eliminated Server Expression Leakage & Browser Crash in `04-ai-chatbot`:** Fixed `extract_script_state_variables` in `parser.rs` so only safe JSON/JS-compatible literal values (numbers, booleans, `null`/`None`, quoted strings, literal arrays/dicts) are auto-extracted into client `state`. Non-literal server expressions such as `GEMINI_KEY = os.getenv(...)` stay strictly on the Python server and no longer leak or throw `ReferenceError` in `app.js`.
- **HTML Comment Support:** Added `skip_html_comment` across root, element, `{#if}`, and `{#each}` parsing loops so `<!-- ... -->` comments parse cleanly without `MismatchedTag` or `UnexpectedEOF`.
- **String Literal Preservation & Escaping in JS Codegen:**
  - Updated `JsCodegen::format_expr` to skip quoted string literals (`"..."`, `'...'`, `` `...` ``) verbatim instead of rewriting identifiers inside strings as `state.<ident>`.
  - Added full `\r` (`\r\n` CRLF) and attribute escaping in generated JS strings and HTML `<title>`, preventing Windows line-ending syntax errors.
  - Quoted brace-expression scanner (`read_braced_expression`) now ignores braces inside strings (e.g., `click={msg = "a } b"}`).
- **TOML Quoted `#` Handling:** Updated `toml_parser.rs` so `#` characters inside single- or double-quoted TOML values are preserved rather than stripped as comments, and added `[build] out_dir` alias support.
- **Scoped `{#if}` / `{#each}` Subscriber Cleanup:** Replaced unbounded subscriber growth with hierarchical scoped tracking (`subscribe`, `__clear_scope`) and snapshot iteration in `update()`, preventing stale DOM callbacks on re-render.

#### ✨ Implemented Claims & Improvements
- **Live Hot Reload File Watcher (`zvelte dev`):** `server.rs` now monitors `app.toml` and the entry `.zvelte` file for modification changes when `hot_reload = true`, recompiling `.zvelte/dev`, restarting the supervised Python worker, exposing `GET /__zvelte_version`, and auto-refreshing connected browsers.
- **Wired `[build] output` & `[python] executable`:** `zvelte build` and `zvelte clean` respect `[build] output` and `[build] cache`, and `DevServer` respects `[python] executable`.
- **HTTP Request Hardening:** Added loop-until-headers-complete reading, case-insensitive `Content-Length` parsing, and blocking client stream reset in `DevServer`.
- **Documentation Sync:** Updated `README.md`, `ROADMAP.md`, all `docs/*.md` files, and `examples/01..03` to match the Rust + Python v0.0.6 architecture.

#### 🧪 Test Suite
- Added comprehensive integration & unit tests in historical `tests/comprehensive_tests.rs` plus library unit tests in `src/lib.rs`, covering TOML, parser, semantic checks, JS/Python codegen, CRLF, string preservation, native C-ABI, scaffold contract, CLI workflow, live DevServer HTTP + Python RPC, and live Hot Reload.

---

## [0.0.5] - 2026-11-23

### 🦀 Migration to Zero-Dependency Rust Core Engine & Python-First Developer Experience

#### ✨ Core Features
- **Full Rust Rewrite (`std`-only):** Replaced the Zig compiler implementation with a pure Rust (`edition = "2024"`) compiler, parser, semantic analyzer, JS/Python code generator, and cross-platform HTTP dev server compiled cleanly under ~500 KB (`opt-level = "z"`, LTO, stripped).
- **Python-First Scaffolding:** `zvelte new <app>` defaults to `mode = "python"` generating pure Python server logic + Svelte reactive markup, while still supporting optional native Rust C-ABI acceleration (`<script lang="rust">`) in `hybrid`/`rust` modes.
- **Dual Binary Targets:** Emits both `zvelte` and `zvelte-rs`.
- **Benchmark Suite Comparison:** Recorded Zig vs. Rust empirical metrics in [comparison.md](comparison.md).

---

## [0.0.4] - 2026-11-23

### ⚡ Native C-ABI Shared Library Compilation & Python `ctypes` Linker (Phase 9)
- Added native C-ABI compilation (`libnative.so` / `libnative.dylib` / `native.dll`), automated `ctypes` bindings in `worker.py`, Svelte-style optional script attributes, automatic top-level state inference, clean SIGINT handling, cross-platform sockets, and automatic dev port fallback.

## [0.0.3] - 2026-11-22

### ⚡ Python Server Worker Process Integration & JSON-RPC Bridge (Phase 10)
- Added embedded CPython worker supervisor (`worker.py`), line-buffered stdio JSON-RPC bridge, `POST /api/rpc`, client async proxies, and Promise-aware DOM text binding.

## [0.0.2] - 2026-11-22

### ⚡ Template Language Essentials & Advanced Reactivity (Phase 8)
- Added conditional blocks (`{#if}`/`{:else}`), list blocks (`{#each}`), and two-way form bindings (`bind:value`, `bind:checked`).

## [0.0.1] - 2026-11-21

### 🚀 Initial Framework Release
- Deterministic two-file scaffolding (`app.toml` + `app.zvelte`), `.zvelte` parser, TOML parser, semantic analyzer, fine-grained JS codegen, dev server, and `check`/`build`/`clean` CLI.
