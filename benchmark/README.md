# 📊 Zvelte Python frontend vs official Svelte

[Implementation notes](#implementation-notes) · [0.7.0 baseline](baseline/v070/summary.csv) · [Older JS run](baseline/summary.csv) · [Browser checks](checks/runtime.mjs)

This run compares Rust source [47d8cfc](https://github.com/babar-xagi/Zvelte/commit/47d8cfc) after 0.7.0 with official Svelte 5.61.0. All six Zvelte fixtures use [Python frontend scripts](../docs/PYTHON_FRONTEND.md). Only the development API appendix starts a Python worker. The before-and-after charts use the same fixtures from the previous run. A separate script edit compares the published wheel and newer source against Svelte.

Open **[index.html](index.html)** directly in a browser. It is a self-contained report with inline [CSS](report.css), paired charts, sample ranges and an offline CSV download. [REPORT.md](REPORT.md) has the same measurements in Markdown. [METHOD.md](METHOD.md) documents the workloads and limitations.

## ⚡ Optimized Zig Zvelte vs Bun + Svelte

Open the [two-tool charts](bun/zig-vs-svelte/index.html), [tables](bun/zig-vs-svelte/REPORT.md) or [run instructions](bun/zig-vs-svelte/README.md). This run uses the optimized Zig compiler and a separate output folder.

## ⚡ Rust Zvelte, Zig Zvelte and Bun + Svelte

The [Zig compiler follow-up](bun/zig-builds.html) compares build time and peak memory before and after adding the native parser. See the [ranges](bun/ZIG_BUILDS.md).

The earlier [three-way comparison](bun/index.html) uses the same six apps with Bun running the official Svelte toolchain. See the [timings](bun/REPORT.md) and [reproduction steps](bun/README.md).

## 🔐 Rust Zvelte vs Zig Zvelte vs Reflex vs Next.js

Read the [results in Markdown](four/RESULTS.md) or open the report locally. The [interactive comparison](zvelte-reflex-nextjs.html) includes a concurrent 10-minute authenticated SQLite test, isolated throughput trials, browser rendering, builds and JSON calls. Open the HTML offline to explore charts or download raw timings and source files. The [four-way guide](four/README.md) explains the fixtures, commands and limits.

## 🔁 Reproduce on Linux or WSL2

Run from this directory. The recorded environment is in [data/environment.json](data/environment.json). The harness uses Python 3.11+, Cargo and rustc for Rust 2024, Node and npm, GNU `/usr/bin/time` and Playwright Chromium. The compiler binary is built from this working tree. Keep ports 4181 through 4184 free.

```bash
npm ci
PLAYWRIGHT_BROWSERS_PATH="$PWD/.browsers" ./node_modules/.bin/playwright install chromium --only-shell
npm run bench
```

If Chromium reports missing Linux libraries, use the dependencies appropriate for your distribution. On this Ubuntu WSL installation the three missing packages were extracted locally with the following commands. No system installation was required.

```bash
mkdir -p .libs
(cd .libs && apt-get download libnss3 libasound2t64 libnspr4 && for f in *.deb; do dpkg-deb -x "$f" .; done)
```

The local launcher checks `.browsers/` and `.libs/usr/lib/x86_64-linux-gnu/` automatically. Use a fresh copy for a new run if you want to preserve the original results. The full run overwrites `data/` measurements and the generated reports. The interpretive text concerns the recorded comparison. Review the conclusions again after changing hardware, versions or fixtures.

## 🔍 Inspect or regenerate

- `npm run prepare:apps` writes both app sets to `.work/{zvelte,svelte}/` from [fixtures.mjs](fixtures.mjs). These are generated files. Run this before editing or testing individual fixtures.
- [run.py](run.py) builds the Rust release executable, generates apps, times CLI tools, inventories output and invokes [warm.rs](warm.rs) and [warm.mjs](warm.mjs).
- [browser.mjs](browser.mjs) checks built assets against the recorded hashes, exercises production output on localhost, then tests both development servers. Run `node browser.mjs --smoke` after `run.py` for one pass with results in `.work/`.
- [memory.py](memory.py) samples builds in separate copies. [rpc.py](rpc.py) generates two local development endpoints. [diagnostics.py](diagnostics.py) probes checker behavior.
- `python3 report.py` regenerates both reports and [summary.csv](data/summary.csv) from the raw JSON using [stats.py](stats.py). This needs neither a network connection nor npm. The chart styling is in [report.css](report.css).
- The npm lockfile pins the official Svelte toolchain. Browser binaries, extracted libraries, installed packages and generated apps are ignored by Git.

For a separate comparison against PyPI 0.7.0, see [the wheel test instructions](METHOD.md#script-edits). The main command uses archived wheel samples. It also includes the separate three-way control when the assets and Chromium version match.

Run `node verify.mjs` to check the offline report, local links, both chart views, five viewport sizes and a byte-for-byte CSV download.

## Implementation notes

Use the [source, application and executable fingerprints](data/environment.json) to identify the tested build. Both Rust binaries report 0.7.0. The [previous suite](baseline/v070/environment.json) predates the version bump. See [the protocol](METHOD.md#before-and-after) for how source identity was checked. Run `node browser.mjs --probe-grid` for the DOM instrumentation or `node browser.mjs --probe-script` for the function edit.

- **Compiler**. The Rust build already parsed its config once and wrote generated fragments into a growing string. The compiler now passes the same output and mapping buffers through child factories and omits mapping work when disabled. Child components share generated runtime functions. The minifier reuses scratch storage and prerendering reuses its output string across routes. These are Rust buffer and ownership changes. There is no process-wide arena or cache of previous compilations.
- **WASM**. The compiler emits bulk-memory copy and can forward a string or JSON slice as a packed pointer and length without copying it. The existing aligned growing heap, conditional WASI imports and UTF-8 bridge remain in use. The generated copy instruction requires WebAssembly bulk memory support.
- **Development** · The Rust dev server caches component parses by canonical path and exact contents. With source maps disabled it can skip bundle generation on a compatible text change. EventSource delivers text and CSS patches and signals compatible Python function replacements. The browser reuses live component state. Structural, server and SSR changes can still reload the page. Run `node checks/hot.mjs` for the state, focus and reload checks and `node checks/incremental.mjs` for the imported-child test.
- **Updates** · Scalar text, attribute and child prop bindings can skip unrelated changes. With maps disabled, the compiler groups matching arithmetic elements into a loop. The dependency scanner recognizes nested scalar paths, constant indexes and some derived and conditional expressions. It falls back for mutable objects, arbitrary calls and dynamic indexes. Run `node checks/dependencies.mjs` to exercise nested writes and grouped updates with and without SSR and source maps.
- **Lists**. Give each item a stable unique key. An unchanged prefix is checked in order. The remaining keys are looked up in a map and matching rows keep their nodes and bindings. An append uses a fragment. Simple unindexed rows displaying their own primitive key share temporary rendering storage. Rows that need live bindings keep their own scopes. Reorders use DOM moveBefore where supported and insertBefore elsewhere. Focus preservation was checked in Chromium. Older browsers can lose focus during fallback moves. Unkeyed lists reuse positions.
- **Hydration**. The compiler emits matching display-contents wrappers for control flow. The client claims compatible DOM under each parent and installs handlers, reconciles text, and removes leftover nodes. Structural mismatches may create new nodes. The prerenderer supports a subset of expressions. Browser normalization of invalid markup, including restricted table content, can change the tree. The report measures navigation and verifies object identity. It does not benchmark the hydration phase in isolation.

### Additional correctness checks

After installing dependencies and Chromium as described above, run these commands from this directory.

    (cd .. && cargo test --locked --offline -- --test-threads=1 && cargo build --locked --offline --release)
    python3 checks/integration.py
    node checks/runtime.mjs
    node checks/python-frontend.mjs
    node checks/hot.mjs
    node checks/dependencies.mjs
    node checks/incremental.mjs
    node examples.mjs
    node verify.mjs

The release tests use temporary projects. The browser suite checks matching SSR elements, stale markup, early typing, bound state, focused inputs, indexed and keyed rows, replacement objects, in-place mutation, action disposal, child props and slots. The examples exercise all twelve numbered example apps independently of the benchmark timings.
