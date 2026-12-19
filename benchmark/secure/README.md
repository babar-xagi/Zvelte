# 📊 Authenticated SQLite benchmark

[Open the interactive report](../zvelte-reflex-nextjs.html) · [Zvelte orders API](../../examples/11-orders-api/README.md) · [Deployment guide](../../docs/PRODUCTION.md)

For **Rust Zvelte, Zig Zvelte, Reflex and Next.js** use the [four-way guide](../four/README.md). This directory contains the original three-application harness and shared database fixtures.

## Reproduce the original three-way database comparison

Use an Ubuntu or WSL2 host with Cargo, Node 26 with `node:sqlite`, npm, OpenSSL, uv and Python 3.14 at `/usr/bin/python3.14`. Run in the repository root. Keep ports 4781–4783 free. The setup creates disposable fixture directories in `benchmark/.work/fullstack`. It reads the pinned manifests in [fixtures](fixtures).

```bash
bash benchmark/secure/prepare.sh
/usr/bin/python3.14 benchmark/secure/load.py check
/usr/bin/python3.14 benchmark/secure/load.py soak
/usr/bin/python3.14 benchmark/secure/load.py peak
```

The driver starts and stops its own servers. It creates temporary TLS files and random credentials for two accounts. Private keys and databases are removed after the run. Summary JSON and compressed request CSVs remain in `benchmark/.work/fullstack/ledger/results/`. Copy results elsewhere before repeating the same phase. The current HTML contains separate measurements from the four-way suite.

## What each run measures

- **Preflight** checks certificate verification, HTTP 401 responses, account isolation, duplicate line rollback, stale versions, invalid quantities and one full order cycle. Its three committed writes explain the extra three audit rows in each database.
- **Sustained load** runs all three apps together for 600 seconds. Each app has eight independent HTTPS/1.1 clients. Each client schedules one eight-step cycle per second. Connections reopen every two minutes. The request timer includes the driver, JSON work, transfer and response verification. Schedule delay is recorded separately. The client catches up after a late response. This is a paced test with a target of 64 requests per second per app.
- **Throughput** runs one app at a time with eight clients issuing back-to-back requests. Each app gets three fresh servers and database copies. Each round lasts 12 seconds plus completion of started cycles. Order rotates through Z/R/N, R/N/Z and N/Z/R. Compare the median of the three rates. The 12-second results do not establish a sustained capacity limit.
- **Verification** checks every response and the final order, item and audit counts. It runs SQLite integrity and foreign key checks. Any error makes the command fail after writing the evidence. Logs include server timing and proportional set size (PSS) for each process group.

## Matching the work

All fixtures use a private copy of the same disk-backed SQLite seed with WAL, full synchronization and foreign keys. One cycle creates an order with three lines, reads it with a customer join, updates its status, rereads it, lists 20 paid orders with totals, deletes the order, verifies absence and lists 20 open orders. The list cursor excludes temporary orders so values can be verified exactly. Three writes out of eight requests each include an audit record in the same transaction.

| App | HTTPS and endpoint | Database |
| --- | --- | --- |
| Zvelte | Native Rustls HTTP server, built-in token checks and per-peer bucket | Four Python workers. Rust queues create, update and delete together before scheduling |
| Reflex | Granian TLS, Reflex ASGI and a custom Starlette route | One Python worker executing the same synchronous SQL functions |
| Next.js | Custom Node HTTPS host with the production Next.js handler | One Node process with prepared statements using built-in SQLite |

The clients use a single loopback address. The Reflex and Next.js test adapters implement a single loopback token bucket and check the same Bearer credentials. The steady rate limit is 512 requests per second and the speed test limit is 10,000. These thresholds avoid deliberately throttling the timed work. The [security tests](../../tests/secure.py) separately exercise HTTP 429, refill and WebSocket limits.

The first 600-second pass ran Zvelte without the write queue. A delete timed out waiting at `BEGIN IMMEDIATE`, then the absence check failed. That observation refers to the historical three-way test. The final run enabled `--serialize` and restarted all three frameworks from clean copies. The measured system includes framework adapters, SQLite versions, process counts, drivers and a shared WSL2 disk. Results do not isolate language performance or predict remote production traffic.

The current report includes the four-way frontend, JSON sum and worker-count experiments. See `READ-ME-FIRST.txt` in its source download.
