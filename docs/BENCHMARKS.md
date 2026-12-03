# ⚡ Zvelte Performance & Benchmarks

> Empirical benchmark measurements of the **Zvelte `v0.2.0`** compilers — both the **Rust (`rustc 1.100.0`)** engine and the deep-optimized **Zig (`0.17.1`)** rewrite (`ReleaseFast` & `ReleaseSmall`) — across all 8 repository examples and 3 heavy synthetic stress workloads.
> Full architectural notes and standalone RSS measurements are documented in [`comparison.md`](../comparison.md).

---

## 📊 Benchmark Summary (`v0.2.0` — Rust vs. Zig Release Builds)

Measured on **`Linux 6.18.58.1-microsoft-standard-WSL2 x86_64`** with **`Python 3.14.4`**:
- 🦀 **Rust (`cargo build --release`):** `845,688` bytes (`825.9 KB`, `opt-level = "z"`, LTO, `codegen-units = 1`, stripped)
- ⚡ **Zig (`ReleaseFast` stripped):** `1,172,248` bytes (`1,144.8 KB`)
- ⚡ **Zig (`ReleaseSmall` stripped):** **`602,104` bytes (`588.0 KB`)** — **28.8% smaller** than stripped Rust

### Interleaved `check` (20 runs) & `build` (15 runs) Median Latencies

| Project | 🦀 Rust `check` | ⚡ Zig-Fast `check` | ⚡ Zig-Small `check` | 🦀 Rust `build` | ⚡ Zig-Fast `build` | ⚡ Zig-Small `build` | Output (`dist/`) |
|---|---|---|---|---|---|---|---|
| [`examples/01-counter`](../examples/01-counter/) | `2.379 ms` | **`1.316 ms`** | `1.426 ms` | `3.199 ms` | **`2.211 ms`** | `2.441 ms` | 3 files |
| [`examples/02-todo-app`](../examples/02-todo-app/) | `2.552 ms` | **`1.370 ms`** | `1.557 ms` | `3.837 ms` | **`2.573 ms`** | `2.832 ms` | 3 files |
| [`examples/03-python-api`](../examples/03-python-api/) *(`minify = true`)* | `2.563 ms` | **`1.390 ms`** | `1.509 ms` | `3.997 ms` | **`2.671 ms`** | `3.081 ms` | 4 files |
| [`examples/04-ai-chatbot`](../examples/04-ai-chatbot/) | `3.626 ms` | **`1.537 ms`** | `1.624 ms` | `6.697 ms` | **`3.077 ms`** | `3.831 ms` | 4 files |
| [`examples/05-tailwind-dashboard`](../examples/05-tailwind-dashboard/) *(Tailwind + `@apply`)* | `2.529 ms` | **`1.474 ms`** | `1.503 ms` | `4.417 ms` | **`2.931 ms`** | `3.349 ms` | 4 files |
| [`examples/06-unocss-showcase`](../examples/06-unocss-showcase/) *(UnoCSS Attributify + Shortcuts)* | `2.766 ms` | **`1.456 ms`** | `1.587 ms` | `5.493 ms` | **`3.387 ms`** | `3.838 ms` | 4 files |
| [`examples/07-components-slots`](../examples/07-components-slots/) *(4 `.zvelte` files + Props + Slots + Scoped CSS)* | `3.201 ms` | **`2.114 ms`** | `2.443 ms` | `5.583 ms` | **`4.000 ms`** | `4.705 ms` | 4 files |
| [`examples/08-v020-showcase`](../examples/08-v020-showcase/) *(`{#await}` + `{@html}` + SSE + `wasm32`)* | `2.850 ms` | **`1.468 ms`** | `1.605 ms` | `31.279 ms` | **`4.718 ms`** | `5.400 ms` | 5 files (130 B `.wasm`) |
| **8-Example Sum (Medians)** | **`22.466 ms`** | **`12.125 ms`** (**1.85x**) | `13.254 ms` (1.70x) | **`64.502 ms`** | **`25.568 ms`** (**2.52x**) | `29.477 ms` (2.19x) | **31/31 byte-identical** |

### Synthetic Stress & Peak RSS Benchmarks

| Workload / Metric | 🦀 Rust `--release` | ⚡ Zig `ReleaseFast` | ⚡ Zig `ReleaseSmall` |
|---|---|---|---|
| **CLI `--version` (40-run median / standalone RSS)** | `1.629 ms` / `2,568 KB` | **`0.725 ms`** / `1,040 KB` | `0.819 ms` / **`916 KB`** |
| **`heavy_160_states` (160 states + 60 derived + 160 bindings)** | `16.487 ms` / `4,468 KB` | **`4.740 ms`** (**3.48x**) / `3,664 KB` | `7.234 ms` / **`3,092 KB`** |
| **`heavy_24_comp_css_graph` (24 components + shortcuts + minify)** | `10.449 ms` / `3,736 KB` | **`9.462 ms`** (**1.10x**) / `3,600 KB` | `11.578 ms` / **`3,220 KB`** |
| **`heavy_30_wasm_fns` (30 Rust functions -> `.wasm` + JS bridge)** | `30.133 ms` / `34,776 KB` | `4.619 ms` (**6.52x**) / `1,872 KB` | **`4.592 ms`** (**6.56x**) / **`1,300 KB`** |

---

## 🥊 Architecture Comparison: Fine-Grained Scoped DOM vs Virtual DOM

| Architectural Feature | Traditional Virtual DOM + PostCSS / Vite | Zvelte Zig (`src/`) Engine (`v0.2.0`) |
|---|---|---|
| **Update Mechanism** | Traverses & diffs VDOM tree | Directly mutates bound DOM text cells, attributes, `{#await}` blocks & `setProp` |
| **Tailwind / UnoCSS + Scoped CSS** | Node.js + npm + Vite/PostCSS (`100–500 ms+`) | Native zero-dep single pass + `[data-zv-*]` scoping (`~2.2–4.0 ms` in Zig) |
| **WebAssembly Compute** | Separate `wasm-pack` / bundler plugin chain | Built-in zero-dep `.wasm` bytecode emitter (`~4.6 ms` / `1.3 MB` RSS in Zig) + optional `rustc` `wasm32` |
| **Server Execution & AI Streaming** | Separate FastAPI/Node backend stack | CPython stdio JSON-RPC + chunk-flushed SSE streaming (`POST /api/rpc/stream`) |
| **Compiler Binary** | Node.js / V8 startup overhead | Standalone `588.0 KB` (`ReleaseSmall`) or `1,144.8 KB` (`ReleaseFast`) Zig binary with **zero external dependencies** |

---

## 🔬 Reproducing These Benchmarks

```bash
# Build deep-optimized Zig ReleaseFast & ReleaseSmall stripped binaries
zig build -Doptimize=ReleaseFast -Dstrip=true --prefix zig-out-fast
zig build -Doptimize=ReleaseSmall -Dstrip=true --prefix zig-out-small

# Inspect binary sizes
ls -lh zig-out-fast/bin/zvelte zig-out-small/bin/zvelte

# Benchmark build latency and memory on v0.2.0 showcase (`#await`, `@html`, SSE & `wasm32`)
/usr/bin/time -v ./zig-out-fast/bin/zvelte build examples/08-v020-showcase
/usr/bin/time -v ./zig-out-small/bin/zvelte build examples/08-v020-showcase
```
