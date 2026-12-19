# 📊 Four-way Zvelte benchmark

[Read the results](RESULTS.md) · [Open the offline report](../zvelte-reflex-nextjs.html) · [Zig implementation](../../zigsrc/README.md) · [SQLite example](../../examples/11-orders-api/README.md)

The suite compares Rust Zvelte, Zig Zvelte, Reflex and Next.js. The measured applications use local HTTP, HTTPS, disk-backed SQLite, Chromium and the same generated list fixture. The driver verifies response values, record counts, SQLite integrity, foreign keys, row identity and rendered order. The HTML includes the summary CSV, raw samples JSON, request traces and a source kit.

## Which release is shown?

The main figures use the final release binaries for all suites. We also retained an earlier set of four-way HTTPS measurements from before changes to the Zig browser client, code generator and development reload. Both releases used identical Zig production server sources and an identical generated orders worker. The earlier test is separate because ambient load and timing changed between runs. The comparison table shows how much each outcome moved.

The trace ZIP places the earlier measurements under `first-pass/`. The raw JSON stores them in `first_database` alongside `first_build`. The source kit contains `first-pass-compiler.zip`. The columns in the main summary CSV are calculated exclusively from final measurements. Each set has its own 600-second run and three independent throughput rounds per implementation. No averages mix the two sets.

## Running it again

Use a clean checkout with both production servers. This run used Ubuntu on WSL2, Zig 0.17.1, OpenSSL 3 with development headers, Cargo, uv, Python 3.14 at `/usr/bin/python3.14`, Node 26, npm, GNU time and Playwright Chromium. See [browser setup](../README.md) for Linux libraries. Run these commands in the repository root. Keep ports 4711–4715 and 4781–4784 free. The isolated fixtures in `benchmark/.work/four` are disposable. Use a fresh lab directory when repeating the benchmark. Preserve any recordings you want to keep. The commands below reproduce the final suite. The optional earlier comparison appears only if its archived measurements are present.

```bash
cargo build --release --locked
(cd zigsrc && zig build -Doptimize=ReleaseFast -Dstrip=true)
(cd benchmark && npm ci && PLAYWRIGHT_BROWSERS_PATH="$PWD/.browsers" ./node_modules/.bin/playwright install chromium --only-shell)
bash benchmark/four/prepare.sh
bash benchmark/four/secure.sh
bash benchmark/four/standard.sh
python3 benchmark/four/report.py
(cd benchmark/.work/four && node qa.mjs)
```

The HTML source download identifies the base commit and includes the server files. A patch is included only for local Rust changes outside that commit. Follow `READ-ME-FIRST.txt` from that ZIP before running the commands in a fresh checkout. The existing local Rust checkout is only read by the benchmark. Its release executable must already exist.

## Test design

- **HTTPS** uses the same [orders fixture and verification rules](../secure/README.md) with four isolated copies. A 3-second smoke run precedes 600 seconds of paced load. Each app has eight clients and 64 scheduled calls per second, with staggered starts and a reconnect every two minutes. The load driver runs on the same machine. P99 schedule delay records when a client started late. Minute buckets contain 3,840 requests sorted by start time.
- **Isolated throughput** uses the same eight-operation cycle with three 12-second rounds per app, allowing in-flight cycles to finish. Order rotates through ZGRN, GRNZ and RNZG. With four implementations and only three rounds the positions are only partly balanced. Each round starts a fresh server and database. Rate is correct responses divided by actual elapsed time. The short runs measure burst capacity.
- **Web** uses six warm builds and nine fresh browser contexts per app after warm-up. One shared localhost gzip host serves the static builds. The scripts check all row values, measure forced layout after changes, and count reused DOM nodes. The optional paired React.memo test has six rounds. No real internet or display latency is simulated.
- **JSON** uses six rounds per mode per framework, HTTP with a new connection per request, one and eight clients, and 100 checks at each concurrency. Additional one-worker and four-worker runs isolate Python pool sizing. The JSON test omits TLS, authentication, rate limiting and storage.
- **Reading results** uses the median of round summaries and empirical P10–P90 ranges. The steady run is one observation per app with request-level percentiles. PSS includes child processes. Build RSS comes from GNU time. All comparisons include framework adapters and their runtime dependencies.

In filenames and raw JSON, `z` means Rust Zvelte, `g` Zig Zvelte, `r` Reflex, `n` Next.js and `m` its optional memoized page. The report generator checks the raw CSVs against the summary JSON before replacing the HTML. Credentials, certificates, database files and installed dependencies are excluded from the downloads.
