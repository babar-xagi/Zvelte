"""Data, trace export and UI for the authenticated order benchmark.

The full report kit calls this from benchmark/.work/fullstack/make.py.
"""
import csv
import gzip
import io
import json
from pathlib import Path
from statistics import median
import zipfile

BASE = Path("ledger")
HERE = Path(__file__).resolve().parent
NAMES = {"z":"Zvelte","r":"Reflex","n":"Next.js"}
IDS = "zrn"


def get_runs(label, directory="results"):
    return {s:json.loads((BASE/directory/(label+s+".json")).read_text()) for s in IDS}


def collect(data, spec):
    results = {
        "soak":get_runs("soak"),
        "initial":get_runs("soak","original"),
        "peak":[get_runs("peak"+str(i)) for i in range(3)],
        "setup":{
            "tls":"TLS 1.3, HTTPS/1.1, local test certificate verified by client",
            "sqlite":"Python SQLite 3.46.1, Node SQLite 3.54.1, WAL, synchronous=FULL",
            "load":"8 HTTPS clients per app, 64 scheduled requests/s per app for 600 s, new connections every 120 s",
            "peak":"3 x 12 s per framework, 8 clients, rotating order, complete last 8-operation cycle",
            "host":"Zvelte 4 Python workers and one Rust write queue, Reflex Granian 2.8.10 with 1 worker, Next.js production on Node HTTPS",
            "seed":{"customers":1000,"products":100,"orders":10000,"items":30000},
        },
    }
    for s in IDS:
        row = results["soak"][s]
        assert row["targetSeconds"] == 600 and row["summary"]["total"] == 38400
        assert row["serialWrites"] == (s=="z") and len(row["minutes"]) == 10
        assert all(x["total"] == 4800 for x in row["byOp"].values())
        assert results["initial"][s]["start"] != row["start"]
        assert all(r[s]["targetSeconds"] == 12 for r in results["peak"])
    for k,title,unit in [
        ("rps","CRUD throughput","req/s"),
        ("p50","CRUD median latency","ms"),
        ("p95","CRUD P95 latency","ms"),
        ("p99","CRUD P99 latency","ms"),
    ]:
        spec["db_"+k]=[title,unit]
        data["db_"+k]={s:[r[s]["summary"][k] for r in results["peak"]] for s in IDS}
    return results


def traces(results):
    """No headers, credentials or bodies in the archive. Check status counts from raw rows."""
    dest=io.BytesIO()
    with zipfile.ZipFile(dest,"w",compression=zipfile.ZIP_DEFLATED,compresslevel=5) as z:
        runs=[("original","soak",results["initial"]),("results","soak",results["soak"])]
        runs.extend(("results","peak"+str(i),r) for i,r in enumerate(results["peak"]))
        for folder,tag,run in runs:
            for s in IDS:
                raw=gzip.decompress((BASE/folder/(tag+s+".csv.gz")).read_bytes())
                rows=csv.DictReader(io.StringIO(raw.decode()))
                count=errors=0
                for row in rows:
                    count+=1
                    errors+=bool(row["error"])
                assert (count,errors)==(run[s]["summary"]["total"],run[s]["summary"]["errors"])
                prefix="initial" if folder=="original" else tag
                z.writestr(prefix+"/"+NAMES[s]+".csv",raw)
        z.writestr("runs.json",json.dumps(results,indent=2))
        z.writestr("README.txt","initial/ = first run without write serialization. soak/ = final run. "
                   "peak0..2/ = separate throughput runs. Durations and server memory are in runs.json. "
                   "Each CSV row is a request. Empty error field means the status and payload were verified.")
    return dest.getvalue()


def compare(d,key,digits=2,unit=""):
    return ", ".join(f"{NAMES[s]} {median(d[key][s]):,.{digits}f}{unit}" for s in IDS)


def section(html,results,d):
    def replace_span(start,end,body):
        nonlocal html
        i=html.index(start)
        j=html.index(end,i)
        html=html[:i]+body+html[j:]

    rows=results["soak"]
    total=sum(row["summary"]["total"] for row in rows.values())
    errors=sum(row["summary"]["errors"] for row in rows.values())
    bursts=[r[s] for r in results["peak"] for s in IDS]
    burst_count=sum(r["summary"]["total"] for r in bursts)
    burst_errors=sum(r["summary"]["errors"] for r in bursts)
    assert all(r["db"]["ok"] for r in [*rows.values(),*bursts])
    assert errors==burst_errors==0
    assert results["initial"]["z"]["summary"]["errors"]==2
    fastest=min(IDS,key=lambda s:rows[s]["summary"]["p95"])
    best=max(IDS,key=lambda s:median(d["db_rps"][s]))
    stats=lambda s:rows[s]["summary"]
    memory=", ".join(f"{NAMES[s]} {r['memory'][-1][1]:.1f}" for s,r in rows.items())
    replace_span('<section class="hero">','<div class="sticky">',f'''<section class="hero">
<div class="eyebrow"><i></i> AUTHENTICATED CRUD &nbsp; / &nbsp; TLS 1.3 · SQLITE · WSL2</div>
<h1>Zvelte <em>vs</em> Reflex <em>vs</em> Next.js</h1>
<p class="lead">Har app ko 10 minute tak 64 requests per second mileen. {NAMES[fastest]} ne 95% requests {stats(fastest)["p95"]:.2f} ms ke andar poori keen. Alag speed test mein {NAMES[best]} ka median throughput sab se zyada tha.</p>
<div class="versions"><b class="z">Zvelte 0.4.0 + Rust server</b><b class="r">Reflex 0.12.1</b><b class="n">Next.js 16.5.3</b></div>
<div class="heroNumbers">
<div><small>FINAL RUN · 10 MINUTES</small><strong>{total:,} <span>calls</span></strong><p>Har app par 38,400 verified requests. Teenon databases ke checks pass hue.</p></div>
<div><small>FINAL RUN · ERRORS</small><strong>{errors} <span>/ {total:,}</span></strong><p>Pehle run mein Zvelte ki 2 checks fail hui theen. Neeche wajah aur fix dekhein.</p></div>
<div><small>8 CLIENTS · SEPARATE RUNS</small><strong>{median(d["db_rps"][best]):,.0f} <span>req/s</span></strong><p>{NAMES[best]} ka median. Yeh 3 short runs ki speed hai, 10-minute test ki nahi.</p></div></div></section>
<nav aria-label="Report"><a href="#ledger">10-minute test</a><a href="#operations">CRUD</a><a href="#incident">Lock fix</a><a href="#capacity">Speed</a><a href="#api">JSON API</a><a href="#ui">Browser</a><a href="#build">Build</a><a href="#method">Method</a><a href="#evidence">Raw data ↓</a></nav>
<section id="ledger"><div class="eyebrow">01 &nbsp; / &nbsp; SUSTAINED LOAD</div>
<h2>Barabar traffic mein kitni dair lagi?</h2>
<p>8 clients per app. Har client ne har second ek order create kiya, usay padha, paid kiya, dobara padha, paid list dekhi, order delete kiya, deletion check ki aur open orders ki list mangwai. Har response ka data verify hua.</p>
<div class="dbSelector"><div><h3>Response time</h3><div class="switch" role="group" aria-label="CRUD percentile">
<button data-db="p50" aria-pressed="false">P50</button><button data-db="p95" aria-pressed="true">P95</button><button data-db="p99" aria-pressed="false">P99</button></div>
<p class="small" id="dbCaption" aria-live="polite"></p></div><div id="dbBars"></div></div>
<div class="dbCards"><article class="dbCard"><h3 id="dbLatencyTitle"></h3><div id="dbLatency"></div><p>Har point 3,840 requests ka hai. Upar wali bars saari 38,400 requests se nikli hain.</p></article>
<article class="dbCard"><h3>Server memory · PSS</h3><div id="dbMemory"></div><p>Har 15 second ke qareeb process group ki memory record hui. Aakhri sample mein {memory} MiB. Memory barhne se akelay leak sabit nahi hota.</p></article></div>
<div class="scroll"><table class="dbTable"><thead><tr><th>Framework</th><th>P50 · ms</th><th>P95 · ms</th><th>P99 · ms</th><th>Max · ms</th><th>Peak PSS</th><th>Errors</th></tr></thead><tbody>''' +
    "".join(f'''<tr><th><span class="fw {s}">{NAMES[s]}</span></th>''' +
        "".join(f'<td>{stats(s)[k]:,.2f}</td>' for k in ["p50","p95","p99","max"]) +
        f'''<td>{max(v for _,v in rows[s]["memory"]):.2f} MiB</td><td>{stats(s)["errors"]}</td></tr>''' for s in IDS) +
    f'''</tbody></table></div>
<p class="small">Teeno servers ek hi waqt ek WSL2 machine par chal rahe thay. Har server ki database file alag thi. Disk aur CPU shared thay. Is run mein 64 req/s target tha. Is se maximum capacity ka andaza nahi laga sakte.</p>
<h3 class="sub" id="operations"><span id="opTitle"></span>Kaunsa operation mehnga tha?</h3>
<div class="scroll"><table class="dbTable ops"><thead><tr><th>Operation</th><th>Database work</th><th>Zvelte</th><th>Reflex</th><th>Next.js</th></tr></thead><tbody id="opTable"></tbody></table></div>
<p class="small">Har operation ke 4,800 samples per app. Har row ka scale alag hai. P50, P95 ya P99 badalne par table bhi update hoti hai.</p>
<div class="case" id="incident"><div class="eyebrow">FIRST RUN &nbsp; / &nbsp; SQLITE WRITE LOCK</div>
<h3>Ek delete fail hua, phir order dobara mila</h3>
<p>Pehle 10-minute run mein Zvelte par 531.69 second ke qareeb ek delete ko write lock nahi mila. Taqreeban 5 second baad HTTP 500 aaya. Agli read mein order abhi maujood tha. Yani ek failed write aur ek ghalat result. Zvelte mein 10,001 orders reh gaye. Reflex aur Next.js mein 10,000 thay.</p>
<p><strong>Fix.</strong> Rust server mein <code>--serialize create_order,update_order,delete_order</code> lagaya. Ab ek waqt mein ek write worker ko milti hai. Reads doosre workers par chal sakti hain. Dono runs mein SQLite ka 5-second lock timeout aur FULL sync wohi raha. Failed request ko automatically repeat nahi kiya.</p>
<p><strong>Dobara test.</strong> Nayi database copies par teenon ka poora test phir chalaya. Har database mein 10,000 orders, 30,000 line items aur 14,403 audit records mile. In mein 3 setup ke hain. Integrity aur foreign key checks pass hue. Pehle run ke samples bhi download mein hain.</p></div>
</section>
<section id="capacity"><div class="eyebrow">02 &nbsp; / &nbsp; ISOLATED THROUGHPUT</div><h2>Traffic ki fixed limit hatane par kya hua?</h2>
<p>Har framework ko akela chalaya. 8 clients ne bina rukay wohi order cycle repeat ki. Har framework ke 3 runs, har run kam az kam 12 second. Framework order rotate hua. {burst_count:,} replies verify hue aur {burst_errors} errors mile.</p>
<p class="smallbox"><strong>Median req/s</strong> &nbsp; {compare(d,"db_rps",1)}. Yeh is machine aur is client driver ka observed result hai. Is figure ko 24 ghante ki capacity na samjhein.</p>
<p class="note"><strong>Slow requests ka farq.</strong> 3 runs ki P99 latency ka median {compare(d,"db_p99",2," ms")} tha. Reflex ka P99 Zvelte se kam tha, lekin inki ranges overlap karti hain. 3 samples se pakka faisla mushkil hai.</p></section>
''')
    html=html.replace('<section id="api">','<div class="grid" data-keys="db_rps db_p50 db_p95 db_p99"></div>\n<section id="api">')
    html=html.replace('01 &nbsp; / &nbsp; SERVER','03 &nbsp; / &nbsp; HTTP CONTROL').replace('02 &nbsp; / &nbsp; BROWSER','04 &nbsp; / &nbsp; BROWSER').replace('03 &nbsp; / &nbsp; BUILD','05 &nbsp; / &nbsp; BUILD').replace('04 &nbsp; / &nbsp; PROJECT FIT','06 &nbsp; / &nbsp; PROJECT FIT').replace('05 &nbsp; / &nbsp; TEST DESIGN','07 &nbsp; / &nbsp; TEST DESIGN').replace('06 &nbsp; / &nbsp; EVIDENCE','08 &nbsp; / &nbsp; EVIDENCE')
    html=html.replace('API par kitna load sambhala?', 'Simple JSON sum ki speed').replace('Har request mein 128 integers', 'Yeh alag HTTP test hai. Is mein database, TLS, tokens aur rate limiting band thay. Har request mein 128 integers')
    replace_span('<p class="note"><strong>Is farq ka kya matlab hai?', '<div id="workers"',f'''<p class="note"><strong>8 clients ka median response time.</strong> {compare(d,"p_latency8",2," ms")}. Har POST ne naya connection khola. Upar wale SQLite test mein connections dobara use hue.</p>
''')
    replace_span('<h3>Kya 4 workers ki zaroorat thi?', '<div class="grid" data-keys="w_rate8', f'''<h3>Ek aur chaar workers ka farq</h3>
<p>Simple sum ke liye 8 clients par 1 worker ne {median(d["w_rate8"]["a"]):,.0f} aur 4 workers ne {median(d["w_rate8"]["b"]):,.0f} req/s sambhali. Memory {median(d["w_resident"]["a"]):.2f} aur {median(d["w_resident"]["b"]):.2f} MiB thi. Database run mein 4 workers use hue.</p>
''')
    replace_span('<p class="note"><strong>Dev aur production.', '</section>', f'''<p class="note"><strong>8 clients.</strong> Dev mode mein {compare(d,"rate8",0)} req/s. Production mein {compare(d,"p_rate8",0)} req/s. In numbers mein Python client ka kharcha bhi shamil hai.</p>''')
    replace_span('List ko <code>React.memo</code>', '<p class="small">6 naye paired', f'''List ko <code>React.memo</code> mein alag karne par unrelated counter ka median <strong>{median(d["m_other"]["n"]):.3f} se {median(d["m_other"]["m"]):.3f} ms</strong> hua. List reverse karne par rows khud badalti hain.</p>''')
    replace_span('<p>Zvelte ka median 47.585','<p class="small">Line graph',f'<p>{compare(d,"fcp",2," ms")}. Har framework ke saare 9 measured samples graph mein shamil hain.</p>')
    html=html.replace('Public traffic ke liye TLS, login aur rate limits configure karein.', 'TLS, token auth, secure sessions aur rate limits built-in hain. Account permissions app mein check karein.')
    html=html.replace('Naya server, long-running load aur deployments ki testing baqi','Naya server, multi-host aur day-long testing baqi').replace('Production command','JSON control command')
    html=html.replace('<tr><th>Trade-off', '''<tr><th>SQLite API</th><td>Rustls + Rust queue + 4 Python workers</td><td>Granian TLS + Reflex ASGI + 1 Python worker</td><td>Node HTTPS + Next.js production Route Handler</td></tr>
<tr><th>Trade-off''')
    html=html.replace('<div class="method">','''<div class="method">
<div><h3>Database aur transactions</h3><p>Har app ko ek hi seed file ki fresh copy mili. 1,000 customers, 100 products, 10,000 orders aur 30,000 items. SQLite WAL, synchronous FULL aur foreign keys on. Zvelte aur Reflex mein wohi Python SQL code tha. Next.js ne milti hui prepared SQL statements use keen. Python SQLite 3.46.1 aur Node SQLite 3.54.1 tha.</p></div>
<div><h3>HTTPS aur authentication</h3><p>Client ne local certificate aur IP verify kiye. TLS 1.3 aur HTTP/1.1 keep-alive use hua. Har request mein Bearer token tha. Har app par token bucket 512 req/s, speed runs mein 10,000 req/s. Traffic ek hi loopback IP se aaya. Reflex aur Next.js mein equivalent checks test app ne kiye. Failed auth aur doosre account ki access timed test se pehle check ki.</p></div>
<div><h3>Long run</h3><p>Har 120 second par connections dobara khule. Timer mein JSON encode, request, response aur data check shamil hain. Fixed schedule ka wait alag record hua. Har 3,840 calls ka ek minute group banaya. Har app ke liye schedule delay ka P99 1 ms se kam tha. Teenon apps ka test ek hi 600-second window mein chala. Ek run se long-term reliability ya memory leak prove nahi hota.</p></div>
<div><h3>Speed runs</h3><p>Har short run mein naya server aur nayi database file. Teeno ka order Z/R/N, R/N/Z, phir N/Z/R tha. 12 second ke baad aakhri cycle poori ki. Actual elapsed time se throughput nikala. TLS setup ke liye Reflex ke ASGI app ko Granian 2.8.10 se aur Next.js ko custom Node HTTPS server se chalaya.</p></div>''')
    html=html.replace('API sampling','JSON sum sampling').replace('Ek warm-up round discard hua aur framework order rotate kiya.', 'Simple sum aur browser tests ka ek warm-up round discard hua. CRUD mein verification calls ke baad measurement shuru hui.').replace('API P95 har 100-request batch','JSON sum P95 har 100-request batch')
    html=html.replace('<button onclick="window.print()">','''<button onclick="downloadFile('traces')">↓ &nbsp;CRUD timings ZIP</button><button onclick="window.print()">''')
    return html
