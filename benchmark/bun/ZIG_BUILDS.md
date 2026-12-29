# ⚡ Zig compiler before and after native Python parsing

2026-12-29 · Intel(R) Core(TM) i5-10210U CPU @ 1.60GHz · 6.18.58.1-microsoft-standard-WSL2 · [Charts](zig-builds.html) · [Raw samples and hashes](data/zig-builds.json)

Median release build time in ms with p10–p90 in parentheses. Negative change means less elapsed time. Peak RSS is in MiB.

| App | Before | After | Time change | RSS before | RSS after |
| --- | ---: | ---: | ---: | ---: | ---: |
| counter | 12.68 (11.50–14.67) | 3.36 (3.04–4.37) | -73.5% | 14.40 | 8.26 |
| grid | 17.80 (15.26–23.93) | 4.64 (3.91–7.08) | -73.9% | 15.57 | 8.84 |
| tree | 19.28 (17.64–31.23) | 5.83 (5.28–10.10) | -69.8% | 15.01 | 8.46 |
| list | 14.39 (13.55–18.46) | 4.29 (3.76–5.43) | -70.2% | 14.36 | 8.26 |
| routes | 15.23 (13.13–22.74) | 4.69 (4.25–8.88) | -69.2% | 14.39 | 8.26 |
| tasks | 15.83 (13.25–20.85) | 15.79 (13.42–20.21) | -0.2% | 14.53 | 14.71 |
| expressions | 50.01 (44.94–72.03) | 50.80 (46.69–78.27) | +1.6% | 22.31 | 20.24 |

The first five apps use syntax handled directly by Zig. The task list still invokes CPython for comprehensions and control flow. The extra stress case uses 2,000 conditional expressions that require CPython. Short builds are sensitive to process scheduling and filesystem cache state.

Generated browser files matched byte for byte across both binaries in every measured build. The stripped CLI changed from 1,817,184 to 1,892,680 bytes (+4.2%). These measurements cover compiler startup through exit. Browser execution, HMR and API latency are outside this test.

## Reproduction

Save a copy of each Zig CLI built with `zig build -Doptimize=ReleaseFast -Dstrip=true`. Run `python3 benchmark/bun/zig_builds.py PATH_TO_OLD_CLI PATH_TO_NEW_CLI` on Linux with GNU time installed. See the [runner](zig_builds.py) and [archived inputs](../data/fixtures.json).

The harness rotates app order and alternates which CLI runs first. Each metric has one discarded warm-up per tool and app, followed by 20 measured runs per tool and app. Every build starts in a fresh process with the output directory removed. Filesystem caches stay warm. Peak RSS comes from a separate pass with GNU time. File hashes are checked outside the timer. The internal build manifest is excluded.
