"""Compare two Zig CLI builds in isolation, using the archived Python UI sources."""
import hashlib
import json
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
FIXTURES = HERE.parent / "data/fixtures.json"
ROUNDS = 20
APPS = ["counter", "grid", "tree", "list", "routes", "tasks", "expressions"]


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


def prepare(root):
    for key, code in json.loads(FIXTURES.read_text()).items():
        if key.startswith("zvelte/"):
            target = root / key.removeprefix("zvelte/")
            assert target.resolve().is_relative_to(root)
            target.parent.mkdir(exist_ok=True, parents=True)
            target.write_text(code)
    # Force expression-by-expression CPython fallback, even with a simple script.
    extra = root / "expressions"
    extra.mkdir()
    shutil.copy(root / "grid/app.toml", extra)
    cells = "".join(f"<span>{{count if count else {i}}}</span>\n" for i in range(2000))
    (extra / "App.zvelte").write_text(
        '<script lang="py">count = 0\ndef inc():\n    count += 1</script>\n'
        '<button onclick={inc}>Increment</button>\n' + cells
    )


def measure(binary, cwd, metric):
    dist = cwd / "dist"
    if dist.exists():
        shutil.rmtree(dist)
    cmd = [binary, "build"]
    if metric == "rss_kib":
        cmd = ["/usr/bin/time", "-f", "%M", "-o", cwd / "rss.txt", *cmd]
    start = time.perf_counter_ns()
    subprocess.run(cmd, cwd=cwd, check=True, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    ms = (time.perf_counter_ns() - start) / 1e6
    files = {str(p.relative_to(dist)): digest(p) for p in sorted(dist.rglob("*"))
             if p.is_file() and p.name != ".zvelte-build"}
    assert "index.html" in files and any(k.endswith(".js") for k in files)
    return (ms if metric == "ms" else int((cwd / "rss.txt").read_text())), files


def run(before, after):
    binaries = {"before": before.resolve(), "after": after.resolve()}
    samples = {app: {metric: {key: [] for key in binaries} for metric in ("ms", "rss_kib")}
               for app in APPS}
    outputs = {}
    with tempfile.TemporaryDirectory(dir=HERE) as folder:
        root = Path(folder)
        prepare(root)
        for metric in ("ms", "rss_kib"):
            for r in range(-1, ROUNDS):
                for j in range(len(APPS)):
                    i = (r + j) % len(APPS)
                    app = APPS[i]
                    for key in (list(binaries) if (r + i) % 2 == 0 else list(reversed(binaries))):
                        value, files = measure(binaries[key], root / app, metric)
                        if outputs.setdefault(app, files) != files:
                            raise RuntimeError(f"Generated assets changed for {app} with {key}")
                        if r >= 0:
                            samples[app][metric][key].append(value)
    return dict(utc=datetime.now(timezone.utc).isoformat(), kernel=platform.release(),
                cpu=next(s.split(":", 1)[1].strip() for s in Path("/proc/cpuinfo").read_text().splitlines()
                         if s.startswith("model name")),
                binaries={k: dict(sha256=digest(p), bytes=p.stat().st_size) for k, p in binaries.items()},
                fixture_sha256=digest(FIXTURES), outputs=outputs, samples=samples)


def report(data):
    rows = []
    for app, metrics in data["samples"].items():
        values = []
        for side in ("before", "after"):
            series = metrics["ms"][side]
            lo, *_, hi = statistics.quantiles(series, n=10, method="inclusive")
            values.append(statistics.median(series))
            values.append(f"{values[-1]:.2f} ({lo:.2f}–{hi:.2f})")
        delta = (values[2] / values[0] - 1) * 100
        rss = [statistics.median(metrics["rss_kib"][side]) / 1024 for side in ("before", "after")]
        rows.append(f"| {app} | {values[1]} | {values[3]} | {delta:+.1f}% | {rss[0]:.2f} | {rss[1]:.2f} |")
    before, after = (data["binaries"][k]["bytes"] for k in ("before", "after"))
    return f"""# ⚡ Zig compiler before and after native Python parsing

{data['utc'][:10]} · {data['cpu']} · {data['kernel']} · [Charts](zig-builds.html) · [Raw samples and hashes](data/zig-builds.json)

Median release build time in ms with p10–p90 in parentheses. Negative change means less elapsed time. Peak RSS is in MiB.

| App | Before | After | Time change | RSS before | RSS after |
| --- | ---: | ---: | ---: | ---: | ---: |
{chr(10).join(rows)}

The first five apps use syntax handled directly by Zig. The task list still invokes CPython for comprehensions and control flow. The extra stress case uses 2,000 conditional expressions that require CPython. Short builds are sensitive to process scheduling and filesystem cache state.

Generated browser files matched byte for byte across both binaries in every measured build. The stripped CLI changed from {before:,} to {after:,} bytes ({100*(after/before-1):+.1f}%). These measurements cover compiler startup through exit. Browser execution, HMR and API latency are outside this test.

## Reproduction

Save a copy of each Zig CLI built with `zig build -Doptimize=ReleaseFast -Dstrip=true`. Run `python3 benchmark/bun/zig_builds.py PATH_TO_OLD_CLI PATH_TO_NEW_CLI` on Linux with GNU time installed. See the [runner](zig_builds.py) and [archived inputs](../data/fixtures.json).

The harness rotates app order and alternates which CLI runs first. Each metric has one discarded warm-up per tool and app, followed by {len(data['samples']['grid']['ms']['before'])} measured runs per tool and app. Every build starts in a fresh process with the output directory removed. Filesystem caches stay warm. Peak RSS comes from a separate pass with GNU time. File hashes are checked outside the timer. The internal build manifest is excluded.
"""


def charts(data):
    labels = dict(counter="Counter", grid="300 cells", tree="50 children", list="Keyed list",
                  routes="4 routes", tasks="Task list", expressions="2,000 conditionals")
    panels = []
    for metric, unit, title, scale in (("ms", "ms", "Build time", 1), ("rss_kib", "MiB", "Peak memory", 1024)):
        sections = []
        for app, label in labels.items():
            series = data["samples"][app][metric]
            old, new = [statistics.median(series[key]) / scale for key in ("before", "after")]
            rows = []
            for key, value in (("Before", old), ("After", new)):
                rows.append(f'<div class="bar"><span>{key}</span><i><b style="width:{value/max(old,new):.3%}"></b></i>'
                            f'<strong>{value:.2f} {unit}</strong></div>')
            sections.append(f'<article><h3>{label}<em>{(new/old-1):+.1%}</em></h3>{"".join(rows)}</article>')
        panels.append(f'<section><h2>{title}</h2>{"".join(sections)}</section>')
    delta = data["binaries"]["after"]["bytes"] / data["binaries"]["before"]["bytes"] - 1
    n = len(data["samples"]["grid"]["ms"]["before"])
    return """<!doctype html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Zvelte | Zig compiler measurements</title>
<style>
*{box-sizing:border-box}body{margin:0;background:#f6f7f3;color:#142f32;font:16px/1.5 system-ui}
header{background:#123238;color:white;padding:2.5rem 0}header p{color:#d3e7e6}small{color:#98e8cc;letter-spacing:.12em}
.wrap,main,footer{width:min(1080px,92%);margin:auto}h1{font-size:clamp(2rem,5vw,3.6rem);line-height:1.05;margin:.6em 0}
p{max-width:78ch}main{display:grid;gap:2rem;grid-template-columns:repeat(2,minmax(0,1fr))}
article{padding:1rem;border-radius:10px;background:white;margin-bottom:.8rem;border:1px solid #d6e1e0}
h3{margin:0 0 .7rem;font-size:1rem}em{float:right;font-style:normal;font-variant-numeric:tabular-nums}
.bar{display:grid;grid-template-columns:3em 1fr 6em;gap:.5rem;align-items:center;font-size:.88rem;color:#36535a}
strong{text-align:right;font-variant-numeric:tabular-nums}i,b{height:10px;border-radius:2px;display:block;background:#edf1ef}
b{background:#8396aa}.bar+.bar b{background:#077862}a{color:#066356}footer{padding:1rem 0 2rem}
@media(max-width:750px){main{display:block}article{padding:.8rem}}
</style>""" + f"""
<header><div class="wrap"><small>ZVELTE / ZIG &nbsp; · &nbsp; {data["utc"][:10]}</small>
<h1>Python UI compiler builds</h1>
<p>Before and after adding a native parser for common Python syntax. Each pair shows medians from {n} runs on WSL2.
Bars start at zero and share a scale within each pair. Negative percentages indicate a reduction.</p></div></header>
<main>{"".join(panels)}</main>
<footer><h2>What changed</h2>
<p>The first five apps use the Zig parser. The task list and conditional stress test still invoke CPython.
Small changes with overlapping timing ranges are inconclusive. The browser files matched byte for byte.
The compiler executable changed by {delta:+.1%} in size.</p>
<p>Fresh CLI processes, warm filesystem caches, alternating order. GNU time measured peak RSS in separate runs.
This comparison covers builds only.</p>
<a href="ZIG_BUILDS.md">Ranges and method</a> · <a href="data/zig-builds.json">Raw data</a> ·
<a href="index.html">Earlier three-way comparison</a></footer></html>
"""


if __name__ == "__main__":
    raw = HERE / "data/zig-builds.json"
    if len(sys.argv) == 3:
        raw.write_text(json.dumps(run(*map(Path, sys.argv[1:])), indent=2) + "\n")
    elif len(sys.argv) != 1:
        sys.exit("Pass both binaries or omit both to regenerate the report from saved data.")
    data = json.loads(raw.read_text())
    (HERE / "ZIG_BUILDS.md").write_text(report(data))
    (HERE / "zig-builds.html").write_text(charts(data))
