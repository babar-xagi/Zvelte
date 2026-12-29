# Zig Zvelte vs Bun + Svelte

2026-12-29 · Zig 0.17.1 · Bun 1.5.0 · Svelte 5.61.0 · Vite 8.4.2 · SvelteKit 3.5.2

[Offline charts](index.html) · [Method and reproduction](README.md) · [CSV](data/summary.csv)

Zig Zvelte had the lowest median build time on 6 of 6 apps. Both tools kept all 1,000 rows during reversal. An unrelated click caused zero grid mutations in either app.

Zig Zvelte had the lower median for updating all 300 cells (116.13 vs 160.75 µs). The P10–P90 ranges overlap.

Bun + Svelte had the lower median for creating 1,000 rows (20.06 vs 21.43 ms). The P10–P90 ranges overlap.

Zig Zvelte had the lower median for updating a function (33.23 vs 90.64 ms).

Values are medians. Parentheses give p10–p90. Each workload is separate. Smaller values mean less time, fewer bytes or less measured memory.

## UI updates

Each test runs in Chromium. Bun runs Vite for Svelte development and production builds. There is no Bun or Python process in the timed browser update path. Synthetic clicks include microtask flushing and exclude forced layout and paint.

### Reactive state

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| One counter click | µs | 7.89 (5.70–9.06) | 24.16 (18.93–32.86) | 12 |
| Burst · per click | µs | 3.70 (3.03–4.77) | 5.93 (4.98–7.10) | 12 |
| Update all 300 cells | µs | 116.13 (112.83–170.72) | 160.75 (145.85–175.11) | 12 |
| Unrelated counter | µs | 3.88 (3.50–5.34) | 24.95 (22.02–29.93) | 12 |
| Update 50 child props | µs | 77.25 (65.52–93.16) | 130.50 (111.41–231.41) | 12 |

### Task list

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Type and add | µs | 81.08 (61.46–146.56) | 155.55 (138.07–341.03) | 12 |
| Toggle done | µs | 32.08 (24.64–63.55) | 57.95 (53.29–127.50) | 12 |
| Remove a task | µs | 39.20 (35.00–82.81) | 148.03 (130.22–290.15) | 12 |
| Reverse 101 tasks | µs | 482.50 (371.00–900.00) | 917.50 (779.00–2,147.00) | 12 |

## Keyed lists

This test forces layout after each action. Every result checks row text, IDs and node identity. Timings exclude screen presentation.

### Rows with integer keys

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Create 1,000 | ms | 21.43 (19.90–25.42) | 20.06 (19.50–22.17) | 12 |
| Append one row | ms | 1.02 (0.946–1.11) | 1.26 (1.15–1.44) | 12 |
| Reverse 1,000 | ms | 24.52 (22.22–27.98) | 65.08 (61.63–69.84) | 12 |
| Unrelated update | ms | 0.212 (0.201–0.258) | 0.290 (0.245–0.314) | 12 |
| Clear 1,001 | ms | 2.29 (2.05–2.77) | 2.22 (2.01–2.53) | 12 |
| Create 5,000 | ms | 108.69 (100.80–118.05) | 98.07 (94.95–104.86) | 12 |
| Clear 5,000 | ms | 10.55 (10.28–11.24) | 10.82 (10.05–11.70) | 12 |

### Retained V8 heap after forced collection

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| With 5,000 rows | MiB | 1.65 (1.65–1.65) | 3.64 (3.64–3.64) | 12 |

## Development

Both edits use fresh sessions on the counter. The script changes a function from returning 1 to returning 3. Timing stops on the visible DOM change. The next click had to add three, even if the component reset.

### Time to visible DOM

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Start to HTML | ms | 16.25 (12.84–18.47) | 367.70 (345.48–385.32) | 6 |
| Start to button | ms | 91.56 (78.32–133.18) | 549.74 (528.62–560.46) | 6 |
| Heading edit | ms | 15.95 (12.18–21.92) | 104.85 (68.00–138.68) | 6 |
| Function edit | ms | 33.23 (29.63–36.12) | 90.64 (64.07–138.67) | 6 |

| Tool | Edit | Page loads | Count kept | Button kept |
| --- | --- | --- | --- | --- |
| Zig Zvelte | Heading | 0 | 6 / 6 | — |
| Zig Zvelte | Function | 0 | 6 / 6 | 6 / 6 |
| Bun + Svelte | Heading | 0 | 0 / 6 | — |
| Bun + Svelte | Function | 0 | 0 / 6 | 0 / 6 |

A component can reset its state without a page reload. The button identity check applies only to function edits in this specific component. Template structure, SSR or backend changes can cause a reload.

## Build tools

Fresh CLI processes with warm caches. Zig parses common Python syntax directly and falls back to CPython on the task list. Bun runs Vite with the official Svelte plugin and bundles dependencies. The four-route app also uses SvelteKit and adapter-static. These are end-to-end toolchain times.

### Elapsed time

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 3.78 (3.49–6.84) | 388.54 (365.95–419.48) | 6 |
| 300 cells | ms | 4.63 (4.37–7.17) | 497.87 (483.74–550.07) | 6 |
| 50 children | ms | 5.45 (5.28–8.95) | 579.99 (557.37–610.93) | 6 |
| Task list | ms | 13.12 (12.76–22.27) | 439.14 (429.29–488.11) | 6 |
| Keyed list | ms | 3.62 (3.47–5.85) | 393.14 (368.62–397.98) | 6 |
| 4 routes | ms | 4.68 (4.18–7.73) | 1,642.53 (1,603.02–1,671.03) | 6 |

### User and system CPU time

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 3.53 (3.21–6.50) | 605.11 (569.83–642.68) | 6 |
| 300 cells | ms | 4.40 (4.16–6.86) | 906.73 (873.50–997.83) | 6 |
| 50 children | ms | 5.24 (5.08–8.54) | 1,034.07 (991.37–1,087.08) | 6 |
| Task list | ms | 12.84 (12.55–20.10) | 722.04 (711.33–791.32) | 6 |
| Keyed list | ms | 3.42 (3.29–5.47) | 643.12 (601.10–653.96) | 6 |
| 4 routes | ms | 4.47 (4.00–7.34) | 2,602.90 (2,551.03–2,659.51) | 6 |

### Peak build RSS · separate GNU time launches

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | MiB | 8.17 (8.03–8.24) | 200.60 (199.15–202.35) | 6 |
| 300 cells | MiB | 8.82 (8.80–8.86) | 234.27 (232.41–236.33) | 6 |
| 50 children | MiB | 8.46 (8.43–8.50) | 235.36 (233.23–235.92) | 6 |
| Task list | MiB | 14.72 (14.65–14.74) | 212.09 (210.79–214.26) | 6 |
| Keyed list | MiB | 8.15 (8.06–8.25) | 202.28 (200.06–204.25) | 6 |
| 4 routes | MiB | 8.15 (8.12–8.26) | 393.29 (385.74–395.97) | 6 |

## Output size

Each emitted site file is counted once, excluding private manifests. Gzip uses level 9 separately per file. The four-route app counts all pages. Browser timings use uncompressed local files.

### External JavaScript

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 3.39 | 31.93 | 1 |
| 300 cells | KiB | 4.60 | 53.89 | 1 |
| 50 children | KiB | 33.34 | 42.84 | 1 |
| Task list | KiB | 10.31 | 43.42 | 1 |
| Keyed list | KiB | 8.12 | 39.17 | 1 |
| 4 routes | KiB | 11.00 | 85.71 | 1 |

### Gzip JavaScript

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 1.25 | 12.63 | 1 |
| 300 cells | KiB | 1.58 | 16.71 | 1 |
| 50 children | KiB | 4.08 | 14.72 | 1 |
| Task list | KiB | 3.25 | 16.85 | 1 |
| Keyed list | KiB | 2.67 | 15.32 | 1 |
| 4 routes | KiB | 3.14 | 34.05 | 1 |

### Complete site

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 3.66 | 32.20 | 1 |
| 300 cells | KiB | 4.99 | 54.34 | 1 |
| 50 children | KiB | 35.42 | 44.86 | 1 |
| Task list | KiB | 11.00 | 44.16 | 1 |
| Keyed list | KiB | 8.38 | 39.44 | 1 |
| 4 routes | KiB | 13.19 | 92.77 | 1 |

### Gzip site

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 1.46 | 12.84 | 1 |
| 300 cells | KiB | 1.86 | 17.06 | 1 |
| 50 children | KiB | 4.63 | 15.31 | 1 |
| Task list | KiB | 3.67 | 17.33 | 1 |
| Keyed list | KiB | 2.88 | 15.53 | 1 |
| 4 routes | KiB | 4.53 | 36.82 | 1 |

## Page load

Fresh pages on one in-memory HTTP server. The first button can exist before hydration or event attachment. Load times use loopback with no network shaping.

### First button detected

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 47.77 (39.39–91.29) | 91.27 (42.71–109.41) | 12 |
| 300 cells | ms | 41.00 (39.76–55.14) | 50.95 (47.99–62.07) | 12 |
| 50 children | ms | 44.13 (41.97–67.20) | 52.21 (48.24–70.09) | 12 |
| Task list | ms | 41.24 (39.70–73.05) | 50.55 (47.15–112.62) | 12 |
| Keyed list | ms | 42.39 (39.74–93.43) | 45.49 (44.59–47.20) | 12 |
| 4 routes | ms | 55.60 (33.95–72.79) | 64.88 (34.95–77.26) | 12 |

### Navigation to load event

| Workload | Unit | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 48.28 (39.68–91.88) | 92.31 (43.01–110.25) | 12 |
| 300 cells | ms | 41.76 (40.50–55.99) | 51.75 (48.78–63.18) | 12 |
| 50 children | ms | 44.57 (42.39–67.74) | 52.65 (48.69–70.68) | 12 |
| Task list | ms | 43.30 (41.73–77.70) | 52.78 (49.24–118.05) | 12 |
| Keyed list | ms | 42.75 (40.06–94.28) | 45.79 (44.89–47.59) | 12 |
| 4 routes | ms | 71.21 (42.75–92.70) | 78.06 (40.76–90.91) | 12 |

## Method

Intel(R) Core(TM) i5-10210U CPU @ 1.60GHz · 6.18.58.1-microsoft-standard-WSL2 · Chromium 160.0.8195.19 · CPython parser 3.14. 72 timed builds, 72 separate peak memory measurements, 144 fresh browser contexts and 24 development sessions. The tools alternated first position equally for each app and edit. Both used the archived six-app suite. Each side passed the DOM assertions. Results describe one WSL2 host and one browser. P10–P90 shows observed variation. It is not a confidence interval. Small differences and overlapping ranges need repeat measurements. No backend throughput or production load test was run.
