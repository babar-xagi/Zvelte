# Zvelte Python frontend vs official Svelte

[Interactive report](index.html) · [Methods](METHOD.md) · [Reproduce](README.md) · [CSV](data/summary.csv)

2026-12-28 · Zvelte Python frontend (Rust source · CLI 0.7.0 · after v0.7.0 · 47d8cfc) · Svelte 5.61.0 · Vite 8.4.2 · SvelteKit 3.5.2

Zvelte had shorter builds on 6 of 6 apps and smaller gzip totals on 6 of 6. The unrelated grid update took 6.95 µs in Zvelte and 40.15 µs in Svelte. Full-grid timing ranges overlapped. Both retained all 1,000 keyed rows.

Tables give medians with the 10th–90th percentile range in parentheses. Each n counts observations per tool. Sizes are measured once. Kit means SvelteKit on the Svelte side.

- **Build · task list** — Zvelte 3.62 ms, Svelte 1,140.12 ms.

- **Reverse · 1,000 rows** — Zvelte 43.69 ms, Svelte 109.66 ms.

- **Save to updated DOM** — Zvelte 23.38 ms, Svelte 50.91 ms.

## Where does each frontend save time?

Each row compares the same action in ten fresh Chromium contexts per tool. Bar length shows how much lower the smaller median was, relative to the larger one. The direction count shows how often that side took less time in paired rounds. Overlapping p10–p90 ranges warrant caution.

| Operation | Zvelte | Svelte | Lower median | Paired rounds lower | P10–P90 overlap |
|---|---:|---:|---|---:|---|
| Increment once | 5.36 µs | 17.17 µs | Zvelte 68.8% | 10/10 | separate |
| Burst · per click | 4.98 µs | 7.97 µs | Zvelte 37.5% | 10/10 | overlap |
| Update 300 cells | 179.15 µs | 209.85 µs | Zvelte 14.6% | 10/10 | overlap |
| Unrelated grid update | 6.95 µs | 40.15 µs | Zvelte 82.7% | 10/10 | separate |
| Update 50 child props | 62.78 µs | 112.85 µs | Zvelte 44.4% | 10/10 | overlap |
| Add a task | 92.5 µs | 242.85 µs | Zvelte 61.9% | 10/10 | separate |
| Toggle a task | 34.8 µs | 89.52 µs | Zvelte 61.1% | 10/10 | separate |
| Reverse 101 tasks | 475 µs | 1,540 µs | Zvelte 69.2% | 10/10 | separate |
| Remove a task | 56.77 µs | 278.05 µs | Zvelte 79.6% | 10/10 | separate |
| Create 1,000 rows | 34.93 ms | 33.79 ms | Svelte 3.2% | 5/10 | overlap |
| Append one row | 1.55 ms | 2.52 ms | Zvelte 38.4% | 10/10 | overlap |
| Reverse 1,000 rows | 43.69 ms | 109.66 ms | Zvelte 60.2% | 10/10 | separate |
| Unrelated list update | 0.34 ms | 0.525 ms | Zvelte 35.2% | 9/10 | overlap |
| Clear 1,001 rows | 3.66 ms | 4.85 ms | Zvelte 24.6% | 7/10 | overlap |
| Create 5,000 rows | 176.43 ms | 204.18 ms | Zvelte 13.6% | 7/10 | overlap |
| Clear 5,000 rows | 18.53 ms | 18.6 ms | Zvelte 0.4% | 7/10 | overlap |

> The first nine rows measure event handling and DOM updates without forcing layout. The last seven include a layout read. The gap chart always uses medians. Use the detailed charts below for units and ranges. No single score is computed.

## What changed after the 0.7.0 frontend?

The [previous build](baseline/v070/summary.csv) used the same 140 inputs. Its 43 Rust and JavaScript source hashes match tag v0.7.0. It was measured before the version bump and reports CLI 0.6.0. The latest build uses post-release Rust source. The script-edit section also tests the actual PyPI wheel.

Changing all 300 grid cells took 164.2 µs previously and 179.15 µs now. The Svelte medians were 191.88 and 209.85 µs. Unrelated clicks read 0 grid text values before and 0 now.

The Rust compiler now emits one loop for adjacent arithmetic elements with the same structure, keeps one text node per element and shares setup for simple display components. It can also skip work for unchanged nested fields and derived inputs. The [nested-state check](checks/dependencies.mjs) covers correctness outside the timing runs.

### Generated JavaScript (KiB)

| App | Prior Zvelte | Zvelte | Change | Svelte |
| --- | ---: | ---: | ---: | ---: |
| Counter | 3.36 | 3.18 | -5.3% | 31.93 |
| Keyed list | 8.14 | 7.96 | -2.2% | 39.17 |
| 300 bindings | 34.71 | 4.42 | -87.3% | 53.89 |
| 50 children | 54.31 | 30.81 | -43.3% | 42.84 |
| Task list | 9.89 | 9.71 | -1.8% | 43.42 |
| 4 routes · Kit | 11.13 | 10.96 | -1.6% | 85.71 |

### JavaScript after gzip (KiB)

| App | Prior Zvelte | Zvelte | Change | Svelte |
| --- | ---: | ---: | ---: | ---: |
| Counter | 1.26 | 1.19 | -5.5% | 12.63 |
| Keyed list | 2.67 | 2.61 | -2.2% | 15.32 |
| 300 bindings | 2.46 | 1.51 | -38.4% | 16.71 |
| 50 children | 5.15 | 3.77 | -26.7% | 14.72 |
| Task list | 3.14 | 3.08 | -2.2% | 16.85 |
| 4 routes · Kit | 3.2 | 3.13 | -1.9% | 34.05 |

Zvelte shipped less raw JavaScript in 6 of 6 apps. The 50-child case used 30.81 KiB for Zvelte and 42.84 KiB for Svelte. After gzip the scripts occupied 3.77 KiB and 14.72 KiB respectively.

Each external script is counted once. HTML, CSS and inline scripts are excluded here. The output section includes every generated file. Shared helpers can reduce large bundles and add overhead to small ones.

| Median | Prior Zvelte | Zvelte | Zvelte Δ | Prior Svelte | Svelte |
| --- | --- | --- | --- | --- | --- |
| Save heading · ms | 30.33 | 23.38 | -22.9% | 58.39 | 50.91 |
| Start to button · ms | 61.3 | 71.49 | +16.6% | 801.49 | 1,014.64 |
| Unrelated grid click · µs | 5.75 | 6.95 | +20.9% | 30.22 | 40.15 |
| Change 300 cells · µs | 164.2 | 179.15 | +9.1% | 191.88 | 209.85 |
| Change 50 props · µs | 58.77 | 62.78 | +6.8% | 124.55 | 112.85 |
| One counter click · µs | 4.7 | 5.36 | +14.2% | 14.36 | 17.17 |
| Add a task · µs | 75.25 | 92.5 | +22.9% | 222.42 | 242.85 |
| Reverse 1,000 rows · ms | 25.63 | 43.69 | +70.5% | 73.49 | 109.66 |
| Build counter · ms | 3.1 | 2.79 | -9.9% | 878.37 | 880.8 |
| Build keyed list · ms | 3.38 | 3.36 | -0.8% | 825.03 | 941.98 |
| Build 300 bindings · ms | 5.62 | 4.81 | -14.3% | 969.84 | 1,123.87 |
| Build 50 children · ms | 7.2 | 7.19 | -0.2% | 1,201 | 1,348.4 |
| Build task list · ms | 3.87 | 3.62 | -6.4% | 973.62 | 1,140.12 |
| Build 4 routes · kit · ms | 4.8 | 5.25 | +9.4% | 4,842.83 | 5,791.62 |

Compared with the prior run, fresh-process build times increased on 1 of 6 apps for Zvelte and 6 of 6 for Svelte. The dev cache only lives inside the running Zvelte server. It cannot accelerate separate CLI launches.

> A negative change means fewer bytes or less time. Runs took place separately, so timing changes can include machine noise. The Svelte rerun gives context for that variation. An improvement in one interaction does not predict another. The heading edit includes detection, compilation, delivery and DOM observation. It cannot isolate compiler time or predict the cost of a script edit.

Inspect the [prior environment](baseline/v070/environment.json), [prior files](baseline/v070/assets.json), [prior grid probe](baseline/v070/grid-probe.json) and [prior edit sessions](baseline/v070/dev.json).

Direct release check · In a separate run we rotated the PyPI wheel, Rust checkout and Svelte through all six execution orders twice. All three used the same Chromium process with fresh contexts. The wheel generated byte-identical grid and child files to the archived baseline. Values below are µs per click, with p10–p90 in parentheses.

### Direct comparison with PyPI 0.7.0

12 fresh contexts per tool and app · synthetic clicks

| Workload | Unit | Wheel | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Change all 300 cells · source beat wheel 10/12 | µs | 190.43 (145.97 – 309.69) | 148.35 (115.83 – 238.63) | 203.15 (167.9 – 333.99) | 12 |
| Unrelated grid click · source beat wheel 8/12 | µs | 5.95 (5.02 – 9.64) | 6.85 (4.4 – 8.78) | 38.67 (27.01 – 53.37) | 12 |
| Change 50 props · source beat wheel 9/12 | µs | 62.4 (48.8 – 83.69) | 48.48 (41.28 – 78.91) | 118.28 (88.39 – 183) | 12 |

> These [72 observations](data/release-comparison.json) are separate from the main charts and CSV. Each count shows how often the Rust checkout took less time than the wheel. The timings include synthetic clicks and DOM work without forced layout or paint.

For older experiments, see the [original Python baseline](baseline/python/summary.csv) and [intermediate run](baseline/intermediate/summary.csv). Neither is pooled with the current samples.

## What does editing a task cost?

Both forms trim input, reject blanks and keep a live remaining count. Each cycle adds 100 records to one existing task, toggles the new records, reverses all 101 and deletes the additions. Both sides retained the same row elements through the reorder.

### Form and row actions

Microseconds per operation · 3 cycles per page · 10 pages per side

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Type and submit one task | µs | 92.5 (82.19 – 127.9) | 242.85 (181.2 – 476.24) | 10 |
| Toggle completion | µs | 34.8 (28.49 – 60.19) | 89.52 (68.16 – 144.3) | 10 |
| Reverse 101 records | µs | 475 (413 – 634.5) | 1,540 (1,232.5 – 2,992) | 10 |
| Remove one record | µs | 56.77 (44.04 – 80.77) | 278.05 (181.94 – 419.74) | 10 |

### Single update vs burst

Microseconds per click · two different flushing schedules

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Flush after each click | µs | 5.36 (3.47 – 8.96) | 17.17 (13.45 – 31.39) | 10 |
| Flush after 1,000 clicks | µs | 4.98 (3.35 – 7.18) | 7.97 (5.42 – 12.21) | 10 |

Zvelte compiles Python syntax to JavaScript with the local Rust compiler. Svelte uses reactive objects and a derived count. In the burst test, work may be batched until the last click. Both counters ended at 10,050. Neither timing measures screen refresh or a person typing.

The [fixture archive](data/fixtures.json) contains both input sets. The Python task list uses a compiled count over a filtered list. The Svelte derived value uses a counting loop. Both avoid allocating a filtered array for the count.

## How long does a build take?

Five client apps use Svelte with its official Vite plugin. The four-route site and the separate API test use SvelteKit. Zvelte uses its release binary throughout. The command measurements include process startup and the work each tool requires to deliver the app.

### Production build

10 fresh processes per side · warm caches · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 2.79 (2.39 – 3.51) | 880.8 (662.83 – 1,495.8) | 10 |
| Keyed list | ms | 3.36 (3.2 – 5.16) | 941.98 (665.06 – 1,318.95) | 10 |
| 300 bindings | ms | 4.81 (3.99 – 7.56) | 1,123.87 (830.89 – 1,766.53) | 10 |
| 50 children | ms | 7.19 (5.41 – 10.11) | 1,348.4 (957.47 – 1,893.68) | 10 |
| Task list | ms | 3.62 (2.97 – 5.39) | 1,140.12 (774.44 – 1,592.53) | 10 |
| 4 routes · Kit | ms | 5.25 (3.64 – 6.94) | 5,791.62 (4,294.34 – 8,696.85) | 10 |

### Peak build memory

6 separate builds per side · GNU time · peak RSS

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | MiB | 5.6 (5.47 – 5.78) | 226.3 (220.93 – 230.16) | 6 |
| Keyed list | MiB | 5.59 (5.41 – 5.63) | 228.83 (226.35 – 230.87) | 6 |
| 300 bindings | MiB | 6.35 (6.23 – 6.38) | 254.11 (253.03 – 256.42) | 6 |
| 50 children | MiB | 5.95 (5.93 – 6.06) | 255.68 (254.47 – 256.9) | 6 |
| Task list | MiB | 5.61 (5.48 – 5.75) | 237.24 (233.3 – 240.48) | 6 |
| 4 routes · Kit | MiB | 5.71 (5.53 – 5.77) | 417.01 (412.88 – 420.47) | 6 |

> The 51-component test imports 50 separate files into a root. Zvelte writes a standalone DOM bundle. Vite resolves and bundles modules and the Svelte runtime. The measured difference includes all of that work. It cannot predict a browser speedup.

### In-memory compilation

30 batches of 10 calls · mean time per component in each batch

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 0.018 (0.0173 – 0.0217) | 1.32 (1.11 – 1.62) | 30 |
| Keyed list | ms | 0.117 (0.101 – 0.161) | 5.22 (3.64 – 7.05) | 30 |
| 300 bindings | ms | 2.26 (1.87 – 2.71) | 51.56 (42.7 – 67.75) | 30 |

### CPU time per build

10 processes per side · user plus system time

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 2.55 (2.2 – 3.26) | 1,220.69 (932.04 – 1,943.1) | 10 |
| Keyed list | ms | 3.15 (2.99 – 4.87) | 1,301.24 (925.25 – 1,758.66) | 10 |
| 300 bindings | ms | 4.62 (3.76 – 7.33) | 1,807.48 (1,342.4 – 2,789.38) | 10 |
| 50 children | ms | 6.96 (5.21 – 9.84) | 2,064.5 (1,424.6 – 2,742.29) | 10 |
| Task list | ms | 3.39 (2.79 – 5.06) | 1,546.97 (1,070.25 – 2,178.86) | 10 |
| 4 routes · Kit | ms | 4.67 (3.46 – 6.58) | 7,940.46 (6,055.2 – 11,505.91) | 10 |

The warm pass removes CLI startup and disk reads. Rust parses, validates and emits HTML and JS. Svelte generates client module code and metadata with imports left for a bundler. The grid contains 300 separate expressions. It stresses code generation even though it is a single file. Parallel CPU time can exceed elapsed time.

## What actually ships?

The inventory includes all generated site files. Small helper functions add fixed cost, while repeated component code can compress well. Compare both views before estimating transfer or parsing costs.

### Uncompressed output

All site files · sum of file sizes

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 3.44 | 32.2 | 1 |
| Keyed list | KiB | 8.21 | 39.44 | 1 |
| 300 bindings | KiB | 4.79 | 54.34 | 1 |
| 50 children | KiB | 32.84 | 44.86 | 1 |
| Task list | KiB | 10.39 | 44.16 | 1 |
| 4 routes · Kit | KiB | 13.1 | 92.78 | 1 |

### Compressed output

Same inventory · gzip level 9 per file

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 1.39 | 12.84 | 1 |
| Keyed list | KiB | 2.82 | 15.53 | 1 |
| 300 bindings | KiB | 1.79 | 17.06 | 1 |
| 50 children | KiB | 4.32 | 15.31 | 1 |
| Task list | KiB | 3.49 | 17.33 | 1 |
| 4 routes · Kit | KiB | 4.5 | 36.81 | 1 |

The 51-component app occupied 32.84 KiB in Zvelte and 44.86 KiB in Svelte before compression. With gzip those totals were 4.32 and 15.31 KiB. A small download can still leave more source for the browser to process.

> A 4-route total includes every prerendered page and shared chunk once. A visitor may fetch only some files. The browser tests used uncompressed localhost responses. Compressed sizes here are estimates of payload bytes, with no HTTP overhead.

## Which changes are expensive?

A synthetic click changes a scalar, all 300 grid values or all 50 child props. The isolated grid click changes only a second counter. These timings include microtask flushing and exclude forced layout and paint. Each observation summarizes five batches in a fresh page.

### Update work per click

10 contexts per side · microseconds · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Single counter | µs | 5.36 (3.47 – 8.96) | 17.17 (13.45 – 31.39) | 10 |
| Change 300 cells | µs | 179.15 (142.72 – 244.32) | 209.85 (180.29 – 424.67) | 10 |
| Leave 300 cells untouched | µs | 6.95 (5.21 – 9.25) | 40.15 (32.83 – 73.62) | 10 |
| Update 50 child props | µs | 62.78 (42.41 – 109.71) | 112.85 (93.64 – 308.03) | 10 |

### JavaScript heap

10 contexts · retained V8 heap after forced garbage collection

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Empty list after use | MiB | 1.33 (1.33 – 1.34) | 1.68 (1.68 – 1.69) | 10 |
| With 5,000 rows | MiB | 1.64 (1.64 – 1.69) | 3.64 (3.64 – 3.64) | 10 |
| Paired increase | MiB | 0.307 (0.299 – 0.359) | 1.96 (1.95 – 1.96) | 10 |

| Grid probe · one click outside timing | Zvelte | Svelte |
| --- | --- | --- |
| Unrelated click · text data reads | 0 | 0 |
| Unrelated click · DOM mutations | 0 | 0 |
| Grid increment · text data reads | 0 | 0 |
| Grid increment · DOM mutations | 300 | 300 |

An independent [DOM probe](data/grid-probe.json) counted reads through the text data getter and mutations inside the grid. Zvelte groups the 300 arithmetic expressions under the count key. Other expressions that call functions or read mutable objects still take a conservative path. Neither side rewrote cells during the unrelated update. Getter reads are only one kind of browser work.

Heap figures cover retained JavaScript memory and exclude native DOM and GPU memory.

Changing all 300 cells took 179.15 µs per click for Zvelte and 209.85 µs for Svelte. Updating only the second counter took 6.95 µs and 40.15 µs respectively. The list heap test uses integer keys and simple rows. Components with actions or local state can retain more memory.

> The middle 80% of full-grid timings overlap. The medians alone do not establish a consistent advantage.

## Did the same 1,000 rows survive?

Both templates use unique integer keys. The harness verifies the visible text and ID of every row after each step, then compares actual DOM objects. The results below include synchronous layout. They do not include screen presentation.

### Make and clear rows

10 contexts · median of 3 cycles per context

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Create 1,000 | ms | 34.93 (20.95 – 61.18) | 33.79 (26.11 – 56.05) | 10 |
| Clear 1,001 | ms | 3.66 (2.65 – 5.24) | 4.85 (3.24 – 6.64) | 10 |
| Create 5,000 | ms | 176.43 (118.71 – 223.47) | 204.18 (135.38 – 301.49) | 10 |
| Clear 5,000 | ms | 18.53 (11.73 – 23.58) | 18.6 (13.78 – 31.19) | 10 |

### Change an existing list

1,000 starting rows · forced layout after each action

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Increment an unrelated counter | ms | 0.34 (0.292 – 0.586) | 0.525 (0.401 – 0.686) | 10 |
| Append one row | ms | 1.55 (1.22 – 2.38) | 2.52 (1.67 – 3.32) | 10 |
| Reverse the list | ms | 43.69 (22.7 – 69.02) | 109.66 (77.88 – 185.52) | 10 |

| Existing nodes retained | Zvelte | Svelte |
| --- | --- | --- |
| Unrelated counter | 1,000 / 1,000 | 1,000 / 1,000 |
| Append | 1,000 / 1,000 | 1,000 / 1,000 |
| Reverse by key | 1,000 / 1,000 | 1,000 / 1,000 |

Creating 5,000 rows took 176.43 ms and 204.18 ms. Their p10–p90 intervals overlap. For reversing 1,000 existing rows the intervals were 22.7–69.02 ms and 77.88–185.52 ms.

> Both implementations passed a reference equality check for every original row on all three actions. A separate [browser test](checks/runtime.mjs) also checks focus, typed values, object replacement, row actions, nested components and slot updates in Zvelte. Moving many live nodes can cost more than discarding them. The benchmark includes forced layout.

## What the browser sees first

Ten fresh browser contexts per app, one local static server, uncompressed responses and no network throttling. The first button is a DOM marker, including the submit button on the task list. First contentful paint measures visible content. Neither establishes that event handlers are ready.

### First contentful paint

Browser paint timing · navigation start to FCP

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 69.49 (56.7 – 111.57) | 84.3 (58.36 – 147.96) | 10 |
| Keyed list | ms | 78.6 (64.98 – 113.72) | 85.92 (63.38 – 119.26) | 10 |
| 300 bindings | ms | 94.6 (79.77 – 117.88) | 93.72 (85 – 123.42) | 10 |
| 50 children | ms | 77.14 (70.38 – 118.08) | 92.09 (76.86 – 154.14) | 10 |
| Task list | ms | 78.67 (72.13 – 104.78) | 92.41 (77.95 – 115.34) | 10 |
| 4 routes · Kit | ms | 63.11 (51.3 – 94.38) | 75.45 (63.08 – 121.62) | 10 |

### First button in the DOM

Mutation observer · navigation start to DOM presence

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 52.75 (45.43 – 94.19) | 71.79 (48.69 – 127.21) | 10 |
| Keyed list | ms | 67.31 (48.33 – 89.95) | 76.07 (53.86 – 104.57) | 10 |
| 300 bindings | ms | 67.66 (53.86 – 88.54) | 70.44 (62.8 – 96.45) | 10 |
| 50 children | ms | 63.23 (55.22 – 100.3) | 80.06 (66.71 – 127.06) | 10 |
| Task list | ms | 59.51 (47.76 – 88.68) | 77.36 (62.64 – 97.33) | 10 |
| 4 routes · Kit | ms | 47.81 (36.95 – 71.74) | 54.02 (42.07 – 73.98) | 10 |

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
| First successful HTML response | ms | 12.35 (8.33 – 14.75) | 690.91 (582.17 – 850.66) | 8 |
| Button detected from startup | ms | 71.49 (66.9 – 114.34) | 1,014.64 (860.11 – 1,417.64) | 8 |
| Save to updated heading | ms | 23.38 (13.58 – 34.85) | 50.91 (44.53 – 63.99) | 8 |

| After editing | Zvelte | Svelte + Vite |
| --- | --- | --- |
| Full page loads | 0 in 8 edits | 0 in 8 edits |
| Counter still at 1 | 8 of 8 | 0 of 8 |

Rust Zvelte reuses parsed components when their source matches. This client-only heading edit can reuse generated JS with source maps disabled. EventSource sends the changed text to mounted nodes. Compatible CSS edits can also patch in place. The separate script test checks function replacement. Structural changes still reload the page. Vite uses its own HMR channel. The state result applies only to this edit. The 5 ms HTTP probe interval limits startup precision.

On this heading, the Zvelte median went from 30.33 ms to 23.38 ms. The Svelte median went from 58.39 ms to 50.91 ms. Both counters live in the edited component. Other component boundaries can yield different state retention.

Two separate, untimed checks cover [state and focus after text and style edits](checks/hot.mjs) and [cache reuse when one of 51 components changes](checks/incremental.mjs). The latter compares artifact modification times, node identity and recovery after a parse error.

## Does the new handler keep the old state?

In a separate counter, the step function controls both the visible step and the click handler. After one click we changed its return value from 1 to 3. The timer ends when the new step appears. A second click must add exactly three. Each side ran eight sessions after a discarded pair.

### Save to visible change

Current source versus Svelte · separate sets of 8 sessions

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Text edit · heading | ms | 23.38 (13.58 – 34.85) | 50.91 (44.53 – 63.99) | 8 |
| Script edit · step function | ms | 23.21 (11.97 – 33.33) | 42.62 (38.71 – 52.57) | 8 |

### Script edit across runs

Each row compares the two tools within one run · milliseconds

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Prior pair · PyPI 0.7.0 and Svelte | ms | 148.27 (139.17 – 167.89) | 50.57 (39.76 – 67.08) | 8 |
| Latest pair · source and Svelte | ms | 23.21 (11.97 – 33.33) | 42.62 (38.71 – 52.57) | 8 |

| Script edit | Page loads | Count kept | Same button | Correct next click |
| --- | --- | --- | --- | --- |
| PyPI 0.7.0 | 8 | 0 / 8 | 0 / 8 | 8 / 8 |
| Svelte · earlier pair | 0 | 0 / 8 | 0 / 8 | 8 / 8 |
| Current source | 0 | 8 / 8 | 8 / 8 | 8 / 8 |
| Svelte · latest pair | 0 | 0 / 8 | 0 / 8 | 8 / 8 |

The installed Zvelte wheel took 148.27 ms. The post-release Rust build took 23.21 ms. Svelte measured 50.57 ms and 42.62 ms in the corresponding pairs. Inspect [wheel samples](data/released-script-edits.json) and [source samples](data/script-edits.json).

> The new dev server replaces compatible Python function bodies through a versioned script. This test keeps the state declaration, handler signature and template fixed. State schema, lifecycle, SSR or backend changes can still reload the page. An independent test covers focus, form values and worker replacement.

## Development HTTP, measured separately

A Python client sent the same JSON and checked the sum of 128 integers on every response. Zvelte used its Python worker. SvelteKit used a JavaScript server route. The client opened a fresh local connection per POST. These results apply to the development stacks.

### Response time

8 batches × 100 requests per condition · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| 1 client · typical request | ms | 0.449 (0.401 – 0.517) | 2.09 (2.03 – 2.14) | 8 |
| 1 client · batch p95 | ms | 0.59 (0.508 – 0.689) | 2.71 (2.36 – 2.98) | 8 |
| 8 clients · typical request | ms | 6.33 (5.88 – 7.21) | 15.24 (14.59 – 16.69) | 8 |
| 8 clients · batch p95 | ms | 8.51 (7.56 – 9.78) | 19.47 (17.05 – 22.35) | 8 |

### Completed requests per second

Median batch rate · higher is better

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| 1 sequential client | req/s | 1,924.86 (1,636.44 – 2,190.52) | 449.22 (425.81 – 463.38) | 8 |
| 8 concurrent clients | req/s | 1,182.15 (1,063.32 – 1,297.83) | 488.46 (456.78 – 524.29) | 8 |

> The Rust server waits for socket readiness on Linux and reuses a buffered Python worker. Client overhead, HTTP parsing, serialization and development middleware are all included. The harness verified the sum on all 3,200 measured responses. Production throughput and language speed cannot be inferred from these short batches.

## What does a passing check mean?

Zvelte checks the component graph and template references. The Svelte checker also runs compiler, accessibility, CSS and language diagnostics. These commands have different responsibilities. The probes below show why comparing speed alone would be misleading.

### Component checks

4 launches per side · svelte-check with --no-tsconfig

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 2.17 (1.82 – 2.44) | 3,056.14 (2,281 – 3,970.34) | 4 |
| Keyed list | ms | 2.86 (1.98 – 3.46) | 3,272.02 (2,317.18 – 4,604.85) | 4 |
| 300 bindings | ms | 3.79 (3.42 – 4.79) | 3,939.31 (3,055.79 – 6,148.66) | 4 |
| 50 children | ms | 4.7 (3.86 – 5.77) | 4,199.61 (3,089.08 – 6,033.2) | 4 |
| Task list | ms | 2.14 (2.1 – 2.49) | 3,065.95 (2,463.72 – 4,000.16) | 4 |

### CPU time per check

4 launches · user plus system time

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 1.97 (1.63 – 2.22) | 5,352.45 (4,062.62 – 6,514.94) | 4 |
| Keyed list | ms | 2.57 (1.78 – 3.14) | 5,539.55 (4,073.75 – 7,869.38) | 4 |
| 300 bindings | ms | 3.54 (3.17 – 4.49) | 6,809.24 (5,436.29 – 10,379.23) | 4 |
| 50 children | ms | 4.39 (3.68 – 5.49) | 7,025.11 (5,408.02 – 9,818.6) | 4 |
| Task list | ms | 1.94 (1.91 – 2.21) | 5,501.43 (4,422.35 – 6,962.89) | 4 |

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

The Python frontend shipped in version 0.7.0. These results use newer compiler and development server changes from the Rust checkout. All six Zvelte apps use Python syntax, including the 50 child files in the component tree. The Svelte side uses the official npm compiler and Vite plugin.

Adding a task took 92.5 µs in Zvelte and 242.85 µs in Svelte. The unrelated grid counter took 6.95 µs and 40.15 µs respectively. These gaps are fractions of a millisecond. The difference on a large list reversal was 65.97 ms including layout. Choose the workload closest to your app.

| Area | Zvelte Python frontend | Official Svelte |
| --- | --- | --- |
| Source | Python subset, templates and scoped CSS | Svelte 5 runes, JavaScript, templates and scoped CSS |
| Browser | Rust emits JavaScript ahead of time. No Python interpreter or RPC requests in these six apps. | Vite bundles compiled JavaScript and Svelte runtime code. |
| List strategy | Array replacement for the integer list and mutations for the task list. | Raw state for immutable list replacements and reactive objects for tasks. |
| Toolchain | RustPython parses UI scripts. The measured CLI binary is 5.18 MiB. | Svelte compiler, official Vite plugin and SvelteKit for routes. Dependency installation was excluded. |
| Limits | See [frontend support](../docs/PYTHON_FRONTEND.md) before moving existing Python code into a component. | The checker and development server do different work from their Zvelte counterparts. |

> The change section uses the previous Python fixtures. The older JavaScript-authored baseline used a different toolchain and is excluded.

## Scope and reproducibility

Ubuntu 26.04.1 LTS · 6.18.58.1-microsoft-standard-WSL2 · Intel(R) Core(TM) i5-10210U CPU @ 1.60GHz · 8 logical CPUs · 15.4 GiB visible memory.

Zvelte Python frontend (Rust source · CLI 0.7.0 · after v0.7.0 · 47d8cfc) · Svelte 5.61.0 · Vite 8.4.2 · SvelteKit 3.5.2. Plugin 7.3.3, adapter-static 4.0.1, svelte-check 4.8.0, TypeScript 6.0.3, Node v22.24.0, npm 10.9.9, rustc 1.101.0 (4fe83d837 2026-12-22), Python 3.15.2, Playwright 1.66.0 and Chromium 160.0.8195.19.

Each paired CLI and browser round alternated the first tool. Tests used fresh processes or browser contexts after warm-ups. Median and p10–p90 describe observed samples. The ranges are descriptive and small differences can be noise. Sizes use binary units. All builds used minification, hashing and no source maps.

Another compilation was observed on the WSL host during part of the main run. CPU contention and changing clock speeds can affect either side. This is one WSL laptop and one browser. Mobile performance, production HTTP capacity, long-running memory behavior, real network conditions, full accessibility, security and ecosystem quality cannot be inferred from these results. The development endpoint compares entire stacks. It cannot rank Python against JavaScript.

See [source and binary hashes](data/environment.json) and [Chromium version](data/browser-meta.json). Open the [measurement protocol](METHOD.md), [reproduction guide](README.md), [fixture generator](fixtures.mjs) or [CSV summary](data/summary.csv). Raw data includes [process records](data/process.json), [compiler batches](data/warm.json), [memory](data/memory.json), [assets](data/assets.json), [browser samples](data/browser.json), [development edits](data/dev.json), [HTTP requests](data/rpc.json) and [diagnostics](data/diagnostics.json).

For implementation context see the [Zvelte DOM generator](../src/compiler/js_codegen.rs), [dev server](../src/devserver/server.rs), [project roadmap](../ROADMAP.md), [Svelte compiler API](https://svelte.dev/docs/svelte/svelte-compiler), [hydration API](https://svelte.dev/docs/svelte/imperative-component-api), [Svelte checker](https://svelte.dev/docs/cli/sv-check) and [static adapter](https://svelte.dev/docs/kit/adapter-static). All timings come from local runs.
