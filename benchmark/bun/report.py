"""Render matched, checked samples without rerunning a toolchain."""
import csv, io, json, math, statistics as st
from collections import defaultdict
from pathlib import Path
from html import escape
import sys
base=Path(__file__).resolve().parent
pair='--zig-only' in sys.argv
here=base/'zig-vs-svelte' if pair else base
sys.path.insert(0,str(base.parent))
from stats import summarize

def read(name):
    return json.loads((here/'data'/f'{name}.json').read_text())
env,meta=read('environment'),read('browser-meta')
apps={'counter':'Counter','grid':'300 cells','tree':'50 children','tasks':'Task list','list':'Keyed list','routes':'4 routes'}
tools={'zvelte':'Rust Zvelte','zig':'Zig Zvelte','svelte':'Bun + Svelte'}
if pair:
    del tools['zvelte']
short=['Zig','Svelte'] if pair else ['Rust','Zig','Svelte']
count=len(tools)
samples=defaultdict(list)
def record(task,app,side,x):
    assert math.isfinite(x) and x>=0
    samples[task,app,side].append(x)
def check(rows,n,fixtures):
    assert len(rows)==n*len(fixtures)*count
    for app in fixtures:
        for side in tools:
            group=[r for r in rows if r['app']==app and r['side']==side]
            assert [r['round'] for r in group]==list(range(n))
            assert sorted(r['order'] for r in group)==sorted(list(range(count))*(n//count))
        for i in range(n):
            assert sorted(r['order'] for r in rows if r['app']==app and r['round']==i)==list(range(count))
builds=read('builds')
check(builds,6,apps)
for row in builds:
    for k,x in [('build',row['ms']),('cpu',row['cpu_ms'])]:
        record(k,row['app'],row['side'],x)
memory=read('memory')
check(memory,6,apps)
for row in memory:record('rss',row['app'],row['side'],row['kib']/1024)
assets=read('assets')
assert len(assets)==len(apps)*count
assert {(r['side'],r['app']) for r in assets}=={(side,app) for side in tools for app in apps}
for row in assets:
    for k in ['raw','gzip']:
        for js in [True,False]:
            total=sum(f[k] for f in row['files'] if not js or f['path'].endswith('.js'))
            record(('js_' if js else '')+k,row['app'],row['side'],total/1024)
pages=read('browser')
check(pages,12,apps)
for row in pages:
    app,side=row['app'],row['side']
    info=row['info']
    if app=='tasks':assert info['verified']
    if app=='routes':assert info['reused'] and info['returned']=='1'
    if app=='list':
        assert all(info[k]==1000 for k in ('keptReverse','keptAppend','keptOther'))
        record('heap',app,side,info['fullBytes']/1048576)
    for k,xs in row['metrics'].items():
        if app=='routes':continue
        assert len(xs)==(3 if app in ('list','tasks') else 5)
        record(k,app,side,st.median(xs)*(1 if app=='list' else 1000))
    for k in ('marker','load'):record(k,app,side,row['nav'][k])
dev=read('dev')
check([dict(r,app=str(r['script'])) for r in dev],6,('True','False'))
for row in dev:
    if row['script']:
        assert int(row['after'])==int(row['state'])+3
        record('script','counter',row['side'],row['edit'])
    else:
        for k in ('mounted','edit','html'):record(k,'counter',row['side'],row[k])
probe=read('grid-probe')
assert {r['side'] for r in probe}==tools.keys()
assert all(r['changed']['mutations']==300 and r['unrelated']['mutations']==0 for r in probe)

csv_buffer=io.StringIO()
writer=csv.writer(csv_buffer,lineterminator='\n')
writer.writerow(['task','app','tool','unit','n','median','p10','p90','minimum','maximum'])
def stat(task,app):
    groups=[summarize(samples[task,app,t]) for t in tools]
    assert len({x['n'] for x in groups})==1
    return groups
def fmt(x):
    return f"{x:,.{3 if x<1 else 2}f}"
def medians(task,app):
    return [g['median'] for g in stat(task,app)]
def names(task,app):
    return ' / '.join(map(fmt,medians(task,app)))
def lower(task):
    return [sum(v[i]==min(v) for v in (medians(task,a) for a in apps)) for i in range(count)]

date=env['utc'][:10]
title=('Zig ' if pair else '')+'Zvelte vs Bun + Svelte'
version=date+('' if pair else f" · Rust {env['rust'].split()[1]}")+f" · Zig {env['zig']} · Bun {env['bun']} · Svelte {env['npm']['svelte']} · Vite {env['npm']['vite']} · SvelteKit {env['npm']['@sveltejs/kit']}"
md=['# '+title,version,'[Offline charts](index.html) · [Method and reproduction](README.md) · [CSV](data/summary.csv)']
sections=[]
if (here/'data/zig-builds.json').is_file() and env['binary_sha256']['zig']==read('zig-builds')['binaries']['before']['sha256']:
    md.append('This run predates the native Zig parser. See the [separate Zig build comparison](ZIG_BUILDS.md).')
    sections.append('<p>This run predates the native Zig parser. See the <a href="zig-builds.html">separate Zig build comparison</a>.</p>')
nav=[]
def section(key,title,desc):
    nav.append(f'<a href="#{key}">{title}</a>')
    marker=f'SECTION {len(nav):02d}' if pair else f'{len(nav):02d} / {len(apps)} APPS'
    sections.append(f'<section id="{key}"><small>{marker}</small><h2>{title}</h2><p>{desc}</p><div class="deck">')
    md.extend(['## '+title,desc])
def end():
    sections.append('</div></section>')
def card(title,task,app,unit):
    values=stat(task,app)
    n=values[0]['n']
    label=f'{n} per tool' if n>1 else 'one build'
    top=max(r['p90'] for r in values) or 1
    sections.append(f'<figure><figcaption>{title}</figcaption><div class="sub">{unit} · {label}</div>')
    cols=[]
    for i,(side,r) in enumerate(zip(tools,values)):
        lo,mid,hi=[r[k]*100/top for k in ('p10','median','p90')]
        writer.writerow([task,app,side,unit]+[r[k] for k in ('n','median','p10','p90','low','high')])
        value=fmt(r['median'])
        band=fmt(r['p10'])+'–'+fmt(r['p90']) if n>1 else value
        cols.append(value+(f' ({band})' if n>1 else ''))
        sections.append(f'<div class="row {side}"><b>{short[i]}</b><div class="track"><i style="width:{mid:.4f}%"></i><em style="left:{lo:.4f}%;width:{hi-lo:.4f}%"></em><strong style="left:{mid:.4f}%"></strong></div><output>{value}</output><span class="band">{band}</span></div>')
    if pair:
        a,b=values
        overlap=n>1 and max(a['p10'],b['p10'])<=min(a['p90'],b['p90'])
        if a['median']==b['median']:
            note='Equal medians'
        elif overlap:
            note='P10–P90 ranges overlap'
        else:
            winner='Zig' if a['median']<b['median'] else 'Svelte'
            pct=100*(1-min(a['median'],b['median'])/max(a['median'],b['median']))
            metric={'KiB':'size','MiB':'memory'}.get(unit,'median time')
            note=f'{winner} · {pct:.1f}% lower {metric}'
        sections.append('<div class="reading">'+note+'</div>')
    sections.append('</figure>')
    md[-1]+=f'\n| {title} | {unit} | '+' | '.join(cols)+f' | {n} |'
def group(title,unit,rows):
    sections.append(f'<h3>{title}</h3>')
    md.append(f'### {title}\n\n| Workload | Unit | '+' | '.join(tools.values())+' | n each |\n| --- | --- |'+' ---: |'*(count+1))
    for task,app,label in rows:card(label,task,app,unit)
def all_apps(title,key,unit):
    group(title,unit,[(key,a,label) for a,label in apps.items()])

wins=lower('build')
leader=list(tools.values())[wins.index(max(wins))]
def observation(task,app,description,unit):
    rows=stat(task,app)
    fastest=sorted(range(count),key=lambda i:rows[i]['median'])
    i,j=fastest[:2]
    overlap=rows[i]['p90']>=rows[j]['p10']
    label=list(tools.values())[i]
    if pair:
        return (f"{label} had the lower median for {description} "
                f"({fmt(rows[i]['median'])} vs {fmt(rows[j]['median'])} {unit})."
                + (" The P10–P90 ranges overlap." if overlap else ""))
    return f"{label} had the lowest median for {description} ({fmt(rows[i]['median'])} {unit})."+(" The ranges of the two lowest medians overlap." if overlap else "")
if pair:
    summary=(f"{leader} had the lowest median build time on {max(wins)} of 6 apps. "
             "Both tools kept all 1,000 rows during reversal. An unrelated click caused zero grid mutations in either app.")
    observations=[observation('change','grid','updating all 300 cells','µs'),
                  observation('create','list','creating 1,000 rows','ms'),
                  observation('script','counter','updating a function','ms')]
else:
    summary=f"{leader} had the lowest median build time on {max(wins)} of 6 apps. All three kept every original row on reversal and made zero grid mutations on an unrelated click."
    grid=stat('change','grid')
    grid_overlap=max(r['p10'] for r in grid)<=min(r['p90'] for r in grid)
    observations=[observation('create','list','creating 1,000 rows','ms'),
                  observation('script','counter','updating a function','ms'),
                  ('Full-grid timing ranges overlap across all three tools. ' if grid_overlap else '')+
                  'Grid JavaScript after gzip in Rust, Zig and Svelte order was '+names('js_gzip','grid')+' KiB.']
md.extend([summary,*observations,'Values are medians. Parentheses give p10–p90. Each workload is separate. Smaller values mean less time, fewer bytes or less measured memory.'])
sections.append('<aside>' + ''.join('<p>'+escape(v)+'</p>' for v in observations)+'</aside>')
section('updates','UI updates','Each test runs in Chromium. Bun runs Vite for Svelte development and production builds. There is no Bun or Python process in the timed browser update path. Synthetic clicks include microtask flushing and exclude forced layout and paint.')
group('Reactive state','µs',[('change','counter','One counter click'),('burst','counter','Burst · per click'),('change','grid','Update all 300 cells'),('isolated','grid','Unrelated counter'),('change','tree','Update 50 child props')])
group('Task list','µs',[('add','tasks','Type and add'),('toggle','tasks','Toggle done'),('remove','tasks','Remove a task'),('reorder','tasks','Reverse 101 tasks')])
end()
section('lists','Keyed lists','This test forces layout after each action. Every result checks row text, IDs and node identity. Timings exclude screen presentation.')
group('Rows with integer keys','ms',[(k,'list',t) for k,t in [('create','Create 1,000'),('append','Append one row'),('reverse','Reverse 1,000'),('unrelated','Unrelated update'),('clear','Clear 1,001'),('create5k','Create 5,000'),('clear5k','Clear 5,000')]])
group('Retained V8 heap after forced collection','MiB',[('heap','list','With 5,000 rows')])
end()
section('development','Development','Both edits use fresh sessions on the counter. The script changes a function from returning 1 to returning 3. Timing stops on the visible DOM change. The next click had to add three, even if the component reset.')
group('Time to visible DOM','ms',[(k,'counter',t) for k,t in [('html','Start to HTML'),('mounted','Start to button'),('edit','Heading edit'),('script','Function edit')]])
data=[]
for side,name in tools.items():
    for script in [False,True]:
        rows=[r for r in dev if r['side']==side and r['script']==script]
        data.append([name,'Function' if script else 'Heading',str(sum(r['loads'] for r in rows)),str(sum(r['state']=='1' for r in rows))+' / 6',str(sum(r['kept'] for r in rows))+' / 6' if script else '—'])
headers=['Tool','Edit','Page loads','Count kept','Button kept']
md.append('| '+' | '.join(headers)+' |\n| --- | --- | --- | --- | --- |\n'+'\n'.join('| '+' | '.join(row)+' |' for row in data))
sections.append('<div class="scroll"><table><tr>'+''.join(f'<th>{x}</th>' for x in headers)+'</tr>'+''.join('<tr>'+''.join(f'<td>{x}</td>' for x in row)+'</tr>' for row in data)+'</table></div>')
note='A component can reset its state without a page reload. The button identity check applies only to function edits in this specific component. Template structure, SSR or backend changes can cause a reload.'
sections.append('<p>'+note+'</p>')
md.append(note)
end()
build_note=('Fresh CLI processes with warm caches. Zig parses common Python syntax directly and falls back to CPython on the task list. Bun runs Vite with the official Svelte plugin and bundles dependencies. The four-route app also uses SvelteKit and adapter-static. These are end-to-end toolchain times.' if pair else
            'Fresh release builds, warm filesystem and dependency caches. Rust uses RustPython. The Zig CLI links CPython for Python syntax. The Bun command runs the official Svelte plugin and Vite bundling pipeline. These commands perform different work.')
section('build','Build tools',build_note)
all_apps('Elapsed time','build','ms')
all_apps('User and system CPU time','cpu','ms')
all_apps('Peak build RSS · separate GNU time launches','rss','MiB')
end()
section('output','Output size','Each emitted site file is counted once, excluding private manifests. Gzip uses level 9 separately per file. The four-route app counts all pages. Browser timings use uncompressed local files.')
for title,key in [('External JavaScript','js_raw'),('Gzip JavaScript','js_gzip'),('Complete site','raw'),('Gzip site','gzip')]:all_apps(title,key,'KiB')
end()
section('loading','Page load','Fresh pages on one in-memory HTTP server. The first button can exist before hydration or event attachment. Load times use loopback with no network shaping.')
all_apps('First button detected','marker','ms')
all_apps('Navigation to load event','load','ms')
end()
order_note=('The tools alternated first position equally for each app and edit. Both used the archived six-app suite.' if pair else
            'All six execution orders were used equally. The same archived fixtures were used for the two Zvelte binaries.')
method=f"{env['cpu']} · {env['kernel']} · Chromium {meta['version']} · CPython parser {env['parser']}. {len(builds)} timed builds, {len(memory)} separate peak memory measurements, {len(pages)} fresh browser contexts and {len(dev)} development sessions. {order_note} Each side passed the DOM assertions. Results describe one WSL2 host and one browser. P10–P90 shows observed variation. It is not a confidence interval. Small differences and overlapping ranges need repeat measurements. No backend throughput or production load test was run."
md.extend(['## Method',method])
(here/'REPORT.md').write_text('\n\n'.join(md)+'\n')
(here/'data/summary.csv').write_text(csv_buffer.getvalue())
template=(here/'template.html').read_text()
css=(base/'report.css').read_text()
if pair:
    css+=(here/'pair.css').read_text()
for k,v in dict(date=date,version=version,summary=summary,nav=''.join(nav),sections=''.join(sections),css=css,csv=json.dumps(csv_buffer.getvalue()),method=escape(method),
                buildgrid=names('build','grid'),grid=names('change','grid'),reverse=names('reverse','list'),script=names('script','counter')).items():
    template=template.replace('@@'+k+'@@',v)
assert '@@' not in template
(here/'index.html').write_text(template)
print(len(samples)//count,'charts')
