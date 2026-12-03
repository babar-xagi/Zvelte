# ⚡ Zvelte `v0.2.0`: Rust vs. Zig Deep-Optimized Compiler Benchmarks

> [!NOTE]
> Following these `v0.2.0` empirical benchmarks, Zvelte promoted the deep-optimized **Zig (`0.17.1`)** compiler to the main engine at the repository root ([`src/`](src/) and [`build.zig`](build.zig)) and removed the previous Rust (`f9565c6`) compiler sources from `main` (preserved in git history and branch `R`). Both engines implemented full `v0.2.0` parity and were verified **100% byte-for-byte identical across all 31 emitted files in all 8 examples**.

> **Benchmark Version:** `v0.2.0`  
> **Host Environment:** `Linux 6.18.58.1-microsoft-standard-WSL2 x86_64` | `rustc 1.100.0 (0ef1bc386 2026-11-09)` | `zig 0.17.1` | `Python 3.14.4`  
> **Methodology:** Interleaved warmup + timed subprocess runs (`os.wait4` wall-clock ms) across all 8 examples and 3 synthetic stress workloads, plus standalone peak RSS measurements via `/usr/bin/time -v`.

---

## 📊 1. Visual Overview

```mermaid
xychart-beta
    title "Stripped Binary Size (KB, Lower is Smaller)"
    x-axis ["Zig ReleaseSmall", "Rust opt-level=z", "Zig ReleaseFast"]
    y-axis "Size (KB)" 0 --> 1250
    bar [588.0, 825.9, 1144.8]
```

```mermaid
xychart-beta
    title "All 8 Examples Aggregate Median Latency (ms, Lower is Faster)"
    x-axis ["check Rust", "check Zig-Fast", "check Zig-Small", "build Rust", "build Zig-Fast", "build Zig-Small"]
    y-axis "Total Median Time (ms)" 0 --> 70
    bar [22.466, 12.125, 13.254, 64.502, 25.568, 29.477]
```

```mermaid
xychart-beta
    title "Synthetic Stress Benchmarks Median Build Time (ms, Lower is Faster)"
    x-axis ["160 States (Rust)", "160 States (Zig-Fast)", "24-Comp Graph (Rust)", "24-Comp Graph (Zig-Fast)", "30 WASM Fns (Rust)", "30 WASM Fns (Zig-Fast)"]
    y-axis "Build Time (ms)" 0 --> 35
    bar [16.487, 4.74, 10.449, 9.462, 30.133, 4.619]
```

---

## 📦 2. Stripped Binary Footprint & Startup Latency

| Build Target | Compiler Flags | Exact Size (Bytes / KB) | `--version` Median (40 runs) | `--version` Standalone RSS |
|---|---|---|---|---|
| 🦀 **Rust (`--release`)** | `opt-level = "z"`, `lto = true`, `codegen-units = 1`, `panic = "abort"`, `strip = true` | `845,688 B` (**825.9 KB**) | `1.629 ms` | `2,568 KB` |
| ⚡ **Zig (`ReleaseFast`)** | `-Doptimize=ReleaseFast -Dstrip=true` | `1,172,248 B` (`1,144.8 KB`) | **`0.725 ms`** (**2.25x faster**) | `1,040 KB` (**59.5% lower**) |
| ⚡ **Zig (`ReleaseSmall`)** | `-Doptimize=ReleaseSmall -Dstrip=true` | **`602,104 B`** (**588.0 KB**, **28.8% smaller**) | `0.819 ms` (**1.99x faster**) | **`916 KB`** (**64.3% lower**) |

---

## ✅ 3. CLI `check` Latency Across All 8 Examples (20 Interleaved Runs)

| Example | 🦀 Rust Median | ⚡ Zig-Fast Median | ⚡ Zig-Small Median | Speedup (Fast / Small) |
|---|---|---|---|---|
| [`01-counter`](examples/01-counter/) | `2.379 ms` | **`1.316 ms`** | `1.426 ms` | **1.81x** / 1.67x |
| [`02-todo-app`](examples/02-todo-app/) | `2.552 ms` | **`1.370 ms`** | `1.557 ms` | **1.86x** / 1.64x |
| [`03-python-api`](examples/03-python-api/) | `2.563 ms` | **`1.390 ms`** | `1.509 ms` | **1.84x** / 1.70x |
| [`04-ai-chatbot`](examples/04-ai-chatbot/) | `3.626 ms` | **`1.537 ms`** | `1.624 ms` | **2.36x** / 2.23x |
| [`05-tailwind-dashboard`](examples/05-tailwind-dashboard/) | `2.529 ms` | **`1.474 ms`** | `1.503 ms` | **1.72x** / 1.68x |
| [`06-unocss-showcase`](examples/06-unocss-showcase/) | `2.766 ms` | **`1.456 ms`** | `1.587 ms` | **1.90x** / 1.74x |
| [`07-components-slots`](examples/07-components-slots/) | `3.201 ms` | **`2.114 ms`** | `2.443 ms` | **1.51x** / 1.31x |
| [`08-v020-showcase`](examples/08-v020-showcase/) | `2.850 ms` | **`1.468 ms`** | `1.605 ms` | **1.94x** / 1.78x |
| **Total (8 Examples)** | `22.466 ms` | **`12.125 ms`** | `13.254 ms` | **1.85x** / **1.70x** |

---

## 🏗️ 4. Production `build` Latency Across All 8 Examples (15 Interleaved Runs)

| Example | 🦀 Rust Median | ⚡ Zig-Fast Median | ⚡ Zig-Small Median | Speedup (Fast / Small) |
|---|---|---|---|---|
| [`01-counter`](examples/01-counter/) *(3 files)* | `3.199 ms` | **`2.211 ms`** | `2.441 ms` | **1.45x** / 1.31x |
| [`02-todo-app`](examples/02-todo-app/) *(3 files)* | `3.837 ms` | **`2.573 ms`** | `2.832 ms` | **1.49x** / 1.35x |
| [`03-python-api`](examples/03-python-api/) *(4 files)* | `3.997 ms` | **`2.671 ms`** | `3.081 ms` | **1.50x** / 1.30x |
| [`04-ai-chatbot`](examples/04-ai-chatbot/) *(4 files)* | `6.697 ms` | **`3.077 ms`** | `3.831 ms` | **2.18x** / 1.75x |
| [`05-tailwind-dashboard`](examples/05-tailwind-dashboard/) *(4 files)* | `4.417 ms` | **`2.931 ms`** | `3.349 ms` | **1.51x** / 1.32x |
| [`06-unocss-showcase`](examples/06-unocss-showcase/) *(4 files)* | `5.493 ms` | **`3.387 ms`** | `3.838 ms` | **1.62x** / 1.43x |
| [`07-components-slots`](examples/07-components-slots/) *(4 files)* | `5.583 ms` | **`4.000 ms`** | `4.705 ms` | **1.40x** / 1.19x |
| [`08-v020-showcase`](examples/08-v020-showcase/) *(5 files w/ WASM)* | `31.279 ms` | **`4.718 ms`** | `5.400 ms` | **6.63x** / **5.79x** |
| **Total (8 Examples)** | `64.502 ms` | **`25.568 ms`** | `29.477 ms` | **2.52x** / **2.19x** |

---

## 🔥 5. Heavy Synthetic Stress Workloads (15 Interleaved Runs)

| Synthetic Workload | 🦀 Rust Median (Mean) | ⚡ Zig-Fast Median (Mean) | ⚡ Zig-Small Median (Mean) | Fast Speedup |
|---|---|---|---|---|
| **`heavy_160_states`** *(160 states + 60 derived + 160 bindings)* | `16.487 ms` (`16.336 ms`) | **`4.740 ms`** (`4.778 ms`) | `7.234 ms` (`7.400 ms`) | **3.48x faster** |
| **`heavy_24_comp_css_graph`** *(24 child `.zvelte` + shortcuts + minify + map)* | `10.449 ms` (`10.362 ms`) | **`9.462 ms`** (`9.620 ms`) | `11.578 ms` (`11.452 ms`) | **1.10x faster** |
| **`heavy_30_wasm_fns`** *(30 Rust functions -> `.wasm` + JS bridge)* | `30.133 ms` (`30.208 ms`) | `4.619 ms` (`4.638 ms`) | **`4.592 ms`** (`4.677 ms`) | **6.52x** (`6.56x` Small) |

---

## 🧠 6. Standalone Peak Memory (RSS via `/usr/bin/time -v`)

| Workload | 🦀 Rust Peak RSS | ⚡ Zig-Fast Peak RSS | ⚡ Zig-Small Peak RSS | Memory Reduction (Small vs. Rust) |
|---|---|---|---|---|
| **`--version`** | `2,568 KB` | `1,040 KB` | **`916 KB`** | **64.3% less RAM** |
| **`check examples/08-v020-showcase`** | `2,888 KB` | `1,360 KB` | **`916 KB`** | **68.3% less RAM** |
| **`build examples/08-v020-showcase`** | `34,700 KB` *(forks `rustc`)* | `2,000 KB` | **`1,428 KB`** | **95.9% less RAM (24.3x lower)** |
| **`build heavy_30_wasm_fns`** | `34,776 KB` *(forks `rustc`)* | `1,872 KB` | **`1,300 KB`** | **96.3% less RAM (26.7x lower)** |
| **`build heavy_160_states`** | `4,468 KB` | `3,664 KB` | **`3,092 KB`** | **30.8% less RAM** |
| **`build heavy_24_comp_css_graph`** | `3,736 KB` | `3,600 KB` | **`3,220 KB`** | **13.8% less RAM** |

---

## ⚙️ 7. Deep Zig Optimizations Applied

1. **Zero-Lock CLI Arena Allocator ([`src/main.zig`](src/main.zig)):** Replaced `init.arena`'s thread-safe mutex arena with a dedicated single-threaded `ArenaAllocator` backed by `std.heap.page_allocator`, eliminating lock overhead across compiler passes.
2. **Disk-First `wasm32` Sysroot Probe ([`src/compiler/wasm_compiler.zig`](src/compiler/wasm_compiler.zig)):** Inspects host toolchain sysroots (`$RUSTUP_HOME`, `$HOME/.rustup/toolchains`, `/usr/lib/rustlib`) directly via filesystem syscalls—skipping slow `/mnt/` WSL 9P `PATH` entries—before spawning `rustc --print target-libdir --target wasm32-unknown-unknown`, cutting `wasm32` fallback latency by **6.6x** and peak RAM by **96%** when no `wasm32` sysroot is installed.
3. **Compile-Time Static Lookup Tables ([`tailwind.zig`](src/compiler/tailwind.zig), [`unocss.zig`](src/compiler/unocss.zig), [`analyzer.zig`](src/semantic/analyzer.zig), [`toml_parser.zig`](src/config/toml_parser.zig)):** `std.StaticStringMap` comptime hash/binary LUTs for 242 Tailwind palette colors, spacing stops, utility rules, breakpoints, pseudo-modifiers, UnoCSS shorthands/attributify attributes, semantic builtins, and TOML sections.
4. **Hoisted Component Lookups & Stack Formatting ([`src/compiler/js_codegen.zig`](src/compiler/js_codegen.zig)):**
   - Pre-computes per-component `state_names`, `state_prop_names`, `rpc_funcs`, and `client_funcs` `StringHashMap` tables once instead of scanning states or re-parsing `<script>` blocks per DOM element (**3.48x** speedup on `heavy_160_states`).
   - Lazily materializes `scoped_locals` in `formatExprWithLocals` only when expressions declare local bindings or arrow parameters.
   - Emits hot-path lines through a 2 KB stack `std.fmt.bufPrint` buffer (`pushFmt`) and zero-copy fast paths in `escapeJsString`/`escapeHtml`.
5. **Directive & Variant-Group Fast Paths ([`components.zig`](src/compiler/components.zig), [`unocss.zig`](src/compiler/unocss.zig)):** Bypasses redundant UnoCSS/Tailwind pass construction across multi-component `<style>` blocks that contain no CSS directives (`@apply`, `--at-apply:`, `@screen`, `theme(`) and skips variant-group tokenization when expressions contain no quotes or groups.

---

## 🛠️ 8. Codebase Metrics & Parity Summary

| Metric | 🦀 Previous Rust Core (`f9565c6`) | ⚡ Zig Core (`src/`, `v0.2.0`) |
|---|---|---|
| **Source Files** | `24` `.rs` files | `17` `.zig` files |
| **Total Source LOC** | `11,459` lines | `11,006` lines |
| **External Crate/Pkg Dependencies** | `0` (`std` only) | `0` (`std` only) |
| **Byte-for-Byte Output Parity (`examples/*`)** | Baseline (`31/31` files) | **31/31 identical** (`ReleaseFast` & `ReleaseSmall`) |
| **Verified Test Suites** | `41` passed (`2` unit + `39` integration) | `12/12` `zig build test` + CLI + Bun `wasm32` (`fib_wasm(10)=55`) + live SSE/hot-reload |
