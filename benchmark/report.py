"""Render the same results to a portable HTML document, CSV and Markdown."""
from stats import collect, read
from pathlib import Path
from html import escape as esc
import csv, json, re, io, math

m=collect()
env=read('environment')
meta=read('browser-meta')
v=env['npm_versions']
sides=['zvelte','svelte']
labels=['Zvelte','Svelte']
apps=['counter','list','grid','tree','routes']
names=['Counter','Keyed list','300 bindings','50 children','4 routes · Kit']
csvfile=io.StringIO()
writer=csv.writer(csvfile,lineterminator='\n')
fields=['n','median','p10','p90','low','high']
writer.writerow(['metric','fixture','unit','side']+fields)
for key,row in sorted(m.items()):
    for side in sides:
        writer.writerow([row['task'],row['app'],row['unit'],side]+[row[side][k] for k in fields])
        count={'build_ms':10,'build_cpu_ms':10,'check_ms':4,'check_cpu_ms':4,'compile':30,
               'html':8,'mounted':8,'edit':8,'raw':1,'gzip':1,'rss':6,'rate':8,'latency':8,'tail':8}.get(row['task'],10)
        assert row[side]['n']==count,(key,side,row[side]['n'])
Path('data/summary.csv').write_text(csvfile.getvalue())
def fmt(x):
    return f'{x:,.{4 if x<.1 else 3 if x<1 else 2}f}'.rstrip('0').rstrip('.')
def val(key,i=0,field='median'):
    return fmt(m[key][sides[i]][field])
def textlink(s):
    s=esc(s)
    return re.sub(r'\[([^\]]+)\]\(([^)]+)\)',r'<a href="\2">\1</a>',s)
html=[]
md=['# Rust Zvelte vs Svelte','[Interactive report](index.html) · [Methods](METHOD.md) · [Reproduce](README.md) · [CSV](data/summary.csv)']
def block(s):
    md.append(s)
    html.append('<p>'+textlink(s)+'</p>')
def note(s):
    md.append('> '+s)
    html.append('<div class="note">'+textlink(s)+'</div>')
def table(headers,rows):
    md.append('\n'.join(['| '+' | '.join(headers)+' |','|'+' --- |'*len(headers)]+['| '+' | '.join(r)+' |' for r in rows]))
    html.append('<div class="tablebox"><table><thead><tr>'+''.join('<th>'+esc(x)+'</th>' for x in headers)+'</tr></thead><tbody>'+''.join('<tr>'+''.join('<td>'+textlink(x)+'</td>' for x in row)+'</tr>' for row in rows)+'</tbody></table></div>')
nav=[]
def section(slug,label,title,lead):
    if nav: html.append('</section>')
    nav.append((slug,label))
    html.append(f'<section id="{slug}"><div class="number">{len(nav):02d} / {label}</div><h2>{esc(title)}</h2>')
    md.append('## '+title)
    block(lead)
def series(key,n=5):
    return [(label,key+'_'+app) for label,app in list(zip(names,apps))[:n]]
def chart(title,sub,rows):
    result='<figure><h3>'+esc(title)+'</h3><div class="subtitle">'+esc(sub)+'</div>'
    md.append('### '+title+'\n\n'+sub)
    lines=['| Workload | Unit | Zvelte | Svelte | n each |','| --- | --- | ---: | ---: | ---: |']
    top=max(m[key][s]['p90'] for _,key in rows for s in sides)
    result+=f'<div class="axis">Shared scale &nbsp; 0 – {fmt(top)} {m[rows[0][1]]["unit"]}</div>'
    for label,key in rows:
        r=m[key]
        unit=r['unit']
        n=r['zvelte']['n']
        cells=[]
        result+=f'<div class="entry"><div class="metric">{esc(label)}<small>{unit}</small></div>'
        for i,s in enumerate(sides):
            a=r[s]
            lo,mid,hi=[a[f]*100/top if top else 0 for f in ('p10','median','p90')]
            number=val(key,i)
            spread=val(key,i,'p10')+' – '+val(key,i,'p90') if n>1 else number
            cells.append(f'{number} ({spread})' if n>1 else number)
            tip=f"{label} · {labels[i]} · median {number} {unit} · n = {n} · min {fmt(a['low'])} · max {fmt(a['high'])}"
            result+=f'''<div class="stat {s[0]}" title="{esc(tip)}"><span class="rowname">{labels[i]}</span>
              <span class="track" aria-hidden="true"><span class="fill" style="width:{mid:.5f}%"></span>
              <span class="whisk" style="left:{lo:.5f}%;width:{hi-lo:.5f}%"></span><span class="pin" style="left:{mid:.5f}%"></span></span>
              <output>{number}</output><span class="range">{spread}</span></div>'''
        lines.append(f'| {label} | {unit} | {cells[0]} | {cells[1]} | {n} |')
        result+='</div>'
    md.append('\n'.join(lines))
    return result+'</figure>'
def charts(*figs):
    html.append('<div class="charts">'+''.join(figs)+'</div>')
def linechart(key):
    data=m[key]
    ceiling=math.ceil(max(data[s]['high'] for s in sides)/100)*100
    svg='<svg viewBox="0 0 468 205" role="img" aria-label="Eight edit times per tool in milliseconds">'
    for i in range(5):
        y=16+37*i
        svg+=f'<path class="grid" d="M42 {y}H447"/><text x="33" y="{y+4}" text-anchor="end">{ceiling*(4-i)/4:g}</text>'
    for s,color in zip(sides,['#00796d','#c24c20']):
        pts=[(43+57*i,164-148*value/ceiling) for i,value in enumerate(data[s]['values'])]
        svg+='<polyline stroke="'+color+'" points="'+' '.join(f'{x},{y:.2f}' for x,y in pts)+'"/>'
        for i,(x,y) in enumerate(pts):
            svg+=f'<circle cx="{x}" cy="{y:.2f}" r="4.5" fill="{color}"><title>{s} · {fmt(data[s]["values"][i])} ms</title></circle>'
            if s=='zvelte': svg+=f'<text x="{x}" y="189" text-anchor="middle">{i+1}</text>'
    return '<figure id="run-chart"><h3>Each saved edit</h3><div class="subtitle">Milliseconds by session · shared scale · all eight runs</div>'+svg+'</svg></figure>'

date=env['utc'][:10]
zversion=env['zvelte'].split()[-1]
versions=f"Rust Zvelte {zversion} (base {env['git'][:7]} + local changes) · Svelte {v['svelte']} · Vite {v['vite']} · SvelteKit {v['@sveltejs/kit']}"
build_wins=sum(m['build_ms_'+a]['zvelte']['median']<m['build_ms_'+a]['svelte']['median'] for a in apps)
gzip_wins=sum(m['gzip_'+a]['zvelte']['median']<m['gzip_'+a]['svelte']['median'] for a in apps)
lead=f"Rust Zvelte had lower build times on {build_wins} of 5 apps and smaller gzip totals on {gzip_wins} of 5. Both kept all 1,000 keyed rows. Reversal took {val('reverse_list')} ms in Zvelte and {val('reverse_list',1)} ms in Svelte."
md.extend([date+' · '+versions,lead,'Tables give medians with the 10th–90th percentile range in parentheses. Each n counts observations per tool. Sizes are measured once. Kit means SvelteKit on the Svelte side.'])
intro=[('build_ms_tree','Build · 51 components','Fresh process, warm disk cache'),
       ('append_list','Append · 1,000 existing rows','One new row, layout included'),
       ('edit_counter','Save to updated DOM','One heading changed in development')]
cards=''
for key,title,note_text in intro:
    cards+=f'''<article><div class="label">{title}</div><div class="pair"><span class="z">{val(key)}</span> <small>vs</small> <span class="s">{val(key,1)}</span> <small>ms</small></div><p>{note_text}</p></article>'''
    md.append(f'- **{title}** — Zvelte {val(key)} ms, Svelte {val(key,1)} ms.')
section('build','Toolchain','How long does a build take?',
        'Four client apps use Svelte with its official Vite plugin. The four-route site and the separate API test use SvelteKit. Zvelte uses its release binary throughout. The command measurements include process startup and the work each tool requires to deliver the app.')
charts(chart('Production build','10 fresh processes per side · warm caches · lower is faster',series('build_ms')),
       chart('Peak build memory','6 separate builds per side · GNU time · peak RSS',series('rss')))
note('The 51-component test imports 50 separate files into a root. Zvelte writes a standalone DOM bundle. Vite resolves and bundles modules and the Svelte runtime. The measured difference includes all of that work. It cannot predict a browser speedup.')
charts(chart('In-memory compilation','30 batches of 10 calls · mean time per component in each batch',series('compile',3)),
       chart('CPU time per build','10 processes per side · user plus system time',series('build_cpu_ms')))
block('The warm pass removes CLI startup and disk reads. Rust parses, validates and emits HTML and JS. Svelte generates client module code and metadata with imports left for a bundler. The grid contains 300 separate expressions. It stresses code generation even though it is a single file. Parallel CPU time can exceed elapsed time.')
section('size','Output','What actually ships?',
        'The inventory includes all generated site files. Small helper functions add fixed cost, while repeated component code can compress well. Compare both views before estimating transfer or parsing costs.')
charts(chart('Uncompressed output','All site files · sum of file sizes',series('raw')),
       chart('Compressed output','Same inventory · gzip level 9 per file',series('gzip')))
note('A 4-route total includes every prerendered page and shared chunk once. A visitor may fetch only some files. The browser tests used uncompressed localhost responses. Compressed sizes here are estimates of payload bytes, with no HTTP overhead.')
section('runtime','Browser','Which changes are expensive?',
        'A synthetic click changes a scalar, all 300 grid values or all 50 child props. The isolated grid click changes only a second counter. These timings include microtask flushing and exclude forced layout and paint. Each observation summarizes five batches in a fresh page.')
charts(chart('Update work per click','10 contexts per side · microseconds · lower is faster',[
    ('Single counter','change_counter'),('Change 300 cells','change_grid'),('Leave 300 cells untouched','isolated_grid'),('Update 50 child props','change_tree')]),
    chart('JavaScript heap','10 contexts · retained V8 heap after forced garbage collection',[
    ('Empty list after use','emptyBytes_list'),('With 5,000 rows','fullBytes_list'),('Paired increase','delta_list')]))
block('Zvelte groups simple text subscriptions by the state property they read. A change to the other counter can skip the 300 expressions. Complex expressions still run conservatively. Heap figures cover retained JavaScript memory and exclude native DOM and GPU memory.')
block(f"Changing all 300 cells took {val('change_grid')} µs per click for Zvelte and {val('change_grid',1)} µs for Svelte. Updating only the second counter took {val('isolated_grid')} µs and {val('isolated_grid',1)} µs respectively. The list heap test uses integer keys and simple rows. Components with actions or local state can retain more memory.")
grid=m['change_grid']
if max(grid[s]['p10'] for s in sides) <= min(grid[s]['p90'] for s in sides):
    note('The middle 80% of the full-grid timings overlap. The difference between the medians is less decisive here than in the unrelated-counter test.')
section('lists','Lists','Did the same 1,000 rows survive?',
        'Both templates use unique integer keys. The harness verifies the visible text and ID of every row after each step, then compares actual DOM objects. The results below include synchronous layout. They do not include screen presentation.')
charts(chart('Make and clear rows','10 contexts · median of 3 cycles per context',[
    ('Create 1,000','create_list'),('Clear 1,001','clear_list'),('Create 5,000','create5k_list'),('Clear 5,000','clear5k_list')]),
    chart('Change an existing list','1,000 starting rows · forced layout after each action',[
    ('Increment an unrelated counter','unrelated_list'),('Append one row','append_list'),('Reverse the list','reverse_list')]))
table(['Existing nodes retained','Zvelte','Svelte'],[[label,val(key)+' / 1,000',val(key,1)+' / 1,000'] for label,key in [
    ('Unrelated counter','keptOther_list'),('Append','keptAppend_list'),('Reverse by key','keptReverse_list')]])
note('Both implementations passed a reference equality check for every original row on all three actions. A separate [browser test](checks/runtime.mjs) also checks focus, typed values, object replacement, row actions, nested components and slot updates in Zvelte. Moving many live nodes can cost more than discarding them. The benchmark includes forced layout.')
section('loading','Loading','What the browser sees first',
        'Ten fresh browser contexts per app, one local static server, uncompressed responses and no network throttling. The first button is a DOM marker. First contentful paint measures visible content. Neither establishes that event handlers are ready.')
charts(chart('First contentful paint','Browser paint timing · navigation start to FCP',series('fcp')),
       chart('First increment button','Mutation observer · navigation start to DOM presence',series('marker')))
routed=[[r['info'] for r in read('browser') if r['side']==s and r['app']=='routes'] for s in sides]
table(['Four-route site','Zvelte','SvelteKit'],[
    ['HTML files checked','4','4'],['Root page requests',val('requests_routes'),val('requests_routes',1)],
    ['Original button retained']+[f"{sum(a['reused'] for a in rows)} of {len(rows)}" for rows in routed],
    ['Counter on return after one click']+[', '.join(sorted(set(a['returned'] for a in rows))) for rows in routed]])
block('Both sites passed client navigation and retained the original prerendered button. The harness checked its click handler after startup. This demonstrates reuse on this page. FCP and button appearance do not measure hydration duration. Zvelte keeps a counter above its router. Each Kit page owns its counter, which explains the different return values.')
section('dev','Dev loop','Starting the app and editing it are different waits',
        'Each session starts a server, opens the counter, clicks once, then changes the heading in the source file. Startup includes a local HTTP probe. The edit timer ends when the new text is present in Chromium.')
charts(chart('Development counter','8 fresh sessions per side · warm dependencies',[
    ('First successful HTML response','html_counter'),('Button detected from startup','mounted_counter'),('Save to updated heading','edit_counter')]),linechart('edit_counter'))
sessions=[[r for r in read('dev') if r['side']==s] for s in sides]
table(['After editing','Zvelte','Svelte + Vite'],[
 ['Full page loads']+[str(sum(x['loads'] for x in rs))+' in 8 edits' for rs in sessions],
 ['Counter still at 1']+[str(sum(x['state']=='1' for x in rs))+' of 8' for rs in sessions]])
block('Zvelte uses EventSource to trigger a full page reload. Vite can replace a component without reloading the page. The table shows whether the edited component kept its counter. The 5 ms HTTP probe interval limits startup precision.')
section('api','Local API','The request pattern changes the result',
        'A Python client sent the same JSON and checked the sum of 128 integers on every response. Zvelte used its Python worker. SvelteKit used a JavaScript server route. The client opened a fresh local connection per POST. These results apply to the development stacks.')
charts(chart('Response time','8 batches × 100 requests per condition · lower is faster',[
    ('1 client · typical request','latency_rpc1'),('1 client · batch p95','tail_rpc1'),('8 clients · typical request','latency_rpc8'),('8 clients · batch p95','tail_rpc8')]),
    chart('Completed requests per second','Median batch rate · higher is better',[
    ('1 sequential client','rate_rpc1'),('8 concurrent clients','rate_rpc8')]))
note('The Rust server waits for socket readiness on Linux and reuses a buffered Python worker. Client overhead, HTTP parsing, serialization and development middleware are all included. The harness verified the sum on all 3,200 measured responses. Production throughput and language speed cannot be inferred from these short batches.')
section('checks','Diagnostics','What does a passing check mean?',
        'Zvelte checks the component graph and template references. The Svelte checker also runs compiler, accessibility, CSS and language diagnostics. These commands have different responsibilities. The probes below show why comparing speed alone would be misleading.')
charts(chart('Component checks','4 launches per side · svelte-check with --no-tsconfig',series('check_ms',4)),
       chart('CPU time per check','4 launches · user plus system time',series('check_cpu_ms',4)))
diagnostics=read('diagnostics')
table(['Single-file probe','Zvelte check','svelte-check'],[[z['label'],z['status'],s['status']] for z,s in zip(diagnostics[::2],diagnostics[1::2])])
probe=next(r for r in diagnostics if r['label']=='Unknown template variable' and r['side']=='svelte')
block('“Accepted” means the checker returned successfully with no warning for that fixture. The default Svelte probe for an unknown reference returned “'+probe['status']+'”. With checkJs enabled in a separate jsconfig, it reported the missing name. Zvelte missed the invalid JavaScript assignment and gave no warning on the accessibility or unused CSS probes.')
section('baseline','Before and after','What changed in Rust Zvelte?',
        'The earlier run used the same five fixtures, machine and package versions. The latest run adds identity assertions outside the timed operations. These runs took place at different times. Cache state and system load can affect comparisons. The percentage is the change in the displayed metric, so a positive time means a slowdown.')
with Path('baseline/summary.csv').open() as f:
    earlier={r['metric']+'_'+r['fixture']:float(r['median']) for r in csv.DictReader(f) if r['side']=='zvelte'}
before=[]
for label,key in [
    ('Build · counter','build_ms_counter'),('Build · 51 components','build_ms_tree'),('Build · routes','build_ms_routes'),
    ('Gzip · counter','gzip_counter'),('Gzip · keyed list','gzip_list'),('Gzip · 51 components','gzip_tree'),
    ('Single counter','change_counter'),('Change 300 cells','change_grid'),('Leave 300 cells untouched','isolated_grid'),
    ('Change 50 child props','change_tree'),('Create 5,000 rows','create5k_list'),('Clear 5,000 rows','clear5k_list'),
    ('Unrelated counter · 1,000 rows','unrelated_list'),('Append one row','append_list'),('Reverse 1,000 rows','reverse_list'),
    ('Rows retained on reverse','keptReverse_list'),('5,000-row heap increase','delta_list'),('Route FCP','fcp_routes'),
    ('Edit to DOM','edit_counter'),('RPC · single client','latency_rpc1'),('RPC · eight clients','rate_rpc8')]:
    old=earlier[key]
    current=m[key]['zvelte']['median']
    before.append([label,m[key]['unit'],fmt(old),fmt(current),f'{(current/old-1)*100:+.1f}%' if old else 'From zero'])
table(['Workload','Unit','Earlier Rust','Current Rust','Change'],before)
block(f"The list now includes reconciliation code. Its compressed app size changed from {fmt(earlier['gzip_list'])} to {val('gzip_list')} KiB. On the same fixture the additional JavaScript heap for 5,000 mounted rows changed from {fmt(earlier['delta_list'])} to {val('delta_list')} MiB. More complex row bindings take a different path.")
old_routes=[r['info']['reused'] for r in json.loads(Path('baseline/browser.json').read_text()) if r['app']=='routes' and r['side']=='zvelte']
note(f"The old build retained the prerendered button in {sum(old_routes)} of {len(old_routes)} sessions. The new build retained it in {sum(a['reused'] for a in routed[0])} of {len(routed[0])}. The old list recreated rows on reversal. The current version reuses matching nodes even when their index changes. Compare the [earlier medians](baseline/summary.csv), [earlier environment](baseline/environment.json), [current fingerprints](data/environment.json) and [implementation notes](README.md).")
block(f"Compared with the previous Rust run, updating all 300 grid cells went from {fmt(earlier['change_grid'])} to {val('change_grid')} µs. Reversal went from {fmt(earlier['reverse_list'])} to {val('reverse_list')} ms. The baseline used a different DOM strategy, so the same visual result concealed a difference in focus and local state preservation.")
section('fit','Project fit','What to choose for a real project',
        'Use the measurements that correspond to the work your app actually does. A small Python tool, an editable data table and a routed public site place different demands on a framework.')
table(['Decision','Rust Zvelte · local build','Svelte 5 and SvelteKit'],[
    ['Small local tools','Very short local builds and small compressed artifacts. Python functions can live in the component.','A JavaScript build toolchain adds startup cost. The runtime can be shared across components.'],
    ['Long-lived lists','Retained the original elements. Check focus and row-local state in target browsers, especially those without moveBefore.','[Keyed each blocks](https://svelte.dev/docs/svelte/each) retained the tested elements across reordering and appending.'],
    ['State and styles','Plain assignments, typed state, scoped CSS and built-in utility engines.','[Runes](https://svelte.dev/docs/svelte/$state), scoped CSS and Vite integrations. Utility engines were outside these workloads.'],
    ['Backend','Python worker with HTTP, SSE and WebSocket support. Optional Rust via native libraries or browser WASM.','[SvelteKit server routes](https://svelte.dev/docs/kit/routing) use JS or TS. An existing Python service can expose an API to the browser.'],
    ['Routing and delivery','Static pages at build time. The current CLI has no production worker host. Keep server files private and review source maps.','[Kit adapters](https://svelte.dev/docs/kit/adapters) support static or server deployments. Only static builds and the development endpoint were tested.'],
    ['Tooling','The compiler uses the Rust standard library. This release binary is '+fmt(env['binary_bytes']/1024/1024)+' MiB. Editor support is on the project roadmap.','[Official editor tools](https://svelte.dev/docs/svelte/getting-started) and a configurable checker. Dependency install time was excluded.']])
note('For further work, profile large list moves, per-row heap use and JavaScript validation. Test real application components before making a framework choice.')
section('methods','Methods','Scope and reproducibility',
        f"{env['os']} · {env['kernel']} · {env['cpu']} · {env['cpus']} logical CPUs · {env['ram_kib']/1048576:.1f} GiB visible memory.")
block(f"{versions}. Plugin {v['@sveltejs/vite-plugin-svelte']}, adapter-static {v['@sveltejs/adapter-static']}, svelte-check {v['svelte-check']}, TypeScript {v['typescript']}, Node {env['node']}, npm {env['npm']}, {env['rust']}, Python {env['python']}, Playwright {v['playwright']} and Chromium {meta['version']}.")
block('Each paired CLI and browser round alternated the first tool. Tests used fresh processes or browser contexts after warm-ups. Median and p10–p90 describe observed samples. The ranges are descriptive and small differences can be noise. Sizes use binary units. All builds used minification, hashing and no source maps.')
block('This is one WSL laptop and one browser. Mobile performance, production HTTP capacity, long-running memory behavior, real network conditions, full accessibility, security and ecosystem quality cannot be inferred from these results. The development endpoint compares entire stacks. It cannot rank Python against JavaScript.')
block('Open the [measurement protocol](METHOD.md), [reproduction guide](README.md), [fixture generator](fixtures.mjs) or [CSV summary](data/summary.csv). Raw data includes [process records](data/process.json), [compiler batches](data/warm.json), [memory](data/memory.json), [assets](data/assets.json), [browser samples](data/browser.json), [development edits](data/dev.json), [HTTP requests](data/rpc.json) and [diagnostics](data/diagnostics.json).')
block('For implementation context see the [Zvelte DOM generator](../src/compiler/js_codegen.rs), [dev server](../src/devserver/server.rs), [project roadmap](../ROADMAP.md), [Svelte compiler API](https://svelte.dev/docs/svelte/svelte-compiler), [hydration API](https://svelte.dev/docs/svelte/imperative-component-api), [Svelte checker](https://svelte.dev/docs/cli/sv-check) and [static adapter](https://svelte.dev/docs/kit/adapter-static). All timings come from local runs.')
html.append('</section>')
Path('REPORT.md').write_text('\n\n'.join(md)+'\n')

links=''.join(f'<a href="#{slug}">{label}</a>' for slug,label in nav)
page=f'''<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Rust Zvelte vs Svelte · Local benchmark</title>
<style>{Path('report.css').read_text()}</style></head>
<body id="top">
<div class="top"><div class="strip"><span class="eyebrow"><span class="mark"><i></i><i></i><i></i></span>Framework benchmarks <span class="smallprint">/ WSL2</span></span>
<a href="#methods">{date} &nbsp; · &nbsp; Methods ↓</a></div></div>
<header><div class="zone"><div><span class="badge">5 test apps &nbsp; / &nbsp; 1 WSL2 machine</span>
<h1>Zvelte <em>vs</em> Svelte</h1><p>{lead}</p></div>
<div class="machine"><strong>Rust Zvelte {zversion} · local build</strong><br>Svelte {v['svelte']} · Vite {v['vite']}<br>SvelteKit {v['@sveltejs/kit']} · Node {env['node']}<br>{env['os']}<br>Chromium {meta['version'].split('.')[0]} · Headless</div></div>
<div class="hero">{cards}</div><nav>{links}</nav></header>
<div class="toolbar"><div class="tools"><div class="legend"><span class="z">Zvelte</span><span class="s">Svelte · Kit where marked</span></div>
<div class="actions"><div class="switch" role="group" aria-label="Bar chart statistics"><button id="median" aria-pressed="true">Median</button><button id="spread" aria-pressed="false">P10 – P90</button></div><button id="download">↓ Save CSV</button></div></div></div>
<main><p id="mode" class="hint" aria-live="polite">Each chart starts at zero and uses its own shared scale. Select P10 – P90 to inspect variation across runs.</p>
{''.join(html)}
<footer>Measured {date} · {versions} · <a href="#top">Back to top ↑</a></footer>
</main>
<script>
const med=document.querySelector('#median'), spread=document.querySelector('#spread'), mode=document.querySelector('#mode');
const help=mode.textContent;
function setRange(active){{
  document.body.classList.toggle('spread',active);
  med.setAttribute('aria-pressed',String(!active));
  spread.setAttribute('aria-pressed',String(active));
  mode.textContent=active?'Intervals span p10 to p90. The vertical mark is the median. File sizes are single measurements. Top figures stay at the median.':help;
}}
med.onclick=()=>setRange(false);
spread.onclick=()=>setRange(true);
document.querySelector('#download').onclick=()=>{{
  const url=URL.createObjectURL(new Blob([{json.dumps(csvfile.getvalue())}],{{type:'text/csv;charset=utf-8'}}));
  const link=document.createElement('a');
  link.href=url;link.download='zvelte-vs-svelte.csv';link.click();
  setTimeout(()=>URL.revokeObjectURL(url),1000);
}};
</script></body></html>'''
Path('index.html').write_text(page)
print('Wrote index.html, REPORT.md and data/summary.csv for',len(m),'paired metrics')
