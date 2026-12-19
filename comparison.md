# 🗄️ Archived compiler comparison · v0.2.1

This page records an earlier Rust and Zig experiment. Rust remains the default. The independent [Zig port](zigsrc/README.md) is available again. See the [new four-way measurements](benchmark/four/RESULTS.md) for both current implementations. See the [current Zvelte vs Svelte comparison](benchmark/REPORT.md) for browser behavior and current build measurements.

> [!NOTE]
> Following these `v0.2.1` empirical 4-way benchmarks, Zvelte promoted the **deep-optimized Rust (`edition = "2024"`, `std`-only)** compiler back to the repository root ([`src/`](src/) and [`Cargo.toml`](Cargo.toml)) and removed the Zig (`0.17.1`) sources from `main` (preserved at tag [`v0.2.0`](https://github.com/babar-xagi/Zvelte/releases/tag/v0.2.0)). All 4 release binaries (`Rust opt-3`, `Rust opt-z`, `Zig ReleaseFast`, `Zig ReleaseSmall`) were verified **100% byte-for-byte identical across all 31 emitted files in all 8 examples**.

> **Benchmark Version:** `v0.2.1`  
> **Host Environment:** `Linux 6.18.58.1-microsoft-standard-WSL2 x86_64` | `rustc 1.100.1 (20ddd0171 2026-11-25)` | `zig 0.17.1` | `Python 3.15.2`  
> **Methodology:** Rotated interleaved warmup + timed subprocess runs (`os.wait4` wall-clock ms) across `--version` (40 rounds), all 8 examples `check` (20 rounds) & `build` (15 rounds), and 3 synthetic stress workloads (15 rounds), plus standalone peak RSS via `/usr/bin/time -v` (median of 5 runs). Legacy Rust (`f9565c6`) baseline included for historical before/after reference.

---

## 📊 1. Visual Overview

```mermaid
xychart-beta
    title "Stripped Binary Size (KB, Lower is Smaller)"
    x-axis ["Zig Small", "Rust Small (v0.2.1)", "Legacy Rust", "Rust Fast (v0.2.1)", "Zig Fast"]
    y-axis "Size (KB)" 0 --> 1250
    bar [588.0, 818.3, 825.9, 1018.7, 1144.8]
```

```mermaid
xychart-beta
    title "All 8 Examples Total Build Latency (ms, Lower is Faster)"
    x-axis ["Rust Fast (v0.2.1)", "Rust Small (v0.2.1)", "Zig Fast (live)", "Zig Small (live)", "Legacy Rust"]
    y-axis "Total Median Time (ms)" 0 --> 70
    bar [20.662, 22.066, 37.286, 40.314, 64.502]
```

```mermaid
xychart-beta
    title "Synthetic Stress Benchmarks Median Build Time (ms, Lower is Faster)"
    x-axis ["160-St Rust", "160-St Zig", "24-Comp Rust", "24-Comp Zig", "30-WASM Rust", "30-WASM Zig"]
    y-axis "Build Time (ms)" 0 --> 24
    bar [3.611, 3.531, 5.84, 7.705, 2.754, 20.908]
```

---

## 📦 2. Stripped Binary Footprint & Cold Startup (`--version`, 40 Rounds)

| Build Target | Compiler Flags | Exact Size (Bytes / KB) | `--version` Median | `--version` Peak RSS |
|---|---|---|---|---|
| 🦀 **Rust Fast (`v0.2.1`, `--release`)** | `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true` | `1,043,144 B` (**1,018.7 KB**, **11.0% smaller than Zig Fast**) | `1.335 ms` | `2,496 KB` |
| 🦀 **Rust Small (`v0.2.1`, `release-small`)** | `opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "abort"`, `strip = true` | `837,912 B` (**818.3 KB**) | `1.371 ms` | `2,576 KB` |
| ⚡ **Zig (`ReleaseFast`, `v0.2.0`)** | `-Doptimize=ReleaseFast -Dstrip=true` | `1,172,248 B` (`1,144.8 KB`) | **`0.691 ms`** | `1,040 KB` |
| ⚡ **Zig (`ReleaseSmall`, `v0.2.0`)** | `-Doptimize=ReleaseSmall -Dstrip=true` | **`602,104 B`** (**588.0 KB**) | `0.756 ms` | **`916 KB`** |
| 🦀 *Legacy Rust (`f9565c6`)* | `opt-level = "z"`, `lto = true`, `strip = true` | `845,688 B` (`825.9 KB`) | `1.629 ms` | `2,568 KB` |

> **Why Zig starts ~0.64 ms faster:** `ldd` confirms Zig emits a fully static binary (`not a dynamic executable`), while Linux Rust defaults to dynamically linking `libc.so.6` + `libgcc_s.so.1` via `/lib64/ld-linux-x86-64.so.2`. Subtracting each binary's `--version` baseline isolates **pure compiler CPU time**, where deep-optimized Rust (`v0.2.1`) outperforms Zig `ReleaseFast` on **every single benchmark (`1.25×–1.56×`)**.

---

## ✅ 3. CLI `check` Latency Across All 8 Examples (20 Interleaved Runs)

| Example | 🦀 Rust Fast (`v0.2.1`) | 🦀 Rust Small (`v0.2.1`) | ⚡ Zig Fast | ⚡ Zig Small | 🦀 Legacy Rust | Rust `v0.2.1` vs Legacy |
|---|---|---|---|---|---|---|
| [`01-counter`](examples/01-counter/) | `1.638 ms` | `1.683 ms` | **`1.098 ms`** | `1.269 ms` | `2.379 ms` | **1.45× faster** |
| [`02-todo-app`](examples/02-todo-app/) | `1.683 ms` | `1.694 ms` | **`1.154 ms`** | `1.196 ms` | `2.552 ms` | **1.52× faster** |
| [`03-python-api`](examples/03-python-api/) | `1.709 ms` | `1.725 ms` | **`1.149 ms`** | `1.297 ms` | `2.563 ms` | **1.50× faster** |
| [`04-ai-chatbot`](examples/04-ai-chatbot/) | `1.772 ms` | `1.827 ms` | **`1.212 ms`** | `1.315 ms` | `3.626 ms` | **2.05× faster** |
| [`05-tailwind-dashboard`](examples/05-tailwind-dashboard/) | `1.739 ms` | `1.814 ms` | **`1.183 ms`** | `1.265 ms` | `2.529 ms` | **1.45× faster** |
| [`06-unocss-showcase`](examples/06-unocss-showcase/) | `1.753 ms` | `1.793 ms` | **`1.207 ms`** | `1.343 ms` | `2.766 ms` | **1.58× faster** |
| [`07-components-slots`](examples/07-components-slots/) | `2.231 ms` | `2.141 ms` | **`1.856 ms`** | `1.965 ms` | `3.201 ms` | **1.43× faster** |
| [`08-v020-showcase`](examples/08-v020-showcase/) | `1.723 ms` | `1.803 ms` | **`1.199 ms`** | `1.325 ms` | `2.850 ms` | **1.65× faster** |
| **Total Wall-Clock (8 Examples)** | `14.248 ms` | `14.480 ms` | **`10.058 ms`** | `10.975 ms` | `22.466 ms` | **1.58× faster** |
| **Pure Check CPU *(Total − 8×startup)*** | **`3.568 ms`** | `3.512 ms` | `4.530 ms` | `4.927 ms` | `9.434 ms` | **1.27× faster than Zig Fast** |

---

## 🏗️ 4. Production `build` Latency Across All 8 Examples (15 Interleaved Runs)

| Example | 🦀 Rust Fast (`v0.2.1`) | 🦀 Rust Small (`v0.2.1`) | ⚡ Zig Fast | ⚡ Zig Small | 🦀 Legacy Rust | Rust `v0.2.1` vs Legacy / Zig Fast |
|---|---|---|---|---|---|---|
| [`01-counter`](examples/01-counter/) *(3 files)* | `2.153 ms` | `2.211 ms` | **`1.900 ms`** | `2.076 ms` | `3.199 ms` | **1.49×** / 0.88× wall (**1.48×** CPU) |
| [`02-todo-app`](examples/02-todo-app/) *(3 files)* | `2.311 ms` | `2.424 ms` | **`2.006 ms`** | `2.292 ms` | `3.837 ms` | **1.66×** / 0.87× wall (**1.35×** CPU) |
| [`03-python-api`](examples/03-python-api/) *(4 files)* | `2.451 ms` | `2.625 ms` | **`2.159 ms`** | `2.446 ms` | `3.997 ms` | **1.63×** / 0.88× wall (**1.32×** CPU) |
| [`04-ai-chatbot`](examples/04-ai-chatbot/) *(4 files)* | `2.509 ms` | `2.673 ms` | **`2.296 ms`** | `2.761 ms` | `6.697 ms` | **2.67×** / 0.92× wall (**1.37×** CPU) |
| [`05-tailwind-dashboard`](examples/05-tailwind-dashboard/) *(4 files)* | `2.580 ms` | `2.857 ms` | **`2.317 ms`** | `2.785 ms` | `4.417 ms` | **1.71×** / 0.90× wall (**1.31×** CPU) |
| [`06-unocss-showcase`](examples/06-unocss-showcase/) *(4 files)* | `2.660 ms` | `3.024 ms` | **`2.423 ms`** | `2.948 ms` | `5.493 ms` | **2.07×** / 0.91× wall (**1.31×** CPU) |
| [`07-components-slots`](examples/07-components-slots/) *(4 files)* | **`3.020 ms`** | `3.188 ms` | `3.080 ms` | `3.589 ms` | `5.583 ms` | **1.85×** / **1.02× wall** (**1.42×** CPU) |
| [`08-v020-showcase`](examples/08-v020-showcase/) *(5 files w/ WASM)* | **`2.978 ms`** | `3.064 ms` | `21.105 ms`* | `21.417 ms`* | `31.279 ms` | **10.50×** / **7.09× wall**\* |
| **Total Wall-Clock (8 Examples)** | **`20.662 ms`** | `22.066 ms` | `37.286 ms`* | `40.314 ms`* | `64.502 ms` | **3.12×** / **1.80× wall** |
| **Pure Compile CPU *(Ex 01–07, −7×startup)*** | **`8.339 ms`** | `9.405 ms` | `11.344 ms` | `13.605 ms` | `21.819 ms` | **2.62×** / **1.36× faster than Zig Fast** |

*\*Note:* With `rustc` on `PATH`, Zig `v0.2.0`'s `native_compiler.zig` spawns `rustc --version` (~17 ms / ~30 MB RSS) before probing for a `wasm32` sysroot, whereas Rust `v0.2.1`'s disk-first `resolve_rustc_cmd()` avoids spawning `rustc` entirely. Even against historical Zig without the `rustc` probe (`4.718 ms`), Rust `v0.2.1` (`2.978 ms`) is **1.58× faster**.

---

## 🔥 5. Heavy Synthetic Stress Workloads (15 Interleaved Runs)

| Synthetic Workload | 🦀 Rust Fast (`v0.2.1`) | 🦀 Rust Small (`v0.2.1`) | ⚡ Zig Fast | ⚡ Zig Small | 🦀 Legacy Rust | Rust `v0.2.1` vs Zig Fast |
|---|---|---|---|---|---|---|
| **`heavy_160_states`** *(160 states + 60 derived + 160 events)* | `3.611 ms` *(min **3.246 ms**)* | `4.256 ms` | **`3.531 ms`** *(min 3.372 ms)* | `6.042 ms` | `16.487 ms` | **4.57×** vs Legacy; **1.25× faster pure CPU** than Zig Fast |
| **`heavy_24_comp_css_graph`** *(24 child `.zvelte` + shortcuts + minify + map)* | **`5.840 ms`** | `6.534 ms` | `7.705 ms` | `9.522 ms` | `10.449 ms` | **1.32× faster wall** (**1.56× faster pure CPU**) |
| **`heavy_30_wasm_fns`** *(30 Rust functions → `.wasm` + JS bridge)* | **`2.754 ms`** | `2.862 ms` | `20.908 ms`* | `21.319 ms`* | `30.133 ms` | **10.94×** vs Legacy; **7.59×** live vs Zig\* |

---

## 🧠 6. Standalone Peak Memory (RSS via `/usr/bin/time -v`, Median of 5 Runs)

| Workload | 🦀 Rust Fast (`v0.2.1`) | 🦀 Rust Small (`v0.2.1`) | ⚡ Zig Fast | ⚡ Zig Small | 🦀 Legacy Rust |
|---|---|---|---|---|---|
| **`--version`** | `2,496 KB` | `2,576 KB` | `1,040 KB` | **`916 KB`** | `2,568 KB` |
| **`check examples/08-v020-showcase`** | `3,124 KB` | `2,912 KB` | `1,360 KB` | **`916 KB`** | `2,888 KB` |
| **`build examples/08-v020-showcase`** | `3,284 KB` | **`3,088 KB`** | `30,144 KB`* | `30,160 KB`* | `34,700 KB` |
| **`build heavy_30_wasm_fns`** | `3,128 KB` | **`2,840 KB`** | `30,140 KB`* | `30,136 KB`* | `34,776 KB` |
| **`build heavy_160_states`** | `4,032 KB` | `3,736 KB` | `3,664 KB` | **`3,092 KB`** | `4,468 KB` |
| **`build heavy_24_comp_css_graph`** | `3,736 KB` | `3,592 KB` | `3,792 KB` | **`3,220 KB`** | `3,736 KB` |

---

## ⚙️ 7. Deep Rust Optimizations Applied in `v0.2.1`

1. **Zero-Dependency `FxHash`, ASCII LUTs & `StackVar` ([`src/fast_hash.rs`](src/fast_hash.rs)):** Replaced SipHash across hot compiler maps/sets with word-chunked `FxHasher`, added 256-byte compile-time ASCII LUTs, and moved generated DOM identifiers (`el_42`, `txt_9`, `comp_2.el`) onto a 32-byte stack buffer (`StackVar`) with zero heap allocations.
2. **Zero-Copy `&[u8]` SFC Parser ([`src/source/parser.rs`](src/source/parser.rs)):** Eliminated whole-file `Vec<char>` allocation and per-character `starts_with` `Vec<char>` allocations in favor of UTF-8-safe `&[u8]` slicing and substring search.
3. **Zero-Clone Graph, Semantic & CSS Pipeline ([`src/semantic/analyzer.rs`](src/semantic/analyzer.rs), [`src/compiler/components.rs`](src/compiler/components.rs), [`src/cli/args.rs`](src/cli/args.rs)):** Single `canonicalize(project_dir)` per graph, `validate_component(&Component, ...)` without cloning ASTs, `build_project_with_config` eliminating double `app.toml` reads, zero-clone `compile_all_styles_multi(&[&[Node]], ...)`, and generic `SourceMapBuilder::build<S: AsRef<str>>`.
4. **O(1) Tailwind & UnoCSS Engines ([`src/compiler/tailwind.rs`](src/compiler/tailwind.rs), [`src/compiler/unocss.rs`](src/compiler/unocss.rs)):** Direct match dispatch for all 242 Tailwind colors, 42 static spacing stops, 72 attributify prefixes, and 45 variant prefixes; zero-allocation `Cow<'_, str>` CSS tokens/escapes; stack-buffer prefix shorthands; single-buffer rule assembly; and plain-CSS directive fast paths.
5. **Disk-First `rustc` & `wasm32` Sysroot Probing ([`src/compiler/native_compiler.rs`](src/compiler/native_compiler.rs), [`src/compiler/wasm_compiler.rs`](src/compiler/wasm_compiler.rs)):** Resolves `rustc` and checks toolchain sysroots directly on disk (skipping slow `/mnt/` WSL 9P `PATH` entries) without spawning `rustc --version` or `--print target-libdir`, cutting WASM build latency by **10.5×–10.9×** and peak RAM by **91%**.
6. **Hoisted Lookups & Direct-Write JS Codegen ([`src/compiler/js_codegen.rs`](src/compiler/js_codegen.rs)):** Precomputes per-component `state`/`prop`/`derived`/`rpc_funcs`/`client_funcs` tables once (eliminating per-element `<script>` re-parsing and O(N) scans), rewrites expressions lazily on `&[u8]` slices with zero allocations when unmodified, and writes hot DOM statements directly into pre-sized buffers (**4.57×** speedup on `heavy_160_states` and **1.32×** faster than Zig `ReleaseFast` on `heavy_24_comp_css_graph`).

---

## 🛠️ 8. Codebase Metrics & Parity Summary

| Metric | 🦀 Legacy Rust (`f9565c6`) | ⚡ Zig Core (`v0.2.0`) | 🦀 Deep-Optimized Rust (`v0.2.1`) |
|---|---|---|---|
| **Compiler Source Files (`src/`)** | `24` `.rs` files | `17` `.zig` files | `24` `.rs` files *(+ `tests/comprehensive_tests.rs`)* |
| **Compiler Source LOC (`src/`)** | `11,459` lines | `11,006` lines | `13,220` lines *(`15,161` w/ tests)* |
| **External Dependencies** | `0` (`std` only) | `0` (`std` only) | **`0` (`std` only)** |
| **Byte-for-Byte Output Parity (`examples/*`)** | Baseline (`31/31` files) | `31/31` identical | **`31/31` identical** (`release` & `release-small`) |
| **Verified Test Suite** | `41` passed | `12/12` `zig build test` | **`41/41` Cargo tests** (`2` unit + `39` integration) + live SSE/hot-reload |
