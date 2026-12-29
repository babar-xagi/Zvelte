# Zvelte vs Bun + Svelte

2026-12-29 · Rust 1.101.0 · Zig 0.17.1 · Bun 1.5.0 · Svelte 5.61.0 · Vite 8.4.2 · SvelteKit 3.5.2

[Offline charts](index.html) · [Method and reproduction](README.md) · [CSV](data/summary.csv)

This run predates the native Zig parser. See the [separate Zig build comparison](ZIG_BUILDS.md).

Rust Zvelte had the lowest median build time on 6 of 6 apps. All three kept every original row on reversal and made zero grid mutations on an unrelated click.

Bun + Svelte had the lowest median for creating 1,000 rows (20.88 ms). The ranges of the two lowest medians overlap.

Zig Zvelte had the lowest median for updating a function (30.25 ms). The ranges of the two lowest medians overlap.

Full-grid timing ranges overlap across all three tools. Grid JavaScript after gzip in Rust, Zig and Svelte order was 1.51 / 1.58 / 16.71 KiB.

Values are medians. Parentheses give p10–p90. Each workload is separate. Smaller values mean less time, fewer bytes or less measured memory.

## UI updates

Each test runs in Chromium. Bun runs Vite for Svelte development and production builds. There is no Bun or Python process in the timed browser update path. Synthetic clicks include microtask flushing and exclude forced layout and paint.

### Reactive state

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| One counter click | µs | 6.95 (3.67–9.49) | 7.22 (4.35–10.43) | 21.83 (13.94–33.80) | 12 |
| Burst · per click | µs | 5.23 (3.29–7.79) | 5.56 (3.48–7.88) | 6.24 (5.43–11.23) | 12 |
| Update all 300 cells | µs | 136.17 (115.35–291.02) | 152.40 (128.78–268.83) | 211.85 (159.65–346.88) | 12 |
| Unrelated counter | µs | 5.77 (4.52–10.30) | 6.32 (4.52–8.68) | 29.60 (25.18–50.36) | 12 |
| Update 50 child props | µs | 84.98 (37.80–151.79) | 88.73 (39.04–123.17) | 170.80 (90.31–231.30) | 12 |

### Task list

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Type and add | µs | 88.20 (64.75–170.66) | 77.08 (58.85–147.90) | 172.73 (155.65–197.65) | 12 |
| Toggle done | µs | 33.85 (27.99–66.39) | 30.30 (25.60–66.00) | 63.28 (53.31–76.20) | 12 |
| Remove a task | µs | 54.93 (40.58–104.25) | 42.50 (34.95–91.90) | 161.95 (151.16–185.94) | 12 |
| Reverse 101 tasks | µs | 460.00 (370.50–862.00) | 462.50 (357.00–1,003.50) | 935.00 (881.00–1,602.00) | 12 |

## Keyed lists

This test forces layout after each action. Every result checks row text, IDs and node identity. Timings exclude screen presentation.

### Rows with integer keys

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Create 1,000 | ms | 23.21 (21.06–25.56) | 22.21 (20.94–26.60) | 20.88 (20.43–23.48) | 12 |
| Append one row | ms | 1.00 (0.907–1.11) | 1.06 (0.911–1.16) | 1.41 (1.29–2.37) | 12 |
| Reverse 1,000 | ms | 23.09 (21.82–27.99) | 23.27 (22.28–28.56) | 64.70 (62.67–68.81) | 12 |
| Unrelated update | ms | 0.250 (0.235–0.289) | 0.245 (0.220–0.291) | 0.318 (0.257–0.339) | 12 |
| Clear 1,001 | ms | 2.19 (2.15–2.43) | 2.27 (2.14–2.65) | 2.32 (2.20–2.65) | 12 |
| Create 5,000 | ms | 106.42 (101.99–114.70) | 110.78 (106.80–117.50) | 106.67 (102.77–123.43) | 12 |
| Clear 5,000 | ms | 11.05 (10.76–11.31) | 11.33 (10.63–11.94) | 11.42 (10.62–13.16) | 12 |

### Retained V8 heap after forced collection

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| With 5,000 rows | MiB | 1.64 (1.64–1.64) | 1.65 (1.64–1.65) | 3.64 (3.64–3.65) | 12 |

## Development

Both edits use fresh sessions on the counter. The script changes a function from returning 1 to returning 3. Timing stops on the visible DOM change. The next click had to add three, even if the component reset.

### Time to visible DOM

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Start to HTML | ms | 14.82 (12.24–21.64) | 20.85 (18.80–39.51) | 452.44 (383.81–491.02) | 6 |
| Start to button | ms | 102.00 (69.63–167.14) | 88.71 (80.43–125.32) | 672.08 (569.97–722.95) | 6 |
| Heading edit | ms | 30.85 (25.81–41.20) | 18.19 (9.03–23.61) | 85.88 (43.74–150.61) | 6 |
| Function edit | ms | 32.91 (19.27–50.25) | 30.25 (25.66–39.42) | 62.76 (54.37–138.46) | 6 |

| Tool | Edit | Page loads | Count kept | Button kept |
| --- | --- | --- | --- | --- |
| Rust Zvelte | Heading | 0 | 6 / 6 | — |
| Rust Zvelte | Function | 0 | 6 / 6 | 6 / 6 |
| Zig Zvelte | Heading | 0 | 6 / 6 | — |
| Zig Zvelte | Function | 0 | 6 / 6 | 6 / 6 |
| Bun + Svelte | Heading | 0 | 0 / 6 | — |
| Bun + Svelte | Function | 0 | 0 / 6 | 0 / 6 |

A component can reset its state without a page reload. The button identity check applies only to function edits in this specific component. Template structure, SSR or backend changes can cause a reload.

## Build tools

Fresh release builds, warm filesystem and dependency caches. Rust uses RustPython. The Zig CLI links CPython for Python syntax. The Bun command runs the official Svelte plugin and Vite bundling pipeline. These commands perform different work.

### Elapsed time

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | ms | 2.26 (2.11–2.79) | 12.44 (12.14–13.47) | 411.47 (394.26–420.92) | 6 |
| 300 cells | ms | 3.58 (3.35–3.76) | 16.43 (16.20–17.59) | 520.23 (509.79–532.87) | 6 |
| 50 children | ms | 5.45 (4.91–6.41) | 19.12 (17.87–25.33) | 650.90 (619.76–676.01) | 6 |
| Task list | ms | 2.97 (2.91–3.66) | 14.59 (13.40–22.23) | 450.02 (440.19–521.52) | 6 |
| Keyed list | ms | 2.55 (2.42–3.27) | 13.35 (12.93–21.67) | 412.17 (402.77–431.70) | 6 |
| 4 routes | ms | 3.51 (3.36–4.60) | 13.87 (13.35–18.39) | 1,731.49 (1,665.12–1,796.39) | 6 |

### User and system CPU time

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | ms | 2.08 (1.96–2.53) | 12.22 (11.97–13.18) | 644.80 (617.40–659.00) | 6 |
| 300 cells | ms | 3.39 (3.18–3.56) | 16.18 (15.97–17.35) | 935.83 (922.64–959.96) | 6 |
| 50 children | ms | 5.18 (4.73–6.14) | 18.90 (17.64–24.98) | 1,126.33 (1,099.86–1,197.95) | 6 |
| Task list | ms | 2.74 (2.66–3.35) | 14.37 (13.20–21.93) | 734.02 (719.36–844.00) | 6 |
| Keyed list | ms | 2.35 (2.25–3.02) | 13.17 (12.65–21.30) | 657.23 (651.90–687.14) | 6 |
| 4 routes | ms | 3.28 (3.14–4.29) | 13.57 (13.14–18.05) | 2,765.59 (2,649.35–2,858.49) | 6 |

### Peak build RSS · separate GNU time launches

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | MiB | 5.62 (5.47–5.65) | 14.42 (14.34–14.43) | 199.56 (197.22–201.72) | 6 |
| 300 cells | MiB | 6.37 (6.29–6.42) | 15.56 (15.39–15.57) | 234.68 (232.81–235.54) | 6 |
| 50 children | MiB | 5.92 (5.88–6.03) | 15.03 (14.95–15.06) | 234.57 (233.37–236.15) | 6 |
| Task list | MiB | 5.59 (5.47–5.64) | 14.51 (14.47–14.56) | 211.79 (208.34–212.85) | 6 |
| Keyed list | MiB | 5.50 (5.43–5.57) | 14.36 (14.33–14.43) | 203.34 (201.74–204.93) | 6 |
| 4 routes | MiB | 5.77 (5.62–5.87) | 14.41 (14.39–14.45) | 391.44 (389.08–394.54) | 6 |

## Output size

Each emitted site file is counted once, excluding private manifests. Gzip uses level 9 separately per file. The four-route app counts all pages. Browser timings use uncompressed local files.

### External JavaScript

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | KiB | 3.18 | 3.39 | 31.93 | 1 |
| 300 cells | KiB | 4.42 | 4.60 | 53.89 | 1 |
| 50 children | KiB | 30.81 | 33.34 | 42.84 | 1 |
| Task list | KiB | 9.71 | 10.31 | 43.42 | 1 |
| Keyed list | KiB | 7.96 | 8.12 | 39.17 | 1 |
| 4 routes | KiB | 10.96 | 11.00 | 85.71 | 1 |

### Gzip JavaScript

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | KiB | 1.19 | 1.25 | 12.63 | 1 |
| 300 cells | KiB | 1.51 | 1.58 | 16.71 | 1 |
| 50 children | KiB | 3.77 | 4.08 | 14.72 | 1 |
| Task list | KiB | 3.08 | 3.25 | 16.85 | 1 |
| Keyed list | KiB | 2.61 | 2.67 | 15.32 | 1 |
| 4 routes | KiB | 3.13 | 3.14 | 34.05 | 1 |

### Complete site

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | KiB | 3.44 | 3.66 | 32.20 | 1 |
| 300 cells | KiB | 4.79 | 4.99 | 54.34 | 1 |
| 50 children | KiB | 32.84 | 35.42 | 44.86 | 1 |
| Task list | KiB | 10.39 | 11.00 | 44.16 | 1 |
| Keyed list | KiB | 8.21 | 8.38 | 39.44 | 1 |
| 4 routes | KiB | 13.10 | 13.19 | 92.77 | 1 |

### Gzip site

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | KiB | 1.39 | 1.46 | 12.84 | 1 |
| 300 cells | KiB | 1.79 | 1.86 | 17.06 | 1 |
| 50 children | KiB | 4.32 | 4.63 | 15.31 | 1 |
| Task list | KiB | 3.49 | 3.67 | 17.33 | 1 |
| Keyed list | KiB | 2.82 | 2.88 | 15.53 | 1 |
| 4 routes | KiB | 4.50 | 4.53 | 36.82 | 1 |

## Page load

Fresh pages on one in-memory HTTP server. The first button can exist before hydration or event attachment. Load times use loopback with no network shaping.

### First button detected

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | ms | 50.29 (44.51–75.63) | 47.95 (39.42–70.90) | 53.48 (47.86–87.68) | 12 |
| 300 cells | ms | 45.90 (40.39–58.77) | 46.67 (41.74–51.97) | 53.81 (51.05–84.39) | 12 |
| 50 children | ms | 52.24 (45.76–118.56) | 58.75 (45.16–76.16) | 76.35 (51.48–104.93) | 12 |
| Task list | ms | 50.67 (42.71–85.91) | 46.52 (43.36–72.81) | 63.12 (53.97–93.00) | 12 |
| Keyed list | ms | 40.36 (39.47–47.73) | 48.18 (40.41–73.91) | 53.26 (46.21–100.12) | 12 |
| 4 routes | ms | 39.44 (37.31–79.57) | 48.22 (37.49–80.16) | 45.29 (40.49–76.14) | 12 |

### Navigation to load event

| Workload | Unit | Rust Zvelte | Zig Zvelte | Bun + Svelte | n each |
| --- | --- | ---: | ---: | ---: | ---: |
| Counter | ms | 50.68 (44.91–76.21) | 48.33 (39.74–71.47) | 53.84 (48.22–88.27) | 12 |
| 300 cells | ms | 46.72 (41.15–60.49) | 47.85 (42.67–52.88) | 54.66 (51.88–85.90) | 12 |
| 50 children | ms | 52.70 (46.34–120.20) | 59.33 (45.66–77.22) | 77.15 (51.93–105.92) | 12 |
| Task list | ms | 53.16 (44.78–90.59) | 48.71 (45.52–75.38) | 65.80 (56.31–96.33) | 12 |
| Keyed list | ms | 40.76 (39.80–48.13) | 48.53 (40.72–74.91) | 53.63 (46.52–100.93) | 12 |
| 4 routes | ms | 50.13 (46.43–102.19) | 60.90 (47.73–93.56) | 53.03 (47.84–85.22) | 12 |

## Method

Intel(R) Core(TM) i5-10210U CPU @ 1.60GHz · 6.18.58.1-microsoft-standard-WSL2 · Chromium 160.0.8195.19 · CPython parser 3.14. 108 timed builds, 108 separate peak memory measurements, 216 fresh browser contexts and 36 development sessions. All six execution orders were used equally. The same archived fixtures were used for the two Zvelte binaries. Each side passed the DOM assertions. Results describe one WSL2 host and one browser. P10–P90 shows observed variation. It is not a confidence interval. Small differences and overlapping ranges need repeat measurements. No backend throughput or production load test was run.
