# Zvelte Python frontend vs official Svelte

[Interactive report](index.html) · [Methods](METHOD.md) · [Reproduce](README.md) · [CSV](data/summary.csv)

2026-12-28 · Zvelte Python frontend (Rust source · CLI 0.6.0 · base 71dabaa + local changes) · Svelte 5.61.0 · Vite 8.4.2 · SvelteKit 3.5.2

Zvelte had shorter builds on 6 of 6 apps and smaller gzip totals on 6 of 6. The unrelated grid update took 5.75 µs in Zvelte and 30.22 µs in Svelte. Full-grid timing ranges overlapped. Both retained all 1,000 keyed rows.

Tables give medians with the 10th–90th percentile range in parentheses. Each n counts observations per tool. Sizes are measured once. Kit means SvelteKit on the Svelte side.

- **Build · task list** — Zvelte 3.87 ms, Svelte 973.62 ms.

- **Reverse · 1,000 rows** — Zvelte 25.63 ms, Svelte 73.49 ms.

- **Save to updated DOM** — Zvelte 30.33 ms, Svelte 58.39 ms.

## Where does each frontend save time?

Each row compares the same action in ten fresh Chromium contexts per tool. Bar length shows how much lower the smaller median was, relative to the larger one. The direction count shows how often that side took less time in paired rounds. Overlapping p10–p90 ranges warrant caution.

| Operation | Zvelte | Svelte | Lower median | Paired rounds lower | P10–P90 overlap |
|---|---:|---:|---|---:|---|
| Increment once | 4.7 µs | 14.36 µs | Zvelte 67.3% | 10/10 | separate |
| Burst · per click | 3.4 µs | 5.68 µs | Zvelte 40.1% | 10/10 | separate |
| Update 300 cells | 164.2 µs | 191.88 µs | Zvelte 14.4% | 7/10 | overlap |
| Unrelated grid update | 5.75 µs | 30.22 µs | Zvelte 81.0% | 10/10 | separate |
| Update 50 child props | 58.77 µs | 124.55 µs | Zvelte 52.8% | 10/10 | separate |
| Add a task | 75.25 µs | 222.42 µs | Zvelte 66.2% | 10/10 | separate |
| Toggle a task | 30.5 µs | 70.2 µs | Zvelte 56.6% | 10/10 | separate |
| Reverse 101 tasks | 455 µs | 1,285 µs | Zvelte 64.6% | 10/10 | separate |
| Remove a task | 54.15 µs | 220.85 µs | Zvelte 75.5% | 10/10 | separate |
| Create 1,000 rows | 24.39 ms | 23.92 ms | Svelte 1.9% | 5/10 | overlap |
| Append one row | 1.27 ms | 1.55 ms | Zvelte 18.0% | 8/10 | overlap |
| Reverse 1,000 rows | 25.63 ms | 73.49 ms | Zvelte 65.1% | 10/10 | separate |
| Unrelated list update | 0.285 ms | 0.393 ms | Zvelte 27.4% | 9/10 | overlap |
| Clear 1,001 rows | 2.56 ms | 2.75 ms | Zvelte 6.7% | 7/10 | overlap |
| Create 5,000 rows | 116.45 ms | 121.5 ms | Zvelte 4.2% | 7/10 | overlap |
| Clear 5,000 rows | 12.58 ms | 13.76 ms | Zvelte 8.5% | 7/10 | overlap |

> The first nine rows measure event handling and DOM updates without forcing layout. The last seven include a layout read. The gap chart always uses medians. Use the detailed charts below for units and ranges. No single score is computed.

## What changed since the last Python run?

The [previous Python run](baseline/python/summary.csv) and this run used the same 140 source and configuration files, verified by SHA-256. The compiler now recognizes grouped arithmetic, shares child lifecycle code and patches compatible text and style edits in place.

An unrelated click went from 300 grid text reads to 0. The edited counter kept its value in 8 of 8 sessions, compared with 0 of 8 before. Full page loads went from 8 to 0.

### Generated JavaScript (KiB)

| App | Prior Zvelte | Zvelte | Change | Svelte |
| --- | ---: | ---: | ---: | ---: |
| Counter | 4.25 | 3.36 | -21.0% | 31.93 |
| Keyed list | 8.97 | 8.14 | -9.3% | 39.17 |
| 300 bindings | 80.91 | 34.71 | -57.1% | 53.89 |
| 50 children | 118.46 | 54.31 | -54.2% | 42.84 |
| Task list | 11.01 | 9.89 | -10.2% | 43.42 |
| 4 routes · Kit | 12.26 | 11.13 | -9.2% | 85.71 |

### JavaScript after gzip (KiB)

| App | Prior Zvelte | Zvelte | Change | Svelte |
| --- | ---: | ---: | ---: | ---: |
| Counter | 1.5 | 1.26 | -16.3% | 12.63 |
| Keyed list | 2.93 | 2.67 | -8.9% | 15.32 |
| 300 bindings | 11.66 | 2.46 | -78.9% | 16.71 |
| 50 children | 5.84 | 5.15 | -11.8% | 14.72 |
| Task list | 3.48 | 3.14 | -9.5% | 16.85 |
| 4 routes · Kit | 3.47 | 3.2 | -7.9% | 34.05 |

Zvelte shipped less raw JavaScript in 5 of 6 apps. The 50-child case used 54.31 KiB for Zvelte and 42.84 KiB for Svelte. After gzip the scripts occupied 5.15 KiB and 14.72 KiB respectively.

Each external script is counted once. HTML, CSS and inline scripts are excluded here. The output section includes every generated file. Shared helpers can reduce large bundles and add overhead to small ones.

| Median | Prior Zvelte | Zvelte | Zvelte Δ | Prior Svelte | Svelte |
| --- | --- | --- | --- | --- | --- |
| Save heading · ms | 175.27 | 30.33 | -82.7% | 60.49 | 58.39 |
| Start to button · ms | 59.5 | 61.3 | +3.0% | 690.58 | 801.49 |
| Unrelated grid click · µs | 29.35 | 5.75 | -80.4% | 23.38 | 30.22 |
| Change 300 cells · µs | 147.97 | 164.2 | +11.0% | 138.6 | 191.88 |
| Change 50 props · µs | 52.57 | 58.77 | +11.8% | 83.52 | 124.55 |
| One counter click · µs | 4.55 | 4.7 | +3.1% | 11.78 | 14.36 |
| Add a task · µs | 59.07 | 75.25 | +27.4% | 135.8 | 222.42 |
| Reverse 1,000 rows · ms | 20.15 | 25.63 | +27.2% | 55.26 | 73.49 |
| Build counter · ms | 2.1 | 3.1 | +47.9% | 585.29 | 878.37 |
| Build keyed list · ms | 2.41 | 3.38 | +40.5% | 584.04 | 825.03 |
| Build 300 bindings · ms | 5.27 | 5.62 | +6.7% | 686.78 | 969.84 |
| Build 50 children · ms | 6.61 | 7.2 | +9.0% | 724.53 | 1,201 |
| Build task list · ms | 2.58 | 3.87 | +50.1% | 614.57 | 973.62 |
| Build 4 routes · kit · ms | 3.28 | 4.8 | +46.4% | 3,235.18 | 4,842.83 |

Compared with the prior run, fresh-process build times increased on 6 of 6 apps for Zvelte and 6 of 6 for Svelte. The dev cache only lives inside the running Zvelte server. It cannot accelerate separate CLI launches.

> A negative change means fewer bytes or less time. Runs took place separately, so timing changes can include machine noise. The Svelte rerun gives context for that variation. An improvement in one interaction does not predict another. The heading edit includes detection, compilation, delivery and DOM observation. It cannot isolate compiler time or predict the cost of a script edit.

Inspect the [prior environment](baseline/python/environment.json), [prior files](baseline/python/assets.json), [prior grid probe](baseline/python/grid-probe.json) and [prior edit sessions](baseline/python/dev.json).

The [first optimization pass](baseline/intermediate/summary.csv) grouped scalar dependencies and introduced live updates. A separate multi-input test then exposed missed Python helper calls. The final pass recognizes selected pure Python helpers and caches the last rendered text. The table below keeps the intermediate run visible. Each cell shows Zvelte / Svelte. The runs are separate measurements with the same fixture inputs.

The final scripts added 181 to 239 bytes per app over the [first optimization pass](baseline/intermediate/assets.json). The size charts above compare the final scripts with the original Python build.

| Zvelte / Svelte | Original | First pass | Final |
| --- | --- | --- | --- |
| Save heading · ms | 175.27 / 60.49 | 28.75 / 93.48 | 30.33 / 58.39 |
| Unrelated grid click · µs | 29.35 / 23.38 | 6.37 / 32.45 | 5.75 / 30.22 |
| Change 300 cells · µs | 147.97 / 138.6 | 320.75 / 229.57 | 164.2 / 191.88 |
| One counter click · µs | 4.55 / 11.78 | 10.34 / 26.1 | 4.7 / 14.36 |
| Change 50 props · µs | 52.57 / 83.52 | 100.15 / 200.25 | 58.77 / 124.55 |
| Reverse 1,000 rows · ms | 20.15 / 55.26 | 24.2 / 66.48 | 25.63 / 73.49 |

On an increment of all 300 cells, the Zvelte text getter count was 300 originally, 300 after the [first pass](baseline/intermediate/grid-probe.json), and 0 in the final [DOM probe](data/grid-probe.json). Actual mutations were 300 in the final run. These counts describe DOM operations independently of timing variation.

## What does editing a task cost?

Both forms trim input, reject blanks and keep a live remaining count. Each cycle adds 100 records to one existing task, toggles the new records, reverses all 101 and deletes the additions. Both sides retained the same row elements through the reorder.

### Form and row actions

Microseconds per operation · 3 cycles per page · 10 pages per side

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Type and submit one task | µs | 75.25 (68.18 – 147.44) | 222.42 (179.32 – 303.71) | 10 |
| Toggle completion | µs | 30.5 (28.11 – 48.66) | 70.2 (64.63 – 107.06) | 10 |
| Reverse 101 records | µs | 455 (373.5 – 620) | 1,285 (1,057.5 – 2,163.5) | 10 |
| Remove one record | µs | 54.15 (41.19 – 87.18) | 220.85 (158.32 – 311.81) | 10 |

### Single update vs burst

Microseconds per click · two different flushing schedules

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Flush after each click | µs | 4.7 (4.05 – 5.77) | 14.36 (13.11 – 18.26) | 10 |
| Flush after 1,000 clicks | µs | 3.4 (3.19 – 4.09) | 5.68 (5.23 – 7.16) | 10 |

Zvelte compiles Python syntax to JavaScript with the local Rust compiler. Svelte uses reactive objects and a derived count. In the burst test, work may be batched until the last click. Both counters ended at 10,050. Neither timing measures screen refresh or a person typing.

The [fixture archive](data/fixtures.json) contains both input sets. The Python task list uses a compiled count over a filtered list. The Svelte derived value uses a counting loop. Both avoid allocating a filtered array for the count.

## How long does a build take?

Five client apps use Svelte with its official Vite plugin. The four-route site and the separate API test use SvelteKit. Zvelte uses its release binary throughout. The command measurements include process startup and the work each tool requires to deliver the app.

### Production build

10 fresh processes per side · warm caches · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 3.1 (2.34 – 4.66) | 878.37 (758.26 – 1,545.79) | 10 |
| Keyed list | ms | 3.38 (2.54 – 4.01) | 825.03 (669.89 – 892.62) | 10 |
| 300 bindings | ms | 5.62 (5.19 – 11.78) | 969.84 (886.35 – 1,144.61) | 10 |
| 50 children | ms | 7.2 (6.14 – 7.76) | 1,201 (1,007.31 – 1,559.84) | 10 |
| Task list | ms | 3.87 (3.27 – 4.61) | 973.62 (907.69 – 1,140.1) | 10 |
| 4 routes · Kit | ms | 4.8 (4 – 6.41) | 4,842.83 (4,424.48 – 6,999.53) | 10 |

### Peak build memory

6 separate builds per side · GNU time · peak RSS

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | MiB | 5.52 (5.38 – 5.56) | 225.16 (222.02 – 227.22) | 6 |
| Keyed list | MiB | 5.59 (5.47 – 5.62) | 229.85 (225.19 – 230.23) | 6 |
| 300 bindings | MiB | 6.26 (6.13 – 6.3) | 255.23 (252.58 – 256.75) | 6 |
| 50 children | MiB | 6.03 (5.95 – 6.17) | 255.25 (254.26 – 256.18) | 6 |
| Task list | MiB | 5.49 (5.41 – 5.53) | 235.39 (234 – 238.48) | 6 |
| 4 routes · Kit | MiB | 5.55 (5.53 – 5.67) | 417.64 (413.24 – 421) | 6 |

> The 51-component test imports 50 separate files into a root. Zvelte writes a standalone DOM bundle. Vite resolves and bundles modules and the Svelte runtime. The measured difference includes all of that work. It cannot predict a browser speedup.

### In-memory compilation

30 batches of 10 calls · mean time per component in each batch

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 0.0231 (0.0223 – 0.0314) | 1.19 (0.933 – 1.42) | 30 |
| Keyed list | ms | 0.133 (0.108 – 0.173) | 5.76 (3.92 – 7.24) | 30 |
| 300 bindings | ms | 1.47 (1.31 – 1.71) | 31.55 (29.29 – 37.42) | 30 |

### CPU time per build

10 processes per side · user plus system time

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 2.87 (2.17 – 4.42) | 1,281.62 (1,073.52 – 2,173.43) | 10 |
| Keyed list | ms | 3.13 (2.37 – 3.71) | 1,207.86 (952.99 – 1,285.92) | 10 |
| 300 bindings | ms | 5.32 (4.95 – 11.31) | 1,578.02 (1,439.4 – 1,901.39) | 10 |
| 50 children | ms | 6.95 (5.9 – 7.42) | 1,849.82 (1,532.5 – 2,419.96) | 10 |
| Task list | ms | 3.56 (3.07 – 4.33) | 1,393.48 (1,277.85 – 1,637.77) | 10 |
| 4 routes · Kit | ms | 4.56 (3.69 – 5.85) | 7,003.91 (6,251.06 – 9,721.09) | 10 |

The warm pass removes CLI startup and disk reads. Rust parses, validates and emits HTML and JS. Svelte generates client module code and metadata with imports left for a bundler. The grid contains 300 separate expressions. It stresses code generation even though it is a single file. Parallel CPU time can exceed elapsed time.

## What actually ships?

The inventory includes all generated site files. Small helper functions add fixed cost, while repeated component code can compress well. Compare both views before estimating transfer or parsing costs.

### Uncompressed output

All site files · sum of file sizes

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 3.62 | 32.2 | 1 |
| Keyed list | KiB | 8.39 | 39.44 | 1 |
| 300 bindings | KiB | 35.08 | 54.34 | 1 |
| 50 children | KiB | 56.34 | 44.86 | 1 |
| Task list | KiB | 10.57 | 44.16 | 1 |
| 4 routes · Kit | KiB | 13.28 | 92.78 | 1 |

### Compressed output

Same inventory · gzip level 9 per file

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 1.46 | 12.84 | 1 |
| Keyed list | KiB | 2.88 | 15.53 | 1 |
| 300 bindings | KiB | 2.74 | 17.06 | 1 |
| 50 children | KiB | 5.7 | 15.31 | 1 |
| Task list | KiB | 3.56 | 17.33 | 1 |
| 4 routes · Kit | KiB | 4.58 | 36.81 | 1 |

The 51-component app occupied 56.34 KiB in Zvelte and 44.86 KiB in Svelte before compression. With gzip those totals were 5.7 and 15.31 KiB. A small download can still leave more source for the browser to process.

> A 4-route total includes every prerendered page and shared chunk once. A visitor may fetch only some files. The browser tests used uncompressed localhost responses. Compressed sizes here are estimates of payload bytes, with no HTTP overhead.

## Which changes are expensive?

A synthetic click changes a scalar, all 300 grid values or all 50 child props. The isolated grid click changes only a second counter. These timings include microtask flushing and exclude forced layout and paint. Each observation summarizes five batches in a fresh page.

### Update work per click

10 contexts per side · microseconds · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Single counter | µs | 4.7 (4.05 – 5.77) | 14.36 (13.11 – 18.26) | 10 |
| Change 300 cells | µs | 164.2 (153.64 – 316.62) | 191.88 (169.09 – 328.59) | 10 |
| Leave 300 cells untouched | µs | 5.75 (4.73 – 11.3) | 30.22 (27.87 – 62.02) | 10 |
| Update 50 child props | µs | 58.77 (51.06 – 77.21) | 124.55 (92.09 – 186.53) | 10 |

### JavaScript heap

10 contexts · retained V8 heap after forced garbage collection

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Empty list after use | MiB | 1.34 (1.33 – 1.34) | 1.69 (1.68 – 1.69) | 10 |
| With 5,000 rows | MiB | 1.64 (1.64 – 1.64) | 3.64 (3.64 – 3.65) | 10 |
| Paired increase | MiB | 0.298 (0.297 – 0.311) | 1.96 (1.95 – 1.96) | 10 |

| Grid probe · one click outside timing | Zvelte | Svelte |
| --- | --- | --- |
| Unrelated click · text data reads | 0 | 0 |
| Unrelated click · DOM mutations | 0 | 0 |
| Grid increment · text data reads | 0 | 0 |
| Grid increment · DOM mutations | 300 | 300 |

An independent [DOM probe](data/grid-probe.json) counted reads through the text data getter and mutations inside the grid. Zvelte groups the 300 arithmetic expressions under the count key. Other expressions that call functions or read mutable objects still take a conservative path. Neither side rewrote cells during the unrelated update. Getter reads are only one kind of browser work.

Heap figures cover retained JavaScript memory and exclude native DOM and GPU memory.

Changing all 300 cells took 164.2 µs per click for Zvelte and 191.88 µs for Svelte. Updating only the second counter took 5.75 µs and 30.22 µs respectively. The list heap test uses integer keys and simple rows. Components with actions or local state can retain more memory.

> The middle 80% of full-grid timings overlap. The medians alone do not establish a consistent advantage.

The lower median switched sides between the first optimization pass and the final run. Svelte timings changed too. The DOM probe can verify fewer reads, but these runs cannot isolate the effect of that change on end-to-end timing.

## Did the same 1,000 rows survive?

Both templates use unique integer keys. The harness verifies the visible text and ID of every row after each step, then compares actual DOM objects. The results below include synchronous layout. They do not include screen presentation.

### Make and clear rows

10 contexts · median of 3 cycles per context

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Create 1,000 | ms | 24.39 (21.44 – 34.05) | 23.92 (22.81 – 28.66) | 10 |
| Clear 1,001 | ms | 2.56 (2.37 – 3.22) | 2.75 (2.41 – 3.39) | 10 |
| Create 5,000 | ms | 116.45 (110.69 – 161.11) | 121.5 (119.22 – 153.59) | 10 |
| Clear 5,000 | ms | 12.58 (11.58 – 15.48) | 13.76 (11.99 – 15.79) | 10 |

### Change an existing list

1,000 starting rows · forced layout after each action

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Increment an unrelated counter | ms | 0.285 (0.24 – 0.354) | 0.393 (0.339 – 0.456) | 10 |
| Append one row | ms | 1.27 (1.02 – 1.5) | 1.55 (1.23 – 1.86) | 10 |
| Reverse the list | ms | 25.63 (23.37 – 33.04) | 73.49 (69.83 – 88.96) | 10 |

| Existing nodes retained | Zvelte | Svelte |
| --- | --- | --- |
| Unrelated counter | 1,000 / 1,000 | 1,000 / 1,000 |
| Append | 1,000 / 1,000 | 1,000 / 1,000 |
| Reverse by key | 1,000 / 1,000 | 1,000 / 1,000 |

Creating 5,000 rows took 116.45 ms and 121.5 ms. Their p10–p90 intervals overlap. For reversing 1,000 existing rows the intervals were 23.37–33.04 ms and 69.83–88.96 ms.

> Both implementations passed a reference equality check for every original row on all three actions. A separate [browser test](checks/runtime.mjs) also checks focus, typed values, object replacement, row actions, nested components and slot updates in Zvelte. Moving many live nodes can cost more than discarding them. The benchmark includes forced layout.

## What the browser sees first

Ten fresh browser contexts per app, one local static server, uncompressed responses and no network throttling. The first button is a DOM marker, including the submit button on the task list. First contentful paint measures visible content. Neither establishes that event handlers are ready.

### First contentful paint

Browser paint timing · navigation start to FCP

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 66.1 (50.4 – 85.1) | 60.94 (55.64 – 84.25) | 10 |
| Keyed list | ms | 60.14 (57.47 – 81.94) | 67.29 (60.19 – 75.01) | 10 |
| 300 bindings | ms | 76.33 (72.75 – 141.88) | 82.68 (78.45 – 135.68) | 10 |
| 50 children | ms | 72.93 (63.7 – 115.05) | 78.53 (70.96 – 135.95) | 10 |
| Task list | ms | 75.93 (62.53 – 110.86) | 80.22 (70.15 – 106.93) | 10 |
| 4 routes · Kit | ms | 56.97 (53 – 76.77) | 70.93 (64.41 – 99.09) | 10 |

### First button in the DOM

Mutation observer · navigation start to DOM presence

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 44.38 (38.3 – 57.72) | 49.45 (45.02 – 69.81) | 10 |
| Keyed list | ms | 49.76 (44.98 – 65.38) | 55.49 (51.53 – 64.09) | 10 |
| 300 bindings | ms | 56.11 (50.09 – 96.92) | 63.6 (55.97 – 102.84) | 10 |
| 50 children | ms | 57.23 (51.7 – 94.32) | 65.85 (58.03 – 115.58) | 10 |
| Task list | ms | 58.34 (48.76 – 88.64) | 65.12 (58.45 – 87.71) | 10 |
| 4 routes · Kit | ms | 42.71 (39.89 – 53.35) | 46.71 (44.58 – 67.99) | 10 |

| Four-route site | Zvelte | SvelteKit |
| --- | --- | --- |
| HTML files checked | 4 | 4 |
| Root page requests | 2 | 12 |
| Original button retained | 10 of 10 | 10 of 10 |
| Counter on return after one click | 1 | 1 |

Both sites passed client navigation and retained the original prerendered button. The harness checked its click handler after startup. This demonstrates reuse on this page. FCP and button appearance do not measure hydration duration. Zvelte uses a shared root counter and Kit uses a shared layout. Both preserve the value across all four pages.

## Starting the app and editing it are different waits

Each session starts a server, opens the counter, clicks once, then changes the heading in the source file. Startup includes a local HTTP probe. The edit timer ends when the new text is present in Chromium.

### Development counter

8 fresh sessions per side · warm dependencies

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| First successful HTML response | ms | 7.99 (5.53 – 12.03) | 577.08 (538.84 – 609.93) | 8 |
| Button detected from startup | ms | 61.3 (54.97 – 64.91) | 801.49 (776.03 – 860.25) | 8 |
| Save to updated heading | ms | 30.33 (18.44 – 36.55) | 58.39 (51.87 – 65.9) | 8 |

| After editing | Zvelte | Svelte + Vite |
| --- | --- | --- |
| Full page loads | 0 in 8 edits | 0 in 8 edits |
| Counter still at 1 | 8 of 8 | 0 of 8 |

Rust Zvelte reuses parsed components when their source matches. This client-only heading edit can reuse generated JS with source maps disabled. EventSource sends the changed text to mounted nodes. Compatible CSS edits can also patch in place. Script and structural changes still reload the page. Vite uses its own HMR channel. The state result applies only to this edit. The 5 ms HTTP probe interval limits startup precision.

On this heading, the Zvelte median went from 175.27 ms to 30.33 ms. The Svelte median went from 60.49 ms to 58.39 ms. Both counters live in the edited component. Other component boundaries can yield different state retention.

Two separate, untimed checks cover [state and focus after text and style edits](checks/hot.mjs) and [cache reuse when one of 51 components changes](checks/incremental.mjs). The latter compares artifact modification times, node identity and recovery after a parse error.

## Development HTTP, measured separately

A Python client sent the same JSON and checked the sum of 128 integers on every response. Zvelte used its Python worker. SvelteKit used a JavaScript server route. The client opened a fresh local connection per POST. These results apply to the development stacks.

### Response time

8 batches × 100 requests per condition · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| 1 client · typical request | ms | 0.632 (0.532 – 0.724) | 2.54 (2.17 – 3.26) | 8 |
| 1 client · batch p95 | ms | 0.856 (0.754 – 1.04) | 3.6 (3.05 – 4.88) | 8 |
| 8 clients · typical request | ms | 7.01 (6.84 – 7.77) | 17.16 (16.05 – 20.22) | 8 |
| 8 clients · batch p95 | ms | 9.73 (9.22 – 10.71) | 20.58 (18.25 – 26.15) | 8 |

### Completed requests per second

Median batch rate · higher is better

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| 1 sequential client | req/s | 1,403.65 (1,216.84 – 1,642.36) | 364.65 (287.08 – 422.28) | 8 |
| 8 concurrent clients | req/s | 1,071.67 (965.79 – 1,100.52) | 447.21 (379.63 – 485.25) | 8 |

> The Rust server waits for socket readiness on Linux and reuses a buffered Python worker. Client overhead, HTTP parsing, serialization and development middleware are all included. The harness verified the sum on all 3,200 measured responses. Production throughput and language speed cannot be inferred from these short batches.

## What does a passing check mean?

Zvelte checks the component graph and template references. The Svelte checker also runs compiler, accessibility, CSS and language diagnostics. These commands have different responsibilities. The probes below show why comparing speed alone would be misleading.

### Component checks

4 launches per side · svelte-check with --no-tsconfig

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 2.24 (2.03 – 2.35) | 2,477.17 (2,459.15 – 2,525.41) | 4 |
| Keyed list | ms | 2.07 (1.87 – 2.29) | 2,631.98 (2,584.87 – 2,671.68) | 4 |
| 300 bindings | ms | 3.89 (3.42 – 4.18) | 3,039.68 (2,996.98 – 3,415.81) | 4 |
| 50 children | ms | 4.37 (4.04 – 4.4) | 3,090.92 (3,034.87 – 3,135.1) | 4 |
| Task list | ms | 2.71 (2.58 – 3.15) | 2,809.44 (2,668.82 – 3,045.34) | 4 |

### CPU time per check

4 launches · user plus system time

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 1.98 (1.78 – 2.1) | 4,452.9 (4,350.66 – 4,480.51) | 4 |
| Keyed list | ms | 1.88 (1.67 – 2.07) | 4,778.01 (4,573.93 – 4,818.51) | 4 |
| 300 bindings | ms | 3.62 (3.16 – 3.85) | 5,524.59 (5,352.23 – 6,268.63) | 4 |
| 50 children | ms | 4.12 (3.82 – 4.2) | 5,607.9 (5,462.7 – 5,745.35) | 4 |
| Task list | ms | 2.42 (2.3 – 2.86) | 5,084.53 (4,826.17 – 5,613.82) | 4 |

| Single-file probe | Zvelte check | svelte-check |
| --- | --- | --- |
| Valid control | Accepted | Accepted |
| Unknown template variable | Error | Accepted |
| Mismatched closing tag | Error | Error |
| Invalid script assignment | Error | Error |
| Clickable div without keyboard support | Accepted | Warning |
| Unused CSS selector | Accepted | Warning |

Accepted means the process exited successfully without a reported warning. The invalid assignment used Python syntax in Zvelte and JavaScript syntax in Svelte. With JS diagnostics enabled, the separate [checkJs probe](data/check-js.log) shows how Svelte diagnostics depend on configuration.

## What does the comparison cover?

The local Rust source includes a Python frontend compiler that is absent from the published Zvelte 0.6.0 wheel. All six Zvelte components use Python syntax, including the 50 child files. The Svelte side uses the official npm compiler and Vite plugin.

Adding a task took 75.25 µs in Zvelte and 222.42 µs in Svelte. The unrelated grid counter took 5.75 µs and 30.22 µs respectively. These gaps are fractions of a millisecond. The difference on a large list reversal was 47.86 ms including layout. Choose the workload closest to your app.

| Area | Zvelte Python frontend | Official Svelte |
| --- | --- | --- |
| Source | Python subset, templates and scoped CSS | Svelte 5 runes, JavaScript, templates and scoped CSS |
| Browser | Rust emits JavaScript ahead of time. No Python interpreter or RPC requests in these six apps. | Vite bundles compiled JavaScript and Svelte runtime code. |
| List strategy | Array replacement for the integer list and mutations for the task list. | Raw state for immutable list replacements and reactive objects for tasks. |
| Toolchain | RustPython parses UI scripts. The measured CLI binary is 5.15 MiB. | Svelte compiler, official Vite plugin and SvelteKit for routes. Dependency installation was excluded. |
| Limits | See [frontend support](../docs/PYTHON_FRONTEND.md) before moving existing Python code into a component. | The checker and development server do different work from their Zvelte counterparts. |

> The change section uses the previous Python fixtures. The older JavaScript-authored baseline used a different toolchain and is excluded.

## Scope and reproducibility

Ubuntu 26.04.1 LTS · 6.18.58.1-microsoft-standard-WSL2 · Intel(R) Core(TM) i5-10210U CPU @ 1.60GHz · 8 logical CPUs · 15.4 GiB visible memory.

Zvelte Python frontend (Rust source · CLI 0.6.0 · base 71dabaa + local changes) · Svelte 5.61.0 · Vite 8.4.2 · SvelteKit 3.5.2. Plugin 7.3.3, adapter-static 4.0.1, svelte-check 4.8.0, TypeScript 6.0.3, Node v22.24.0, npm 10.9.9, rustc 1.101.0 (4fe83d837 2026-12-22), Python 3.15.2, Playwright 1.66.0 and Chromium 160.0.8195.19.

Each paired CLI and browser round alternated the first tool. Tests used fresh processes or browser contexts after warm-ups. Median and p10–p90 describe observed samples. The ranges are descriptive and small differences can be noise. Sizes use binary units. All builds used minification, hashing and no source maps.

This is one WSL laptop and one browser. Mobile performance, production HTTP capacity, long-running memory behavior, real network conditions, full accessibility, security and ecosystem quality cannot be inferred from these results. The development endpoint compares entire stacks. It cannot rank Python against JavaScript.

See [source and binary hashes](data/environment.json) and [Chromium version](data/browser-meta.json). Open the [measurement protocol](METHOD.md), [reproduction guide](README.md), [fixture generator](fixtures.mjs) or [CSV summary](data/summary.csv). Raw data includes [process records](data/process.json), [compiler batches](data/warm.json), [memory](data/memory.json), [assets](data/assets.json), [browser samples](data/browser.json), [development edits](data/dev.json), [HTTP requests](data/rpc.json) and [diagnostics](data/diagnostics.json).

For implementation context see the [Zvelte DOM generator](../src/compiler/js_codegen.rs), [dev server](../src/devserver/server.rs), [project roadmap](../ROADMAP.md), [Svelte compiler API](https://svelte.dev/docs/svelte/svelte-compiler), [hydration API](https://svelte.dev/docs/svelte/imperative-component-api), [Svelte checker](https://svelte.dev/docs/cli/sv-check) and [static adapter](https://svelte.dev/docs/kit/adapter-static). All timings come from local runs.
