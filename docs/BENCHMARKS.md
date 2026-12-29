# 📊 Zvelte benchmarks

For optimized Zig Zvelte vs Bun + Svelte see the [two-tool charts](../benchmark/bun/zig-vs-svelte/index.html), [results](../benchmark/bun/zig-vs-svelte/REPORT.md) and [method](../benchmark/bun/zig-vs-svelte/README.md).

For the latest Zig compiler changes, see the [before and after charts](../benchmark/bun/zig-builds.html) and [timing ranges](../benchmark/bun/ZIG_BUILDS.md).

For the earlier Python UI comparison, see [Rust and Zig Zvelte vs Bun + Svelte](../benchmark/bun/REPORT.md) and [interactive charts](../benchmark/bun/index.html).

For the server comparison, see [Rust Zvelte vs Zig Zvelte vs Reflex vs Next.js](../benchmark/four/RESULTS.md) and the [offline charts](../benchmark/zvelte-reflex-nextjs.html).

See the [current Rust Zvelte vs Svelte measurements](../benchmark/REPORT.md), [charts](../benchmark/index.html) and [reproduction steps](../benchmark/README.md). The results below are archived compiler comparisons for version 0.2.1.

> Empirical benchmark measurements of **Zvelte `v0.2.1`** — the deep-optimized zero-dependency **Rust (`edition = "2024"`, `rustc 1.100.1`)** core (`release` `opt-level = 3` & `release-small` `opt-level = "z"`) compared head-to-head against the previous **Zig (`0.17.1`, `v0.2.0`)** core and legacy Rust (`f9565c6`) across all 8 repository examples and 3 heavy synthetic stress workloads.
> Full architectural notes, charts, and pure-CPU breakdowns are documented in [`comparison.md`](../comparison.md).

---

## 📊 Benchmark Summary (`v0.2.1` — Deep-Optimized Rust vs. Zig)

Measured on **`Linux 6.18.58.1-microsoft-standard-WSL2 x86_64`** with **`rustc 1.100.1`**, **`zig 0.17.1`**, and **`Python 3.15.2`**:
- 🦀 **Rust Fast (`cargo build --release`):** **`1,043,144` bytes (`1,018.7 KB`)** — `opt-level = 3`, fat LTO, `codegen-units = 1`, `panic = "abort"`, stripped (**11.0% smaller** than Zig `ReleaseFast`)
- 🦀 **Rust Small (`cargo build --profile release-small`):** **`837,912` bytes (`818.3 KB`)** — `opt-level = "z"`, fat LTO, stripped
- ⚡ **Zig (`ReleaseFast` stripped, `v0.2.0`):** `1,172,248` bytes (`1,144.8 KB`)
- ⚡ **Zig (`ReleaseSmall` stripped, `v0.2.0`):** `602,104` bytes (`588.0 KB`)

### Interleaved `check` (20 runs) & `build` (15 runs) Median Latencies

| Project | 🦀 Rust Fast `check` | ⚡ Zig-Fast `check` | 🦀 Rust Fast `build` | 🦀 Rust Small `build` | ⚡ Zig-Fast `build` | 🦀 Legacy Rust `build` | Output (`dist/`) |
|---|---|---|---|---|---|---|---|
| [`examples/01-counter`](../examples/01-counter/) | `1.638 ms` | **`1.098 ms`** | `2.153 ms` | `2.211 ms` | **`1.900 ms`** | `3.199 ms` | 3 files |
| [`examples/02-todo-app`](../examples/02-todo-app/) | `1.683 ms` | **`1.154 ms`** | `2.311 ms` | `2.424 ms` | **`2.006 ms`** | `3.837 ms` | 3 files |
| [`examples/03-python-api`](../examples/03-python-api/) *(`minify = true`)* | `1.709 ms` | **`1.149 ms`** | `2.451 ms` | `2.625 ms` | **`2.159 ms`** | `3.997 ms` | 4 files |
| [`examples/04-ai-chatbot`](../examples/04-ai-chatbot/) | `1.772 ms` | **`1.212 ms`** | `2.509 ms` | `2.673 ms` | **`2.296 ms`** | `6.697 ms` | 4 files |
| [`examples/05-tailwind-dashboard`](../examples/05-tailwind-dashboard/) *(Tailwind + `@apply`)* | `1.739 ms` | **`1.183 ms`** | `2.580 ms` | `2.857 ms` | **`2.317 ms`** | `4.417 ms` | 4 files |
| [`examples/06-unocss-showcase`](../examples/06-unocss-showcase/) *(UnoCSS Attributify + Shortcuts)* | `1.753 ms` | **`1.207 ms`** | `2.660 ms` | `3.024 ms` | **`2.423 ms`** | `5.493 ms` | 4 files |
| [`examples/07-components-slots`](../examples/07-components-slots/) *(4 `.zvelte` files + Props + Slots + Scoped CSS)* | `2.231 ms` | **`1.856 ms`** | **`3.020 ms`** | `3.188 ms` | `3.080 ms` | `5.583 ms` | 4 files |
| [`examples/08-v020-showcase`](../examples/08-v020-showcase/) *(`{#await}` + `{@html}` + SSE + `wasm32`)* | `1.723 ms` | **`1.199 ms`** | **`2.978 ms`** | `3.064 ms` | `21.105 ms`* | `31.279 ms` | 5 files (130 B `.wasm`) |
| **8-Example Sum (Wall-Clock Medians)** | `14.248 ms` | **`10.058 ms`** | **`20.662 ms`** (**3.12×** vs Legacy) | `22.066 ms` | `37.286 ms`* | `64.502 ms` | **31/31 byte-identical** |

### Synthetic Stress & Standalone Peak RSS Benchmarks

| Workload / Metric | 🦀 Rust Fast (`v0.2.1`) | 🦀 Rust Small (`v0.2.1`) | ⚡ Zig `ReleaseFast` | ⚡ Zig `ReleaseSmall` | 🦀 Legacy Rust (`f9565c6`) |
|---|---|---|---|---|---|
| **CLI `--version` (40-run median / RSS)** | `1.335 ms` / `2,496 KB` | `1.371 ms` / `2,576 KB` | **`0.691 ms`** / `1,040 KB` | `0.756 ms` / **`916 KB`** | `1.629 ms` / `2,568 KB` |
| **`heavy_160_states` (160 states + 60 derived + 160 events)** | `3.611 ms` *(min **3.246**)* / `4,032 KB` | `4.256 ms` / `3,736 KB` | **`3.531 ms`** / `3,664 KB` | `6.042 ms` / **`3,092 KB`** | `16.487 ms` / `4,468 KB` |
| **`heavy_24_comp_css_graph` (24 components + shortcuts + minify)** | **`5.840 ms`** (**1.32×** vs Zig) / `3,736 KB` | `6.534 ms` / `3,592 KB` | `7.705 ms` / `3,792 KB` | `9.522 ms` / **`3,220 KB`** | `10.449 ms` / `3,736 KB` |
| **`heavy_30_wasm_fns` (30 Rust functions → `.wasm` + JS bridge)** | **`2.754 ms`** (**10.94×** vs Legacy) / `3,128 KB` | `2.862 ms` / **`2,840 KB`** | `20.908 ms`* / `30,140 KB`* | `21.319 ms`* / `30,136 KB`* | `30.133 ms` / `34,776 KB` |

*\*Note:* Because Linux Rust dynamically links glibc (`+0.64 ms` cold `ld.so` startup vs. Zig's static binary), subtracting `--version` startup shows **Rust `v0.2.1` pure compile CPU is 1.25×–1.56× faster than Zig `ReleaseFast`** on every benchmark (e.g., `2.28 ms` vs `2.84 ms` on `heavy_160_states`, `4.51 ms` vs `7.01 ms` on `heavy_24_comp_css_graph`, and `8.34 ms` vs `11.34 ms` across Examples 01–07). On WASM builds, Rust `v0.2.1`'s disk-first `resolve_rustc_cmd()` avoids Zig's `rustc --version` fork (~17 ms / ~30 MB RSS).

---

## 🥊 Architecture Comparison: Fine-Grained Scoped DOM vs Virtual DOM

| Architectural Feature | Traditional Virtual DOM + PostCSS / Vite | Zvelte Deep-Optimized Rust Engine (`v0.2.1`) |
|---|---|---|
| **Update Mechanism** | Traverses & diffs VDOM tree | Directly mutates bound DOM text cells, attributes, `{#await}` blocks & `setProp` |
| **Tailwind / UnoCSS + Scoped CSS** | Node.js + npm + Vite/PostCSS (`100–500 ms+`) | Native zero-dep single pass + `[data-zv-*]` scoping (`~2.15–3.02 ms` in Rust) |
| **WebAssembly Compute** | Separate `wasm-pack` / bundler plugin chain | Built-in zero-dep `.wasm` bytecode emitter (`~2.75 ms` / `~2.8–3.1 MB` RSS) + disk-first `rustc` `wasm32` |
| **Server Execution & AI Streaming** | Separate FastAPI/Node backend stack | CPython stdio JSON-RPC + chunk-flushed SSE streaming (`POST /api/rpc/stream`) |
| **Compiler Binary** | Node.js / V8 startup overhead | Standalone `1,018.7 KB` (`release`) or `818.3 KB` (`release-small`) Rust binary with **zero external crate dependencies** |

---

## 🔬 Reproducing These Benchmarks

```bash
# Build deep-optimized Rust speed (opt-level = 3) & size (opt-level = "z") stripped binaries
cargo build --release
cargo build --profile release-small

# Inspect binary sizes
ls -lh target/release/zvelte target/release-small/zvelte

# Benchmark build latency and peak RSS on v0.2.0 showcase (`#await`, `@html`, SSE & `wasm32`)
/usr/bin/time -v ./target/release/zvelte build examples/08-v020-showcase
/usr/bin/time -v ./target/release-small/zvelte build examples/08-v020-showcase
```
