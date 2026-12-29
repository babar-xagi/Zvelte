# 📊 Rust Zvelte, Zig Zvelte and Bun + Svelte

[Offline HTML](index.html) · [Tables](REPORT.md) · [CSV](data/summary.csv) · [Tool versions](data/environment.json)

The Rust and Zig binaries build identical Python UI projects. Bun runs the official Svelte compiler through Vite, with SvelteKit and adapter-static for the four-route fixture. All three deliver JavaScript to Chromium. This measures application builds, browser interactions and development edits. It does not measure the throughput of Bun's HTTP server or a Python API.

## ⚡ Zig compiler follow-up

The [separate Zig build charts](zig-builds.html) and [measurements](ZIG_BUILDS.md) compare this report’s original Zig executable with the optimized parser. Run `python3 bun/zig_builds.py` from `benchmark/` to render those charts from the saved JSON. The three-way results below use the earlier executable.

## Reproduce

Use Ubuntu or WSL2 with the [Zig prerequisites](../../zigsrc/README.md), Rust, Node, npm, Bun and Python. Leave 4181 and 4182 free. Run from the repository root.

```bash
cargo build --release --locked
(cd zigsrc && zig build -Doptimize=ReleaseFast -Dstrip=true)
cd benchmark
npm ci
PLAYWRIGHT_BROWSERS_PATH="$PWD/.browsers" ./node_modules/.bin/playwright install chromium --only-shell
python3 bun/run.py
python3 bun/memory.py
python3 bun/report.py
node bun/verify.mjs
```

Use `python3 bun/run.py --smoke` for a trial. It writes only to `.work/bun-match/`. A full run replaces the raw files in `bun/data/`. The report can be rebuilt from saved JSON with Python alone. Dependencies use the existing lockfile. Node runs Playwright. The Svelte build command uses `bun --bun node_modules/vite/bin/vite.js build`, with the script path resolved from the benchmark directory. The harness checks Vite's reported runtime before measurement.

## How to interpret the results

- The [runner](run.py) verifies 140 [archived inputs](../data/fixtures.json) against the previous run. The Zig input directory is copied from the Rust directory and byte checked. It contains a counter, 300 arithmetic cells, a tree with 50 imported children, a task list, an integer-keyed list and four prerendered routes. See [fixture details](../METHOD.md) and the [browser checks](../browser.mjs).
- Discard one warm-up per condition. Test all six permutations of the tools once for each build and edit and twice for browser interactions. Rotate the app order. The six measured builds per tool per app are separate processes with warm caches. The timer includes process launch, reading sources, emitting files and exit. The original Zig process initialized CPython for every Python UI app. Current source can skip initialization for simple scripts. The Rust compiler embeds RustPython. Vite performs dependency resolution and bundling. User and system CPU come from Linux wait4. The raw wait4 RSS values can include the Python launcher's memory floor. A [separate run](memory.py) uses GNU time with fresh copies of the same inputs, six balanced rounds per tool and one warm-up. Its [peak RSS](data/memory.json) measures the largest individual resident set observed by GNU time. Concurrent process memory is not summed.
- Serve hashed assets from memory over localhost with caching off. Use one headless Chromium process with 12 fresh contexts per app and tool. For each action, summarize the batches within a context by their median. Use the median across contexts and linearly interpolated p10 and p90. No outliers are discarded. V8 heap is sampled after forced collection and excludes native DOM memory.
- The UI tests time synthetic clicks with microtask flushing. Counter, grid and child tests use five batches after 50 warm-up clicks. Each batch has 1,000 clicks on the counter or 100 on the grid and tree. Each batch checks all displayed values. Burst mode allows batching. List and task operations use three measured cycles after one warm-up. The keyed list forces layout. Every original row must survive append, reverse and unrelated changes. Task operations check text, status, order and identity. Routes check the prerendered button and a full navigation cycle.
- The [grid probe](data/grid-probe.json) runs outside timing. It checks for zero grid mutations on an unrelated click and 300 mutations when all cells change. The [development sessions](data/dev.json) use a fresh process per edit. Heading and script edits use separate counter fixtures. The function runs with a step of 1, then 3. A second click must add three. File observation, compilation, transport and DOM detection all contribute to the timing. A 5 ms HTTP poll limits startup precision.
- The six apps exercise one particular template style on one WSL2 host. The results do not establish universal compiler equivalence, language speed, mobile performance or production capacity. No results from the previous Node-based comparison were pooled into this run.
