# Python frontend benchmark protocol

[Results](REPORT.md) · [Interactive charts](index.html) · [Rerun instructions](README.md)

## What was compared

All six Zvelte apps use **Python frontend source** compiled by the local Rust release build. The local CLI reports 0.7.0 and includes changes after that release (commit `47d8cfc`). The script-edit test also measures the installed PyPI wheel separately. The browser executes generated JavaScript on both sides. Production browser tests reject network requests to external origins, non-GET calls and API calls. The backend test below is isolated.

The comparison uses the [locked npm versions](package-lock.json) and the source hashes recorded in [environment.json](data/environment.json). The older JS-authored Zvelte measurements used different compiler, Node and Rust versions. Comparing their timings to this run would mix language changes with tooling and machine load. This report makes no such attribution.

This is a single-machine experiment on the WSL Linux filesystem. It measures specific tools and apps. There is no weighted score. The base revision, local source hashes, release binary hash, versions, time and CPU are in [the environment record](data/environment.json) and [browser record](data/browser-meta.json).

[Official Svelte setup](https://svelte.dev/docs/svelte/getting-started) describes both Vite with the Svelte plugin and SvelteKit. The five client apps use the former. The four-route site uses [SvelteKit with adapter-static](https://svelte.dev/docs/kit/adapter-static). The HTTP test uses SvelteKit's [server routes](https://svelte.dev/docs/kit/routing) with Node in development. Zvelte uses the local release CLI for all three. No npm launcher is in a timed command.

| Fixture | Matched work | Differences that matter |
| --- | --- | --- |
| Counter | Increment a scalar, update an output | Zvelte compiles a Python handler. Svelte 5 uses `$state`. |
| List | Start empty, create unique integers, reverse, append, clear. Each row has text and a data attribute. | Both templates specify the integer key. Arrays are replaced immutably, so Svelte uses [`$state.raw`](https://svelte.dev/docs/svelte/$state#%24state.raw). Row preservation is tested separately. |
| Grid | 300 independent text expressions derived from one counter plus a second unrelated counter | Identical grid CSS, different generated scope attributes. |
| Tree | Root and 50 distinct child files, one prop per child, arithmetic text and scoped styles | Zvelte emits factories in one script. Vite bundles generated Svelte modules. |
| Tasks | Same form, initial record, CSS, trimmed text, keyed rows, completion labels, remaining count, reversal and removal. | Zvelte compiles the [Python example](../examples/python-frontend/app.zvelte) with SSR off. Svelte uses deep reactive state and a derived count. |
| Routes | Four prerendered pages with the same headings, links and shared counter. Both must keep the counter at 1 on return. | Zvelte uses its router and Kit uses a shared layout. Kit produces additional server and routing code during its build. |

[Fixture generator](fixtures.mjs) · [Asset manifest and hashes](data/assets.json). No external images, fonts, utility CSS frameworks, third-party UI components or requests to remote services are in the test apps.

## Tooling

- **Build.** Two warm-up pairs and ten measured pairs per app. Each starts a fresh process in the app directory. Remove only the generated output before starting the timer. Package caches, Kit intermediates and OS file caches can be warm. Alternate the first tool and rotate app order. Both use production minification, hashed JS and no published source maps. Vite retains its default work including module resolution, bundling and size reporting. Time includes startup, file reads and writes, and process exit. [Process samples](data/process.json) include wall time from Python's monotonic clock and user plus system CPU from wait4. Parallel work can use more CPU time than wall time.
- **Compiler APIs.** Single-component, unbundled, in-process passes over preloaded source. One long-lived process per tool per fixture, 100 warm-up calls then 30 batches of 10 calls. Each observation is a batch mean in milliseconds per call. Rust parses, validates, processes styles and generates HTML and JS. [Svelte compile](https://svelte.dev/docs/svelte/svelte-compiler) generates a client module and associated compiler metadata, with runtime imports left unresolved. The outputs and analyses differ. These samples share process state and JIT history. [Raw batches](data/warm.json).
- **Checks.** One warm-up pair and four measured pairs per client fixture. `zvelte check` and `svelte-check --no-tsconfig --ignore dist --output machine` have different coverage. The latter limits project discovery to component files. [Separate probes](data/diagnostics.json) use clean single-file inputs and the [checkJs follow-up](data/check-js.log) turns on JavaScript diagnostics. No score is calculated from six probes.
- **Memory.** [Dedicated runs](data/memory.json) with GNU time `%M`, one warm-up and six measured pairs per build. Linux peak RSS is the high-water mark of a process, including the largest child when reported. It does not sum simultaneous workers. The wait4 `rss_kib` field in process.json can include a memory floor from the Python launcher. It is retained for audit and excluded from all reported memory statistics.
- **Output.** Sum each file in the final site once. Gzip level 9 separately per file. Includes HTML, CSS, JS and Kit metadata. Excludes the private Zvelte server manifest `.zvelte-build`, build directories, source maps, HTTP headers and TLS. The route totals include files that a first visit may never fetch. These are deterministic inventories for one recorded build, not bytes on the wire.

## Browser and developer workflow

[Browser samples](data/browser.json) use one headless Chromium instance at 1280 × 800 with reduced motion, no CPU or network throttling, and fresh contexts. Each pair alternates order. Discard one full warm-up round and record ten rounds. Both sides use the same in-memory HTTP server on loopback with no caching, no compression and cross-origin isolation for timer precision. Static assets are hash checked. The server is local and tests run sequentially.

- A mutation observer records navigation start to the first increment button in the DOM (submit button on Tasks). The browser reports first contentful paint (FCP). Neither metric guarantees readiness for interaction. Navigation measurements include browser scheduling, local connection setup and Playwright instrumentation.
- Synthetic `click()` dispatch is followed by two microtask turns so Svelte can flush. Counter, grid and tree use 50 warm-up clicks and five batches of 1,000, 100 and 100 clicks respectively. Each click changes state separately. Divide elapsed batch time by click count, take the median within each page, then across pages. Assert the final count and **every** cell or child value after each batch. These microbenchmarks exclude forced layout, input hardware and screen paint.
- A separate counter burst runs five blocks of 1,000 synchronous synthetic clicks, with two microtasks at each block end. The harness checks the final count each time. Frameworks may coalesce changes. This does not imply 1,000 visible paints.
- Each Tasks page rejects a whitespace-only submission, performs a discarded cycle and three timed cycles. A cycle adds 100 trimmed records with a dispatched input event and submit click, toggles those records, reverses 101 keyed rows once and deletes the 100 additions. Microtasks flush after each operation. Verify text, input reset, counts, labels and reused DOM references between stages. The timer excludes forced layout and paint. Values are per operation, summarized by page median.
- List tests run one discarded cycle plus three measured cycles per page. Each timed action includes a forced layout read after the update, with layout also settled before timing. Outside timing, verify every row's ID and displayed text, require retention of all 1,000 original elements on unrelated changes, reversal and append, and check clears. Page medians are the unit of analysis. The DOM operations include browser list numbering. The 1,000-row clear follows a one-row append and therefore removes 1,001 rows. Actual frame presentation is excluded.
- The [grid probe](data/grid-probe.json) runs after the timing suite on the same hashed builds. It counts accesses through the native CharacterData.data getter for grid text nodes only and observes actual text or child mutations. A zero read count cannot rule out work elsewhere in the runtime.
- For heap samples, force garbage collection via the Chrome DevTools Protocol after clearing, then after creating 5,000 rows. Report V8 used heap and its paired difference. Native DOM memory, GPU buffers, total renderer RSS and long-session leaks are outside this reading.
- Check four route files for the correct headings and navigate through all four links in the browser. Require the same parsed button object to survive startup and verify a click. This tests reuse and behavior. It does not isolate hydration CPU time. The original counter value must survive the round trip in both apps. The task list and all other non-route apps are client-rendered.
- [Dev sessions](data/dev.json) start a fresh server process and browser context per observation. Discard one pair then record eight. A 5 ms retry interval limits first HTML precision. The mount time includes that HTTP probe, browser navigation and selector detection. After incrementing once, wait 720–1,219 ms, edit one heading and measure time to observing the new DOM text. Record page loads and the resulting count. Both launchers reuse existing dependency caches. This is an edit loop with one changed component. Rust Zvelte sends changed text through EventSource. Vite uses its development update channel. This heading edit can reuse the Rust bundle with source maps disabled. The measurement includes file detection, compilation work, transport and DOM observation. It does not measure script replacement or compilation in isolation.

### Script edits

The [script test](browser.mjs) runs separately so the original heading workload stays unchanged. A temporary copy of each counter calls `step()` on click and displays its return value. After one click, change the return value from 1 to 3 and time the save through observation of the new value in the DOM. Check the page load count, original button identity, current counter value and that another click adds exactly 3. Restore the file after each session. A framework can replace the component without reloading the document, which can still lose local state.

Discard one pair then record eight fresh pairs in alternating order, once for [PyPI 0.7.0](data/released-script-edits.json) and separately for [the Rust checkout](data/script-edits.json). Svelte runs in both comparisons. The two runs are separate in time. No timings from one run are pooled with the other.

`npm run bench` reuses the archived wheel samples. To replace those samples deliberately, run the following after preparing the apps and installing browser dependencies from the [reproduction guide](README.md).

```bash
uv venv .work/py070
uv pip install --python .work/py070/bin/python zvelte==0.7.0
export ZVELTE_RELEASE_BIN="$(.work/py070/bin/python -c 'import zvelte;print(zvelte.find_binary())')"
node browser.mjs --probe-script --released
node browser.mjs --compare-release
python3 report.py
```

### Direct comparison with the released wheel

A separate [control](data/release-comparison.json) reuses the grid and 50-child exercises. The wheel builds the same sources in fresh temporary folders. The harness checks every generated file against the archived baseline hash. Within one Chromium session, discard a warm-up round, then run all six orderings of wheel, checkout and Svelte twice. Each tool occupies each position four times per app. Alternate which app runs first. Verify every cell and child after every batch. The table uses the median of 12 per-page medians per condition, outside the main CSV. Each workload label counts rounds where the checkout beat the wheel. Run `--compare-release` after the main suite to refresh this control. The report omits archived controls if the current grid or child assets or Chromium version differ.

Another Rust compilation was observed on the same host during part of the main benchmark. Timing comparisons between days are sensitive to CPU contention. The extra control reduces order effects and uses identical generated files for the baseline but cannot isolate the machine from background work.

## Development HTTP

[HTTP samples](data/rpc.json) compare the same JSON POST and sum-of-128-integers response. Zvelte runs a CPython worker over standard I/O. Kit runs a JavaScript endpoint in its Vite development server. Python's local HTTP client uses a new TCP connection for every call on both sides. After a readiness call and warm-up requests, time batches of 100 requests with one and eight clients. Alternate order, discard one server pair, then measure eight fresh server pairs. All 3,200 measured responses are checked. Client latency spans the request through reading the body. Batch rate includes client scheduling, encoding and validation. The p95 statistic is the median of per-batch request p95s. This experiment cannot establish production capacity, independent service latency or language speed.

## Before and after

The [0.7.0 baseline](baseline/v070/summary.csv) was captured before the release version bump. Its CLI reported 0.6.0. All 43 Rust and JavaScript source hashes in the [archived environment](baseline/v070/environment.json) match tag `v0.7.0`. This establishes matching compiler source. The archived run used a locally built executable. The script and direct comparison tests also use the actual PyPI wheel.

The report checks that all 140 fixture hashes match between the baseline and [current run](data/summary.csv). Svelte timings from both runs show how much the machine and toolchain varied. Percent change is 100 × (current / prior − 1). The [earlier Python](baseline/python/summary.csv), [intermediate](baseline/intermediate/summary.csv) and [JavaScript](baseline/summary.csv) experiments are archived separately.

The JavaScript charts sum standalone `.js` files once per site from both [prior](baseline/v070/assets.json) and [current](data/assets.json) inventories, before compression and after gzip per file. The complete output charts also include HTML, inline script, CSS and JSON. Browser timings use uncompressed local responses.

## Reading the data

The overview compares the lower and higher medians of each selected timing. The percentage is 100 × (higher − lower) / higher. Direction counts compare values within matched rounds. The descriptive label “overlap” means the central 80% intervals intersect. Neither direction counts nor range overlap constitute a significance test. Operations with different units, layout work or batching are never pooled.

[CSV summary](data/summary.csv) uses the median and linear-interpolated p10 and p90 across observations, plus minimum, maximum and sample count. Each side is summarized separately. In the interactive report, ranges show run-to-run spread, not confidence intervals. Small samples, shared caches, background work, laptop clocks and VM scheduling limit precision. Do not infer an ordering from overlapping times or extrapolate a tiny case to an entire project. No Safari, Firefox, physical mobile device, WAN, accessibility audit, database, long-running service, sustained load or production SSR deployment was tested.
