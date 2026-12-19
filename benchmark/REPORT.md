# Rust Zvelte vs Svelte

[Interactive report](index.html) · [Methods](METHOD.md) · [Reproduce](README.md) · [CSV](data/summary.csv)

2026-12-19 · Rust Zvelte 0.4.0 (base 207501c + local changes) · Svelte 5.61.0 · Vite 8.4.2 · SvelteKit 3.5.2

Rust Zvelte had lower build times on 5 of 5 apps and smaller gzip totals on 5 of 5. Both kept all 1,000 keyed rows. Reversal took 20.4 ms in Zvelte and 57.93 ms in Svelte.

Tables give medians with the 10th–90th percentile range in parentheses. Each n counts observations per tool. Sizes are measured once. Kit means SvelteKit on the Svelte side.

- **Build · 51 components** — Zvelte 5.56 ms, Svelte 637.62 ms.

- **Append · 1,000 existing rows** — Zvelte 0.92 ms, Svelte 1.29 ms.

- **Save to updated DOM** — Zvelte 167.99 ms, Svelte 52.34 ms.

## How long does a build take?

Four client apps use Svelte with its official Vite plugin. The four-route site and the separate API test use SvelteKit. Zvelte uses its release binary throughout. The command measurements include process startup and the work each tool requires to deliver the app.

### Production build

10 fresh processes per side · warm caches · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 1.82 (1.59 – 1.88) | 474.3 (467.06 – 500.77) | 10 |
| Keyed list | ms | 1.91 (1.75 – 2.2) | 490.42 (479.04 – 527.44) | 10 |
| 300 bindings | ms | 4.26 (3.95 – 4.69) | 585.59 (569.24 – 602.62) | 10 |
| 50 children | ms | 5.56 (5.21 – 6.25) | 637.62 (626.12 – 666.74) | 10 |
| 4 routes · Kit | ms | 2.69 (2.53 – 3.81) | 2,356.81 (2,323.25 – 2,604.02) | 10 |

### Peak build memory

6 separate builds per side · GNU time · peak RSS

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | MiB | 3.14 (3.11 – 3.17) | 230.14 (227.48 – 231.59) | 6 |
| Keyed list | MiB | 3.15 (3.11 – 3.17) | 230.17 (227.66 – 231.26) | 6 |
| 300 bindings | MiB | 4.49 (4.44 – 4.52) | 260.84 (258.78 – 264.98) | 6 |
| 50 children | MiB | 3.91 (3.89 – 3.96) | 261.38 (256.44 – 263.1) | 6 |
| 4 routes · Kit | MiB | 3.29 (3.21 – 3.33) | 434.32 (414 – 471.61) | 6 |

> The 51-component test imports 50 separate files into a root. Zvelte writes a standalone DOM bundle. Vite resolves and bundles modules and the Svelte runtime. The measured difference includes all of that work. It cannot predict a browser speedup.

### In-memory compilation

30 batches of 10 calls · mean time per component in each batch

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 0.0082 (0.0079 – 0.009) | 0.701 (0.572 – 0.906) | 30 |
| Keyed list | ms | 0.0283 (0.028 – 0.0334) | 1.84 (1.65 – 2.21) | 30 |
| 300 bindings | ms | 0.422 (0.401 – 0.435) | 22.47 (21.36 – 25.68) | 30 |

### CPU time per build

10 processes per side · user plus system time

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 1.63 (1.45 – 1.67) | 722.17 (706.81 – 764.95) | 10 |
| Keyed list | ms | 1.76 (1.6 – 1.99) | 738.09 (719.92 – 796.54) | 10 |
| 300 bindings | ms | 4.1 (3.78 – 4.48) | 929.74 (904.21 – 949.65) | 10 |
| 50 children | ms | 5.37 (5.05 – 6) | 1,010.04 (989.21 – 1,054.82) | 10 |
| 4 routes · Kit | ms | 2.52 (2.35 – 3.64) | 3,354.19 (3,290.56 – 3,688.37) | 10 |

The warm pass removes CLI startup and disk reads. Rust parses, validates and emits HTML and JS. Svelte generates client module code and metadata with imports left for a bundler. The grid contains 300 separate expressions. It stresses code generation even though it is a single file. Parallel CPU time can exceed elapsed time.

## What actually ships?

The inventory includes all generated site files. Small helper functions add fixed cost, while repeated component code can compress well. Compare both views before estimating transfer or parsing costs.

### Uncompressed output

All site files · sum of file sizes

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 4.51 | 32.2 | 1 |
| Keyed list | KiB | 8.86 | 39.44 | 1 |
| 300 bindings | KiB | 82.45 | 54.34 | 1 |
| 50 children | KiB | 120.68 | 44.86 | 1 |
| 4 routes · Kit | KiB | 14.4 | 93.29 | 1 |

### Compressed output

Same inventory · gzip level 9 per file

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | KiB | 1.71 | 12.84 | 1 |
| Keyed list | KiB | 2.97 | 15.53 | 1 |
| 300 bindings | KiB | 11.93 | 17.06 | 1 |
| 50 children | KiB | 6.38 | 15.31 | 1 |
| 4 routes · Kit | KiB | 4.85 | 37.15 | 1 |

> A 4-route total includes every prerendered page and shared chunk once. A visitor may fetch only some files. The browser tests used uncompressed localhost responses. Compressed sizes here are estimates of payload bytes, with no HTTP overhead.

## Which changes are expensive?

A synthetic click changes a scalar, all 300 grid values or all 50 child props. The isolated grid click changes only a second counter. These timings include microtask flushing and exclude forced layout and paint. Each observation summarizes five batches in a fresh page.

### Update work per click

10 contexts per side · microseconds · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Single counter | µs | 4.19 (3.88 – 4.97) | 12.39 (11.41 – 15.21) | 10 |
| Change 300 cells | µs | 158.65 (142.38 – 172.87) | 141.33 (127.12 – 162.15) | 10 |
| Leave 300 cells untouched | µs | 5.1 (4.37 – 5.55) | 22.15 (20.6 – 38.95) | 10 |
| Update 50 child props | µs | 52.3 (47.26 – 81.52) | 86.08 (72.79 – 119.03) | 10 |

### JavaScript heap

10 contexts · retained V8 heap after forced garbage collection

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Empty list after use | MiB | 1.34 (1.33 – 1.34) | 1.69 (1.69 – 1.69) | 10 |
| With 5,000 rows | MiB | 1.64 (1.64 – 1.64) | 3.65 (3.64 – 3.65) | 10 |
| Paired increase | MiB | 0.304 (0.304 – 0.31) | 1.96 (1.95 – 1.96) | 10 |

Zvelte groups simple text subscriptions by the state property they read. A change to the other counter can skip the 300 expressions. Complex expressions still run conservatively. Heap figures cover retained JavaScript memory and exclude native DOM and GPU memory.

Changing all 300 cells took 158.65 µs per click for Zvelte and 141.33 µs for Svelte. Updating only the second counter took 5.1 µs and 22.15 µs respectively. The list heap test uses integer keys and simple rows. Components with actions or local state can retain more memory.

> The middle 80% of the full-grid timings overlap. The difference between the medians is less decisive here than in the unrelated-counter test.

## Did the same 1,000 rows survive?

Both templates use unique integer keys. The harness verifies the visible text and ID of every row after each step, then compares actual DOM objects. The results below include synchronous layout. They do not include screen presentation.

### Make and clear rows

10 contexts · median of 3 cycles per context

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Create 1,000 | ms | 19.15 (17.69 – 22.71) | 18.46 (17.47 – 21.81) | 10 |
| Clear 1,001 | ms | 2.01 (1.77 – 2.36) | 2.04 (1.94 – 2.8) | 10 |
| Create 5,000 | ms | 93.25 (90.77 – 98.24) | 95.08 (89.62 – 118.68) | 10 |
| Clear 5,000 | ms | 9.8 (9.36 – 10.25) | 9.83 (9.35 – 12.16) | 10 |

### Change an existing list

1,000 starting rows · forced layout after each action

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Increment an unrelated counter | ms | 0.213 (0.194 – 0.243) | 0.28 (0.249 – 0.356) | 10 |
| Append one row | ms | 0.92 (0.844 – 1.19) | 1.29 (1.18 – 2.25) | 10 |
| Reverse the list | ms | 20.4 (18.66 – 24.16) | 57.93 (54.94 – 66.47) | 10 |

| Existing nodes retained | Zvelte | Svelte |
| --- | --- | --- |
| Unrelated counter | 1,000 / 1,000 | 1,000 / 1,000 |
| Append | 1,000 / 1,000 | 1,000 / 1,000 |
| Reverse by key | 1,000 / 1,000 | 1,000 / 1,000 |

> Both implementations passed a reference equality check for every original row on all three actions. A separate [browser test](checks/runtime.mjs) also checks focus, typed values, object replacement, row actions, nested components and slot updates in Zvelte. Moving many live nodes can cost more than discarding them. The benchmark includes forced layout.

## What the browser sees first

Ten fresh browser contexts per app, one local static server, uncompressed responses and no network throttling. The first button is a DOM marker. First contentful paint measures visible content. Neither establishes that event handlers are ready.

### First contentful paint

Browser paint timing · navigation start to FCP

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 53.54 (43.5 – 59.61) | 50.45 (48.55 – 59.18) | 10 |
| Keyed list | ms | 51.87 (42.91 – 65.65) | 52.93 (49.93 – 55.06) | 10 |
| 300 bindings | ms | 64.04 (53.88 – 76.74) | 62.43 (56.57 – 74.36) | 10 |
| 50 children | ms | 56.26 (51.03 – 60.73) | 56.21 (50.6 – 70.78) | 10 |
| 4 routes · Kit | ms | 41.33 (39.83 – 46.57) | 47.75 (46.49 – 55.71) | 10 |

### First increment button

Mutation observer · navigation start to DOM presence

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 36.16 (35.72 – 42.61) | 41.5 (39.49 – 44.68) | 10 |
| Keyed list | ms | 37.11 (34.55 – 45.87) | 43.91 (39.6 – 46.13) | 10 |
| 300 bindings | ms | 44.36 (39.47 – 57.9) | 48.08 (42.88 – 53.2) | 10 |
| 50 children | ms | 45.39 (43.14 – 48.26) | 45.7 (43.19 – 55.98) | 10 |
| 4 routes · Kit | ms | 31.12 (30 – 34.19) | 33.82 (32.25 – 39.04) | 10 |

| Four-route site | Zvelte | SvelteKit |
| --- | --- | --- |
| HTML files checked | 4 | 4 |
| Root page requests | 2 | 11 |
| Original button retained | 10 of 10 | 10 of 10 |
| Counter on return after one click | 1 | 0 |

Both sites passed client navigation and retained the original prerendered button. The harness checked its click handler after startup. This demonstrates reuse on this page. FCP and button appearance do not measure hydration duration. Zvelte keeps a counter above its router. Each Kit page owns its counter, which explains the different return values.

## Starting the app and editing it are different waits

Each session starts a server, opens the counter, clicks once, then changes the heading in the source file. Startup includes a local HTTP probe. The edit timer ends when the new text is present in Chromium.

### Development counter

8 fresh sessions per side · warm dependencies

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| First successful HTML response | ms | 5.06 (4.82 – 5.63) | 435.98 (425.91 – 446.42) | 8 |
| Button detected from startup | ms | 50.3 (49.55 – 51.61) | 635.68 (626.22 – 651.13) | 8 |
| Save to updated heading | ms | 167.99 (149.21 – 189.7) | 52.34 (45.43 – 59.14) | 8 |

| After editing | Zvelte | Svelte + Vite |
| --- | --- | --- |
| Full page loads | 8 in 8 edits | 0 in 8 edits |
| Counter still at 1 | 0 of 8 | 0 of 8 |

Zvelte uses EventSource to trigger a full page reload. Vite can replace a component without reloading the page. The table shows whether the edited component kept its counter. The 5 ms HTTP probe interval limits startup precision.

## The request pattern changes the result

A Python client sent the same JSON and checked the sum of 128 integers on every response. Zvelte used its Python worker. SvelteKit used a JavaScript server route. The client opened a fresh local connection per POST. These results apply to the development stacks.

### Response time

8 batches × 100 requests per condition · lower is faster

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| 1 client · typical request | ms | 0.39 (0.347 – 0.436) | 1.44 (1.36 – 1.74) | 8 |
| 1 client · batch p95 | ms | 0.475 (0.39 – 0.585) | 1.87 (1.68 – 2.42) | 8 |
| 8 clients · typical request | ms | 5.52 (5.2 – 6.71) | 9.3 (8.21 – 13.37) | 8 |
| 8 clients · batch p95 | ms | 7.17 (6.47 – 8.74) | 11.54 (9.27 – 15.95) | 8 |

### Completed requests per second

Median batch rate · higher is better

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| 1 sequential client | req/s | 2,262.3 (2,052.53 – 2,597.62) | 646.21 (542.46 – 688.23) | 8 |
| 8 concurrent clients | req/s | 1,407.76 (1,149.3 – 1,502.93) | 812.25 (576.87 – 928.02) | 8 |

> The Rust server waits for socket readiness on Linux and reuses a buffered Python worker. Client overhead, HTTP parsing, serialization and development middleware are all included. The harness verified the sum on all 3,200 measured responses. Production throughput and language speed cannot be inferred from these short batches.

## What does a passing check mean?

Zvelte checks the component graph and template references. The Svelte checker also runs compiler, accessibility, CSS and language diagnostics. These commands have different responsibilities. The probes below show why comparing speed alone would be misleading.

### Component checks

4 launches per side · svelte-check with --no-tsconfig

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 1.43 (1.15 – 1.76) | 2,022.05 (1,619.98 – 2,273.39) | 4 |
| Keyed list | ms | 1.58 (1.21 – 1.81) | 1,877 (1,653.99 – 2,878.32) | 4 |
| 300 bindings | ms | 2.04 (1.63 – 2.16) | 2,108.57 (1,853.48 – 2,225.61) | 4 |
| 50 children | ms | 2.61 (2.37 – 3.32) | 2,242.18 (1,978.78 – 3,084.33) | 4 |

### CPU time per check

4 launches · user plus system time

| Workload | Unit | Zvelte | Svelte | n each |
| --- | --- | ---: | ---: | ---: |
| Counter | ms | 1.24 (0.979 – 1.49) | 3,352.86 (2,655.66 – 3,796.06) | 4 |
| Keyed list | ms | 1.33 (1.05 – 1.56) | 3,007.77 (2,681.39 – 4,580.64) | 4 |
| 300 bindings | ms | 1.85 (1.49 – 1.94) | 3,540.74 (3,113.92 – 3,685.26) | 4 |
| 50 children | ms | 2.37 (2.15 – 3.09) | 3,668.44 (3,202.11 – 4,987.15) | 4 |

| Single-file probe | Zvelte check | svelte-check |
| --- | --- | --- |
| Valid control | Accepted | Accepted |
| Unknown template variable | Error | Accepted |
| Mismatched closing tag | Error | Error |
| Invalid JavaScript | Accepted | Error |
| Clickable div without keyboard support | Accepted | Warning |
| Unused CSS selector | Accepted | Warning |

“Accepted” means the checker returned successfully with no warning for that fixture. The default Svelte probe for an unknown reference returned “Accepted”. With checkJs enabled in a separate jsconfig, it reported the missing name. Zvelte missed the invalid JavaScript assignment and gave no warning on the accessibility or unused CSS probes.

## What changed in Rust Zvelte?

The earlier run used the same five fixtures, machine and package versions. The latest run adds identity assertions outside the timed operations. These runs took place at different times. Cache state and system load can affect comparisons. The percentage is the change in the displayed metric, so a positive time means a slowdown.

| Workload | Unit | Earlier Rust | Current Rust | Change |
| --- | --- | --- | --- | --- |
| Build · counter | ms | 1.94 | 1.82 | -5.8% |
| Build · 51 components | ms | 7.31 | 5.56 | -23.9% |
| Build · routes | ms | 2.86 | 2.69 | -5.8% |
| Gzip · counter | KiB | 1.36 | 1.71 | +25.8% |
| Gzip · keyed list | KiB | 1.77 | 2.97 | +67.6% |
| Gzip · 51 components | KiB | 6.34 | 6.38 | +0.6% |
| Single counter | µs | 3.7 | 4.19 | +13.1% |
| Change 300 cells | µs | 127.7 | 158.65 | +24.2% |
| Leave 300 cells untouched | µs | 93.12 | 5.1 | -94.5% |
| Change 50 child props | µs | 55.2 | 52.3 | -5.3% |
| Create 5,000 rows | ms | 93.63 | 93.25 | -0.4% |
| Clear 5,000 rows | ms | 11.96 | 9.8 | -18.1% |
| Unrelated counter · 1,000 rows | ms | 19.37 | 0.213 | -98.9% |
| Append one row | ms | 20.7 | 0.92 | -95.6% |
| Reverse 1,000 rows | ms | 19.31 | 20.4 | +5.7% |
| Rows retained on reverse | rows | 0 | 1,000 | From zero |
| 5,000-row heap increase | MiB | 0.877 | 0.304 | -65.3% |
| Route FCP | ms | 42.05 | 41.33 | -1.7% |
| Edit to DOM | ms | 384.78 | 167.99 | -56.3% |
| RPC · single client | ms | 10.78 | 0.39 | -96.4% |
| RPC · eight clients | req/s | 1,190.64 | 1,407.76 | +18.2% |

The list now includes reconciliation code. Its compressed app size changed from 1.77 to 2.97 KiB. On the same fixture the additional JavaScript heap for 5,000 mounted rows changed from 0.877 to 0.304 MiB. More complex row bindings take a different path.

> The old build retained the prerendered button in 0 of 10 sessions. The new build retained it in 10 of 10. The old list recreated rows on reversal. The current version reuses matching nodes even when their index changes. Compare the [earlier medians](baseline/summary.csv), [earlier environment](baseline/environment.json), [current fingerprints](data/environment.json) and [implementation notes](README.md).

Compared with the previous Rust run, updating all 300 grid cells went from 127.7 to 158.65 µs. Reversal went from 19.31 to 20.4 ms. The baseline used a different DOM strategy, so the same visual result concealed a difference in focus and local state preservation.

## What to choose for a real project

Use the measurements that correspond to the work your app actually does. A small Python tool, an editable data table and a routed public site place different demands on a framework.

| Decision | Rust Zvelte · local build | Svelte 5 and SvelteKit |
| --- | --- | --- |
| Small local tools | Very short local builds and small compressed artifacts. Python functions can live in the component. | A JavaScript build toolchain adds startup cost. The runtime can be shared across components. |
| Long-lived lists | Retained the original elements. Check focus and row-local state in target browsers, especially those without moveBefore. | [Keyed each blocks](https://svelte.dev/docs/svelte/each) retained the tested elements across reordering and appending. |
| State and styles | Plain assignments, typed state, scoped CSS and built-in utility engines. | [Runes](https://svelte.dev/docs/svelte/$state), scoped CSS and Vite integrations. Utility engines were outside these workloads. |
| Backend | Python worker with HTTP, SSE and WebSocket support. Optional Rust via native libraries or browser WASM. | [SvelteKit server routes](https://svelte.dev/docs/kit/routing) use JS or TS. An existing Python service can expose an API to the browser. |
| Routing and delivery | Static pages at build time. The current CLI has no production worker host. Keep server files private and review source maps. | [Kit adapters](https://svelte.dev/docs/kit/adapters) support static or server deployments. Only static builds and the development endpoint were tested. |
| Tooling | The compiler uses the Rust standard library. This release binary is 1.21 MiB. Editor support is on the project roadmap. | [Official editor tools](https://svelte.dev/docs/svelte/getting-started) and a configurable checker. Dependency install time was excluded. |

> For further work, profile large list moves, per-row heap use and JavaScript validation. Test real application components before making a framework choice.

## Scope and reproducibility

Ubuntu 26.04.1 LTS · 6.18.58.1-microsoft-standard-WSL2 · Intel(R) Core(TM) i5-10210U CPU @ 1.60GHz · 8 logical CPUs · 15.4 GiB visible memory.

Rust Zvelte 0.4.0 (base 207501c + local changes) · Svelte 5.61.0 · Vite 8.4.2 · SvelteKit 3.5.2. Plugin 7.3.3, adapter-static 4.0.1, svelte-check 4.8.0, TypeScript 6.0.3, Node v26.15.0, npm 11.21.3, rustc 1.100.1 (20ddd0171 2026-11-25), Python 3.15.2, Playwright 1.66.0 and Chromium 160.0.8195.19.

Each paired CLI and browser round alternated the first tool. Tests used fresh processes or browser contexts after warm-ups. Median and p10–p90 describe observed samples. The ranges are descriptive and small differences can be noise. Sizes use binary units. All builds used minification, hashing and no source maps.

This is one WSL laptop and one browser. Mobile performance, production HTTP capacity, long-running memory behavior, real network conditions, full accessibility, security and ecosystem quality cannot be inferred from these results. The development endpoint compares entire stacks. It cannot rank Python against JavaScript.

Open the [measurement protocol](METHOD.md), [reproduction guide](README.md), [fixture generator](fixtures.mjs) or [CSV summary](data/summary.csv). Raw data includes [process records](data/process.json), [compiler batches](data/warm.json), [memory](data/memory.json), [assets](data/assets.json), [browser samples](data/browser.json), [development edits](data/dev.json), [HTTP requests](data/rpc.json) and [diagnostics](data/diagnostics.json).

For implementation context see the [Zvelte DOM generator](../src/compiler/js_codegen.rs), [dev server](../src/devserver/server.rs), [project roadmap](../ROADMAP.md), [Svelte compiler API](https://svelte.dev/docs/svelte/svelte-compiler), [hydration API](https://svelte.dev/docs/svelte/imperative-component-api), [Svelte checker](https://svelte.dev/docs/cli/sv-check) and [static adapter](https://svelte.dev/docs/kit/adapter-static). All timings come from local runs.
