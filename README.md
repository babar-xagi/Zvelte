# Zvelte Pro

> **A Python Reactive Web Framework Powered by Deep-Optimized Rust.**  
> Author full-stack, fine-grained reactive web applications using Python server logic and Svelte-like frontend syntax in a single `.zvelte` component, backed by an ultra-fast, zero-dependency Rust (`edition = "2024"`, `std`-only) compiler & runtime engine.

[![Rust 1.85+ / Edition 2024](https://img.shields.io/badge/Engine-Rust%202024%20(std--only)-dea584.svg)](https://www.rust-lang.org/)
[![Python 3.10+](https://img.shields.io/badge/Language-Python%203.10+-blue.svg)](https://www.python.org/)
[![Tailwind CSS](https://img.shields.io/badge/Styling-Tailwind%20%2B%20UnoCSS-38bdf8.svg)](https://unocss.dev/)
[![License: MIT](https://img.shields.io/badge/License-MIT-green.svg)](LICENSE)
[![Release: v0.4.0](https://img.shields.io/badge/Release-v0.4.0-brightgreen.svg)](https://github.com/babar-xagi/Zvelte/releases/tag/v0.4.0)

---

## 🌟 Highlights

- 🐍 **Developed for Python:** Write Python backend functions, streaming AI generators (`yield`), database queries, and data processing directly inside your component (`<script lang="python">`).
- 🦀 **Powered by Deep-Optimized Rust (`v0.4.0`, Zero Crate Dependencies):** Written 100% in `std`-only Rust with word-chunked `FxHasher`, compile-time ASCII LUTs, zero-copy `&[u8]` parsing, zero-clone AST validation & CSS graph compilation, stack-allocated DOM identifiers (`StackVar`), and disk-first `wasm32` sysroot detection — **`1,203.6 KB`** (`release`, `opt-level = 3`, fat LTO) or **`931.1 KB`** (`release-small`, `opt-level = "z"`) stripped single binary!
- 🧠 **Rich WebAssembly Linear Memory, String/JSON Marshaling & WASI Preview 1 (`v0.4.0`):** `<script lang="rust" context="wasm">` emits shared linear memory (`memory`), bump allocator (`__zvelte_alloc` / `__zvelte_reset_heap` / `__zvelte_memcpy`), Section 11 static data segments, automatic UTF-8 `&str`/`String` & `Json` marshaling across `TextEncoder`/`TextDecoder`, and optional `wasi_snapshot_preview1` (`fd_write`, `clock_time_get`) host bindings (`764 B` compiled `app.wasm` in `3.62 ms`), plus `*const c_char` UTF-8 string support in native `ctypes` bindings.
- 📦 **Static Musl Cross-Platform Releases & `pip install zvelte` Packaging (`v0.4.0`):** Includes PEP 621 [`pyproject.toml`](pyproject.toml), Python launcher [`python/zvelte/`](python/zvelte/), zero-dependency PEP 427 wheel builder [`scripts/build_wheel.py`](scripts/build_wheel.py), static `musl` Cargo config [`.cargo/config.toml`](.cargo/config.toml), and automated multi-platform GitHub Actions CI & Release workflows (`.github/workflows/`).
- 🧭 **Client-Side Router & Multi-Page SSR/SSG (`v0.3.0`):** Built-in `<Router>`, `<Route path="...">`, `<Link to="...">`, `navigate()`, reactive `$route` & `$params`, dynamic `[slug]` / `:slug` / `[...rest]` / `*` route matching, History & Hash modes, SPA dev fallback, and build-time static HTML pre-rendering (`[build] ssr = true` + `[routing] prerender = [...]`) emitting SEO-ready `dist/<route>/index.html` with scoped `[data-zv-*]` styles and clean client hydration.
- 🔌 **Full Bidirectional WebSocket RPC (`ws://.../api/ws`, `v0.3.0`):** Pure-Rust RFC 6455 WebSocket server (FIPS 180-4 SHA-1 + Base64 handshake and binary frame codec) multiplexing JSON-RPC (`<fn>_ws(...)`) and live Python generator push streaming (`<fn>_ws_stream(...)`) with automatic HTTP/SSE fallback.
- 🗜️ **Full Token-Level JS/CSS/HTML Minifier (`[build] minify = true`, `v0.3.0`):** Real CSS minification (preserving `calc(...)` and strings), Dead-Code Elimination (DCE) on unused internal runtime helpers (`__safeUrl`, `__sanitizeHtml`, `__zvelte_transition`), safe collision-free mangling of compiler-internal DOM identifiers, and 1:1 ECMA-426 v3 source map line alignment (**25.9% smaller JS** & **13.8% smaller HTML/CSS** on `09-v030-router-ssr-ws`).
- 🔥 **Rich Svelte Directives, Lifecycles & Transitions:** Supports `{#await promise}...{:then res}...{:catch err}{/await}`, sanitized `{@html expr}`, `onMount`/`onDestroy`, `$effect` / statement `$: { ... }`, `use:action` (`update` + `destroy`), and built-in `transition:fade|fly|scale|slide`.
- 📡 **Python SSE Streaming (`POST /api/rpc/stream`):** Stream Python sync/async generator tokens chunk-by-chunk over Server-Sent Events directly into reactive UI state via `<fn>_stream(...)`.
- 🧩 **Zero-Dep `wasm32` Target (`<script context="wasm">`):** Compiles numeric, linear-memory `&str`/`String`/`Json`, and WASI (`wasi_log`, `wasi_clock_ms`) Rust functions directly to standalone `.wasm` via Zvelte's built-in bytecode emitter (or optional `rustc --target wasm32-unknown-unknown`) with automatic browser `WebAssembly` + WASI Preview 1 bindings.
- 🛡️ **XSS Hardening & Cache-Busting Assets:** Sanitizes `{@html}` payloads (`__sanitizeHtml`) and `href`/`src`/`action`/`formaction` URLs (`__safeUrl`), alongside optional `[build] asset_hashing = true` content-hashed `app.<8hex>.js` + `.js.map`.
- 🧩 **Multi-File Components, Props & `<slot />`:** Compose reusable `.zvelte` components (`import Panel from './components/Panel.zvelte'`), Svelte 3/4 `export let` and Svelte 5 `$props()`, two-way `<Card bind:count={parentVar} />` bindings, and default/named `<slot>` composition with fallback content.
- 🎯 **Component-Scoped CSS & Shared Utilities:** `<style>` rules are automatically isolated per component with deterministic `[data-zv-*]` attributes and `:global(...)` opt-out, while zero-dependency Tailwind CSS & UnoCSS utility/attributify styles remain shared across the component graph.
- 🗺️ **ECMA-426 v3 Source Maps (`[build] source_maps = true`):** Emits Base64 VLQ `dist/app.js.map` (`//# sourceMappingURL=...`) and dev endpoint `/app.js.map` mapping generated JS back to every imported `.zvelte` file.
- 🎨 **Full Built-In Tailwind CSS & UnoCSS (Zero Node.js):** Attributify Mode, Nested Variant Groups, `[unocss.shortcuts]`, preset-uno shorthands, `@apply` / `--at-apply:` / `@screen` / `theme()` — compiled purely in Rust with zero `npm` or `node_modules`.
- 🎯 **Svelte-Style Fine-Grained Reactivity:** Zero Virtual DOM overhead. Supports `$:` derived & effect blocks, client `<script>` state compilation, `on:event|preventDefault` / `onclick` / `click` handlers, `{#if}` / `{:else if}`, `{#each items as item, idx}`, and two-way bindings with hierarchical scope cleanup (`__clear_scope`).
- 🔥 **Live Hot Reload Dev Server:** Built-in HTTP & RFC 6455 WebSocket server (`zvelte dev`) with automatic port fallback, SPA/SSG route serving, transitive `hot_reload` file watching, `/api/rpc` + `/api/rpc/stream` SSE + `/api/ws` WebSocket + `/app.wasm` + `/app.js.map`, and supervised CPython worker restarts.
- 📁 **Deterministic Two-File Scaffold:** `zvelte new my-app` generates **strictly** `app.toml` and `app.zvelte`. Zero configuration noise, no `package.json`, no webpack, no `node_modules`.

---

## 🤖 Live Showcase: AI Chatbot in a Single Component

Build AI-native web apps with Python and Google Gemini / OpenAI inside a single `.zvelte` component — zero npm, zero pip dependencies required, and zero API key leakage:

```html
<!-- app.zvelte -->
<script lang="python">
import os, json, urllib.request

GEMINI_KEY = os.getenv("GEMINI_API_KEY", "")

def ask_ai(prompt):
    url = f"https://generativelanguage.googleapis.com/v1beta/models/gemini-2.5-flash:generateContent?key={GEMINI_KEY}"
    req = urllib.request.Request(
        url,
        data=json.dumps({"contents":[{"parts":[{"text": prompt}]}]}).encode("utf-8"),
        headers={"Content-Type": "application/json"}
    )
    with urllib.request.urlopen(req, timeout=15) as resp:
        return json.loads(resp.read().decode("utf-8"))["candidates"][0]["content"]["parts"][0]["text"]
</script>

<state>
user_prompt: string = ""
ai_reply: string = ""
is_loading: bool = false
</state>

<main>
    <input type="text" bind:value={user_prompt} placeholder="Ask Gemini anything..." />
    <button click={
        is_loading = true;
        const p = user_prompt;
        user_prompt = "";
        ask_ai(p).then(res => { ai_reply = res; is_loading = false; update(); });
    }>Send Prompt</button>

    {#if is_loading}
        <p>Thinking & streaming from Python server...</p>
    {/if}
    {#if ai_reply}
        <div class="bubble">{ai_reply}</div>
    {/if}
</main>
```

> 🛡️ **Zero API Key Leakage:** Server expressions like `GEMINI_KEY = os.getenv("GEMINI_API_KEY", "")` are executed exclusively inside the isolated CPython `worker.py` process and never emitted into browser `app.js`. Run it with `cd examples/04-ai-chatbot && zvelte dev`!

---

## 📚 Documentation & Guides

- 🏗️ **[Architecture & Internal Design](docs/ARCHITECTURE.md):** Deep-optimized Rust compiler pipeline, `FxHash`/zero-copy internals, scoped reactivity, and Python IPC runtime.
- 🚀 **[Getting Started Guide](docs/GETTING_STARTED.md):** Installing Rust + Python, building `zvelte`, scaffolding, dev server, and production builds.
- 🪟 **[Windows Setup Guide](docs/WINDOWS_SETUP.md):** Step-by-step PowerShell setup and CRLF/TCP compatibility.
- 📄 **[Component Format Reference](docs/COMPONENT_FORMAT.md):** `.zvelte` scripts, comments, `<state>`, `{#if}`, `{#each}`, `{#await}`, `{@html}`, `bind:value`, `use:*`, `transition:*`, and styles.
- ⚙️ **[Configuration Reference](docs/CONFIGURATION.md):** Complete `app.toml` reference.
- 🛠️ **[CLI Reference Manual](docs/CLI_REFERENCE.md):** `new`, `check`, `build`, `dev`, and `clean`.
- ⚡ **[Benchmarks](docs/BENCHMARKS.md)** & **[Deep-Optimized Rust vs. Zig Comparison (`v0.2.1`)](comparison.md):** Measured 4-way latency, pure-CPU throughput, binary size, peak RSS, and 31/31 byte-for-byte parity.
- 🗺️ **[Roadmap](ROADMAP.md)** & **[Changelog](CHANGELOG.md):** What's done (`v0.4.0`), what's remaining (`v1.0.0`), and release history.

---

## 💡 Code Examples

Browse working example applications in [`examples/`](examples/):

- ⚡ **[01-counter](examples/01-counter/):** Pure reactive client counter with increment, decrement, and reset.
- 📝 **[02-todo-app](examples/02-todo-app/):** Task manager with `{#each}` lists, `{#if}` banners, and `bind:value` form bindings.
- 🐍 **[03-python-api](examples/03-python-api/):** Python server functions (`datetime`, `math`, `platform`) invoked over JSON-RPC.
- 🤖 **[04-ai-chatbot](examples/04-ai-chatbot/):** Full AI chatbot supporting Google Gemini & OpenAI GPT-4o with zero pip dependencies.
- 🎨 **[05-tailwind-dashboard](examples/05-tailwind-dashboard/):** Responsive Tailwind CSS + dark mode dashboard with `@apply`, gradients, dynamic classes, and live Python analytics RPC.
- ⚡ **[06-unocss-showcase](examples/06-unocss-showcase/):** Full UnoCSS playground featuring Attributify Mode, nested variant groups, TOML `[unocss.shortcuts]`, `--at-apply:`, `@screen`, `theme()`, and Python RPC.
- 🧩 **[07-components-slots](examples/07-components-slots/):** Multi-file `.zvelte` imports, `export let` + `$props()`, two-way `bind:count`, default & named `<slot>`s with fallbacks, scoped CSS (`[data-zv-*]`, `:global(...)`), ECMA-426 v3 source maps, and Python RPC.
- 🔥 **[08-v020-showcase](examples/08-v020-showcase/):** `{#await}` blocks, `{@html}` + XSS URL hardening, `onMount`/`onDestroy`/`$effect`, `use:action`, `transition:fade`, Python generator SSE streaming, executable `app.wasm` (`wasm32`), and content-hashed `app.<8hex>.js` assets.
- 🧭 **[09-v030-router-ssr-ws](examples/09-v030-router-ssr-ws/):** Client-side `<Router>`/`<Route path="/posts/[slug]">`/`<Link>`/`navigate()`, 4 pre-rendered multi-page SSR/SSG routes (`dist/posts/rust-core/index.html`, etc.) with scoped `<PostBadge>` child component, bidirectional RFC 6455 WebSocket RPC & live streaming (`<fn>_ws` / `<fn>_ws_stream`), and full token-level JS/CSS/HTML minification with DCE & source maps.
- 🧠 **[10-v040-wasm-memory](examples/10-v040-wasm-memory/):** Shared WebAssembly linear memory (`__zvelte_alloc`, Section 11 static data), UTF-8 `&str`/`String` & `Json` marshaling (`count_vowels`, `to_uppercase_wasm`, `wrap_json_wasm`), WASI Preview 1 `fd_write` stdout capture (`wasi_log`), and Python RPC parity (`764 B` `app.wasm` built in `3.62 ms`).

---

## 🚀 Quick Start

### Installation

```bash
# 1. Clone the repository
git clone git@github.com:babar-xagi/Zvelte.git
cd Zvelte

# 2. Build deep-optimized release binary via Cargo (opt-level = 3, fat LTO, stripped)
cargo build --release
# (Or build the smaller 931.1 KB binary with opt-level = "z":)
# cargo build --profile release-small

# (Or package a pip-installable PEP 427 platform wheel:)
# python3 scripts/build_wheel.py --binary target/release/zvelte --out-dir dist/wheels

# 3. Copy or link to your PATH
cp target/release/zvelte ~/.local/bin/

# 4. Verify
zvelte --version
```

### Create Your First App

```bash
# 1. Create a project (strictly produces app.toml + app.zvelte)
zvelte new my-app
cd my-app

# 2. Start the local development server (with automatic port fallback & hot reload)
zvelte dev
# Open http://127.0.0.1:3000/

# 3. Compile for production
zvelte build
# Emits optimized dist/index.html, dist/app.js, dist/app.js.map, and dist/worker.py
```

---

## 📐 Component Anatomy (`app.zvelte`)

Declare Python server functions and client reactive state inside `<script>`, and bind them directly in your markup:

```html
<!-- app.zvelte -->
<script lang="python">
name = "Babar"
count = 0

def greeting(user):
    return f"Hello {user}! Greetings from Python server."

def calculate_square(n):
    return int(n) ** 2
</script>

<main>
    <h1>Hello {name}</h1>
    <p>{greeting(name)}</p>

    <div class="card">
        <button click={count++}>
            Clicked {count} times
        </button>
        <button click={count = 0}>
            Reset
        </button>
    </div>

    <div class="card">
        <p>Square of {count} is: <strong>{calculate_square(count)}</strong></p>
    </div>
</main>

<style>
main {
    font-family: system-ui, sans-serif;
    max-width: 36rem;
    margin: 4rem auto;
    text-align: center;
    padding: 2.5rem;
    background: #ffffff;
    border-radius: 12px;
}
</style>
```

---

## 🏗️ Architecture Diagram

```mermaid
flowchart TD
    subgraph Inputs["Source Files (Deterministic 2-File Layout)"]
        TOML["app.toml"]
        SFC["app.zvelte"]
    end

    subgraph Compiler["Zvelte Compiler Engine (Deep-Optimized Rust 2024 Std-Only Core)"]
        CFG["TOML Parser (toml_parser.rs)"]
        PARSER["Zero-Copy SFC Parser & Graph (parser.rs / components.rs)"]
        SEM["Zero-Clone Semantic Analyzer (analyzer.rs)"]
        STYLE["Scoped CSS + Tailwind + UnoCSS (components.rs / tailwind.rs / unocss.rs)"]
        SSR["Build-Time SSR & Multi-Page SSG (ssr.rs)"]
        WASM["WebAssembly Emitter (wasm_compiler.rs)"]
        PYGEN["Merged Python + SSE/WS Worker Gen (codegen.rs)"]
        JSGEN["Reactive DOM, Router, WS & Source Map Codegen (js_codegen.rs)"]
        MIN["Token-Level JS/CSS/HTML Minifier + DCE (minify.rs)"]
    end

    subgraph Runtime["Execution Backends"]
        PYWORKER["worker.py (CPython RPC, SSE & WS Stream)"]
        CLIENT["Browser Client (SSR Hydration + Router + WebAssembly + WS/SSE)"]
    end

    TOML --> CFG
    SFC --> PARSER
    PARSER --> SEM
    SEM --> STYLE
    SEM --> SSR
    SEM --> WASM
    STYLE --> JSGEN
    SSR --> MIN
    WASM --> JSGEN
    JSGEN --> MIN
    SEM --> PYGEN

    PYGEN --> PYWORKER
    MIN --> CLIENT
    CLIENT == "JSON-RPC, SSE & RFC 6455 WebSocket (/api/ws)" ==> PYWORKER
```

---

## 🧪 Testing

Run the full Rust compiler, router, SSR/SSG, WebSocket, minifier, live WASM 1.0 VM, PEP 427 wheel, Tailwind/UnoCSS, and live DevServer test suite (**50 tests**):

```bash
cargo test -- --test-threads=1
```

---

## 📄 License

This project is licensed under the [MIT License](LICENSE).
