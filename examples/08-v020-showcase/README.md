# ⚡ Example 08: Zvelte `v0.2.0` (`{#await}`, `{@html}`, Lifecycle, Transitions, Python SSE & `wasm32`)

Comprehensive showcase of **Zvelte `v0.2.0`** directives, XSS security hardening, Python Server-Sent Events streaming, WebAssembly compilation, and content-hashed production assets.

## ✨ Features Demonstrated

- **`{#await}` Async Control Flow:** Reactive `{#await asyncTask}...{:then resolved}...{:catch err}{/await}` with stale-promise cancellation tokens.
- **`{@html}` & XSS URL Guarding:** `{@html unsafeSnippet}` sanitizes `<script>`, `<iframe>`, `on*=`, and `javascript:` payloads cleanly while preserving safe markup, and `href`/`src` URL attributes are stripped at both compile-time and runtime (`#blocked`).
- **Lifecycle Hooks & Statement Effects:** `onMount(...)` with teardown return, `onDestroy(...)`, and `$: { ... }` / `$effect(...)` reactive side effects.
- **Actions & Transitions:** `use:trackElement={fibN}` (`update` / `destroy`) and `transition:fade={{ duration: 200 }}`.
- **Python SSE Streaming (`POST /api/rpc/stream`):** Python generator `def stream_tokens(...)` yielding token chunks live to `stream_tokens_stream(...)`.
- **Zero-Dep `wasm32` Target:** `<script lang="rust" context="wasm">` compiled into real executable `app.wasm` (`fib_wasm`, `sum_loop`) instantiated directly via `WebAssembly`.
- **Content-Hashed Assets:** `[build] asset_hashing = true` outputs `app.<8hex>.js` + `app.<8hex>.js.map`.

## 🚀 Run

```bash
zvelte check examples/08-v020-showcase
zvelte build examples/08-v020-showcase
zvelte dev examples/08-v020-showcase
```
