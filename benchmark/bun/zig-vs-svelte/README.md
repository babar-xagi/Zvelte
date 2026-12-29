# ⚡ Optimized Zig Zvelte vs Bun + Svelte

[Offline interactive charts](index.html) · [Median and p10–p90 tables](REPORT.md) · [CSV](data/summary.csv) · [Versions and hashes](data/environment.json)

This comparison uses two tools and fresh measurements. Zig Zvelte compiles Python UI code into browser JavaScript. Common scripts are parsed in Zig. The task list falls back to the embedded CPython parser. Bun runs Vite with the official Svelte plugin. The four-route Svelte fixture also uses SvelteKit and adapter-static. Node drives Playwright. The browser runs the resulting JavaScript.

## Reproduce

On Linux or WSL2 install the [Zig prerequisites](../../../zigsrc/README.md), Node, npm, Bun, Python 3 and GNU time. Leave ports 4181 and 4182 available. From the repository root run

```bash
(cd zigsrc && zig build -Doptimize=ReleaseFast -Dstrip=true)
cd benchmark
npm ci
PLAYWRIGHT_BROWSERS_PATH="$PWD/.browsers" ./node_modules/.bin/playwright install chromium --only-shell
python3 bun/run.py --zig-only
python3 bun/memory.py --zig-only
python3 bun/report.py --zig-only
node bun/verify.mjs --zig-only
```

Use `python3 bun/run.py --zig-only --smoke` for a short trial. It replaces only the temporary working directory, so run a fresh full measurement before the RSS pass. To rebuild just the charts from saved JSON run the report command. This mode writes to `bun/zig-vs-svelte/` and uses `.work/bun-zig/` for scratch files. The [previous three-way results](../index.html) are kept separately.

## What the measurements cover

- The [runner](../run.py) verifies the hashes of all 140 [archived inputs](../../data/fixtures.json). It builds the same counter, grid, child components, keyed list, task list and four routes used in the earlier comparison. Each tool goes first equally often for each workload. One warm-up is discarded. No measured trial is trimmed.
- Each of the 72 timed builds starts a fresh CLI process after deleting its output directory. Filesystem and dependency caches stay warm. Timings cover process startup through exit, including bundling work specific to each toolchain. The runner verifies Vite reports running on Bun. A [separate pass](../memory.py) takes 72 peak RSS measurements with GNU time. RSS covers the largest observed process, without summing simultaneous processes. The report ignores the Python launcher's potentially inflated wait4 RSS.
- The [browser harness](../../browser.mjs) verifies generated assets by hash, then serves them over the same loopback HTTP server without caching or compression. One Chromium process opens 144 fresh contexts, 12 for each app and tool. Browser timings use the median batch in each context, then median and linearly interpolated p10 and p90 across contexts.
- Counter, grid and child updates use 50 warm-up clicks and five batches. Each batch includes 1,000 counter clicks or 100 grid or child updates. Values are verified after every batch. Synthetic clicks flush microtasks, except burst mode which permits batching. The separate [grid probe](data/grid-probe.json) checks DOM mutations. List and task operations have one warm-up and three measured cycles. Keyed lists force layout and verify row identity, text and keys. Heap measurements follow forced collection and exclude native DOM memory. The routing test checks prerendered content, button reuse and a navigation cycle.
- The 24 measured development sessions use fresh servers. Six heading edits and six function edits per tool measure the time from a file write until a visible change. The function changes its step from 1 to 3. The next click must add three. The harness also records count retention, button identity and page loads. Startup polling has 5 ms granularity.
- These measurements describe a single host. Differences with overlapping timing ranges need further testing. The comparisons do not measure API throughput, production server load, mobile responsiveness or time to paint for each interaction.
