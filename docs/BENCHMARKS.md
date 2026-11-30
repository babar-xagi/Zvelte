# ⚡ Zvelte Performance & Benchmarks

> Empirical benchmark measurements of the **Zvelte `v0.2.0`** Rust compiler + Multi-File Component Graph, Async/Transition/Lifecycle Runtime, Python SSE, WebAssembly (`wasm32`), Tailwind CSS & UnoCSS engines (`opt-level = "z"`, LTO, stripped) across all 8 repository examples.

---

## 📊 Benchmark Summary (`v0.2.0` — Rust Core + Svelte v0.2 Directives + Python SSE + `wasm32`)

Measured on **Linux x86_64** using **Python 3.14.4** and **`target/release/zvelte` (`845,688` bytes / `825.9 KB`)**:

| Project | `zvelte check` (20-run mean) | `zvelte build` (20-run mean) | `dist/index.html` | `dist/app*.js` | `dist/app*.js.map` | `dist/app.wasm` |
|---|---|---|---|---|---|---|
| [`examples/01-counter`](../examples/01-counter/) | **2.78 ms** | **4.38 ms** | 2,158 B | 9,847 B | 3,259 B | — |
| [`examples/02-todo-app`](../examples/02-todo-app/) | **3.18 ms** | **4.88 ms** | 2,585 B | 14,666 B | 4,959 B | — |
| [`examples/03-python-api`](../examples/03-python-api/) *(`[build] minify = true`)* | **2.91 ms** | **5.44 ms** | 1,529 B | 16,167 B | 4,545 B | — |
| [`examples/04-ai-chatbot`](../examples/04-ai-chatbot/) | **4.31 ms** | **8.26 ms** | 3,737 B | 25,847 B | 11,900 B | — |
| [`examples/05-tailwind-dashboard`](../examples/05-tailwind-dashboard/) *(Tailwind utilities + `@apply`)* | **3.00 ms** | **5.97 ms** | 7,314 B | 24,025 B | 7,158 B | — |
| [`examples/06-unocss-showcase`](../examples/06-unocss-showcase/) *(UnoCSS Attributify + Shortcuts)* | **3.02 ms** | **6.27 ms** | 7,511 B | 28,718 B | 7,580 B | — |
| [`examples/07-components-slots`](../examples/07-components-slots/) *(4 `.zvelte` files + Props + Slots + Scoped CSS)* | **3.76 ms** | **6.65 ms** | 3,690 B | 38,700 B | 8,102 B | — |
| [`examples/08-v020-showcase`](../examples/08-v020-showcase/) *(`{#await}` + `{@html}` + SSE + `wasm32` + Asset Hash)* | **3.10 ms** | **32.16 ms** | 3,473 B | 27,710 B | 6,950 B | 130 B |

> For historical Zig vs. Rust architecture benchmarks from the migration decision, see [`comparison.md`](../comparison.md).

---

## 🥊 Architecture Comparison: Fine-Grained Scoped DOM vs Virtual DOM

| Architectural Feature | Traditional Virtual DOM + PostCSS / Vite | Zvelte Rust + Svelte v0.2 + Python SSE + `wasm32` |
|---|---|---|
| **Update Mechanism** | Traverses & diffs VDOM tree | Directly mutates bound DOM text cells, attributes, `{#await}` blocks & `setProp` |
| **Tailwind / UnoCSS + Scoped CSS** | Node.js + npm + Vite/PostCSS (`100–500 ms+`) | Native zero-dep Rust single pass + `[data-zv-*]` scoping (`~4–8 ms` typical build) |
| **WebAssembly Compute** | Separate `wasm-pack` / bundler plugin chain | Built-in zero-dep Rust->WASM `.wasm` emitter + optional `rustc` `wasm32-unknown-unknown` |
| **Server Execution & AI Streaming** | Separate FastAPI/Node backend stack | CPython stdio JSON-RPC + chunk-flushed SSE streaming (`POST /api/rpc/stream`) |
| **Compiler Binary** | Node.js / V8 startup overhead | Standalone `825.9 KB` Rust binary (`~2.8–4.3 ms` `zvelte check`) |

---

## 🔬 Reproducing These Benchmarks

```bash
# Build size-optimized release binary
cargo build --release

# Inspect binary size
ls -lh target/release/zvelte

# Time check & build on v0.2.0 showcase (`#await`, `@html`, SSE & `wasm32`)
./target/release/zvelte check examples/08-v020-showcase
./target/release/zvelte build examples/08-v020-showcase
```
