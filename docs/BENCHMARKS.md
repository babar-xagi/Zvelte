# ⚡ Zvelte Performance & Benchmarks

> Empirical benchmark measurements of the **Zvelte `v0.1.0`** Rust compiler + Multi-File Component Graph, Scoped CSS, Source Maps, Svelte Reactivity, Tailwind CSS & UnoCSS engines (`opt-level = "z"`, LTO, stripped) across all 7 repository examples.

---

## 📊 Benchmark Summary (`v0.1.0` — Rust Core + Component Composition + Source Maps + Tailwind & UnoCSS)

Measured on **Linux x86_64** using **Python 3.14.4** and **`target/release/zvelte` (`770,880` bytes / `752.8 KB`)**:

| Project | `zvelte check` (20-run mean) | `zvelte build` (20-run mean) | `dist/index.html` | `dist/app.js` | `dist/app.js.map` |
|---|---|---|---|---|---|
| [`examples/01-counter`](../examples/01-counter/) | **5.52 ms** | **8.12 ms** | 2,158 B | 5,782 B | 3,159 B |
| [`examples/02-todo-app`](../examples/02-todo-app/) | **5.43 ms** | **8.38 ms** | 2,585 B | 10,601 B | 4,859 B |
| [`examples/03-python-api`](../examples/03-python-api/) *(`[build] minify = true`)* | **5.64 ms** | **9.28 ms** | 1,529 B | 10,069 B | 4,383 B |
| [`examples/04-ai-chatbot`](../examples/04-ai-chatbot/) | **7.21 ms** | **13.12 ms** | 3,737 B | 19,002 B | 11,735 B |
| [`examples/05-tailwind-dashboard`](../examples/05-tailwind-dashboard/) *(Tailwind utilities + `@apply`)* | **5.37 ms** | **10.03 ms** | 7,314 B | 17,640 B | 7,003 B |
| [`examples/06-unocss-showcase`](../examples/06-unocss-showcase/) *(UnoCSS Attributify + Shortcuts)* | **5.83 ms** | **11.19 ms** | 7,511 B | 22,329 B | 7,425 B |
| [`examples/07-components-slots`](../examples/07-components-slots/) *(4 `.zvelte` files + Props + Slots + Scoped CSS)* | **7.17 ms** | **11.63 ms** | 3,690 B | 28,835 B | 7,848 B |

> For historical Zig vs. Rust architecture benchmarks from the migration decision, see [`comparison.md`](../comparison.md).

---

## 🥊 Architecture Comparison: Fine-Grained Scoped DOM vs Virtual DOM

| Architectural Feature | Traditional Virtual DOM + PostCSS / Vite | Zvelte Rust + Component Graph + Tailwind / UnoCSS Engine |
|---|---|---|
| **Update Mechanism** | Traverses & diffs VDOM tree | Directly mutates bound DOM text cells & attributes + `$:` derived + `setProp` |
| **Tailwind / UnoCSS + Scoped CSS** | Node.js + npm + Vite/PostCSS (`100–500 ms+`) | Native zero-dep Rust single pass + `[data-zv-*]` scoping (`~8–13 ms` full build) |
| **Source Maps** | JS AST bundler plugins | Native ECMA-426 Base64 VLQ Source Map v3 JSON built in |
| **Memory Leak Prevention** | Garbage-collected tree diffing | Hierarchical scope disposal (`__clear_scope`) + component `destroy()` on unmount |
| **Server Execution** | Separate backend stack + bundler | Built-in CPython stdio JSON-RPC supervisor (`POST /api/rpc`, supports `async def`) |
| **Compiler Binary** | Node.js / V8 startup overhead | Standalone `752.8 KB` Rust binary (`~5–13 ms` check/build) |

---

## 🔬 Reproducing These Benchmarks

```bash
# Build size-optimized release binary
cargo build --release

# Inspect binary size
ls -lh target/release/zvelte

# Time check & build on multi-file components + Tailwind/UnoCSS examples
./target/release/zvelte check examples/07-components-slots
./target/release/zvelte build examples/07-components-slots
```
