# 📊 Rust Zvelte, Zig Zvelte, Reflex and Next.js

[Offline HTML report](../zvelte-reflex-nextjs.html) · [Reproduce the suite](README.md) · [Try the orders API](../../examples/11-orders-api/README.md)

**Zig had the lowest P95 response time in both paced HTTPS runs.** Rust used the least server memory in the final run. The short throughput tests had different leaders on the two occasions, and the browser timings for Rust and Zig overlapped.

These local measurements were recorded on 19 December 2026 in Ubuntu on WSL2, using an Intel Core i5-10210U with eight logical CPUs. Both Zvelte CLIs reported 0.4.0. The comparison used Reflex 0.12.1 and Next.js 16.5.3. Download the HTML and open it locally for interactive charts, raw requests, summary CSV and source files.

## 🔐 Authenticated SQLite orders

Eight HTTPS clients per app scheduled a combined 64 requests per second per app. All four apps ran at once for 10 minutes with separate on-disk databases. P95 is the time within which 95% of calls completed. Peak PSS is the largest sampled memory footprint including child processes.

| Metric | Rust Zvelte | Zig Zvelte | Reflex | Next.js |
| --- | ---: | ---: | ---: | ---: |
| Final P50 (ms) | 2.11 | 2.08 | 3.63 | 3.59 |
| Final P95 (ms) | 5.84 | 5.42 | 6.25 | 10.17 |
| Final P99 (ms) | 8.60 | 8.03 | 9.26 | 14.14 |
| Final peak PSS (MiB) | 64.89 | 67.92 | 86.87 | 293.26 |
| Final requests | 38,400 | 38,400 | 38,400 | 38,400 |
| Final errors | 0 | 0 | 0 | 0 |
| Earlier P95 (ms) | 4.78 | 3.64 | 4.58 | 7.25 |

Both 10-minute runs completed **307,200 requests in total with zero errors**. Every database passed integrity, foreign key and audit checks. The first run preceded Zig client and compiler changes. The Zig server source and generated Python orders worker were unchanged. The final run used the same binaries as the browser and JSON tests.

### Throughput with eight continuously active clients

Each implementation ran alone for three 12-second rounds per test set. The driver verified results and allowed active order cycles to finish. The table shows correct responses per second.

| Metric | Rust Zvelte | Zig Zvelte | Reflex | Next.js |
| --- | ---: | ---: | ---: | ---: |
| Final round 1 | 1,007.9 | 942.2 | 507.5 | 206.8 |
| Final round 2 | 784.8 | 1,011.1 | 445.6 | 211.3 |
| Final round 3 | 844.1 | 821.0 | 457.8 | 208.5 |
| Final median | 844.1 | 942.2 | 457.8 | 208.5 |
| Earlier median | 1,106.2 | 1,090.9 | 788.0 | 286.9 |

Rust led the earlier set and Zig led the final set. Their ranges overlapped in the final set. These short runs measure bursts. Sustained capacity at those rates remains unverified.

## 🌐 Browser, builds and simple HTTP calls

| Metric | Rust Zvelte | Zig Zvelte | Reflex | Next.js |
| --- | ---: | ---: | ---: | ---: |
| Warm app build (ms) | 4.29 | 4.11 | 2,412.74 | 1,256.05 |
| Compressed page transfer (KiB) | 4.91 | 4.97 | 170.59 | 135.84 |
| First contentful paint (ms) | 43.92 | 45.29 | 59.63 | 49.74 |
| Create 1,000 rows (ms) | 8.55 | 8.71 | 17.16 | 13.74 |
| Reverse 1,000 rows (ms) | 10.42 | 10.66 | 20.26 | 15.23 |
| Append one row (ms) | 0.94 | 0.91 | 7.41 | 2.47 |
| Rows retained on reversal | 1,000 | 1,000 | 1,000 | 1,000 |
| Production JSON, 8 clients (req/s) | 1,467.3 | 1,415.3 | 1,453.9 | 479.2 |

The browser results use nine fresh Chromium sessions per app. All four apps reused the original 1,000 DOM rows on reversal. The build medians cover six warm app builds with dependencies installed. The JSON test sums 128 integers over a fresh HTTP connection per request, without TLS, authentication or storage.

## 🧭 Reading the results

- Both Zvelte hosts ran four Python workers with the same SQLite code. Reflex used one Python worker and a Starlette endpoint. Next.js used a Node HTTPS host, a production route handler and Node SQLite.
- Static browser exports used local state and the same gzip host. Results do not measure remote network latency, request-time rendering or Python state events in Reflex.
- Clients and servers shared a machine. Background work, disk contention and different worker counts can influence results. This experiment does not isolate the speed of the Rust and Zig languages.
