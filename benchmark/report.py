"""Render the same results to a portable HTML document, CSV and Markdown."""
from stats import collect, read, summarize
from statistics import median
from pathlib import Path
from hashlib import sha256
from html import escape as esc
import csv, json, re, io, math

m=collect()
env=read('environment')
meta=read('browser-meta')
v=env['npm_versions']
sides=['zvelte','svelte']
labels=['Zvelte','Svelte']
apps=['counter','list','grid','tree','tasks','routes']
names=['Counter','Keyed list','300 bindings','50 children','Task list','4 routes · Kit']
# Fail if a partial rerun left stale samples, unmatched pairs or a missing app.
for name,rounds,fixtures in [('browser',10,apps),('memory',6,apps),('dev',8,['counter']),('script-edits',8,['counter']),('released-script-edits',8,['counter'])]:
    records=read(name)
    keys={(r['side'],r.get('app','counter'),r['round']) for r in records}
    assert len(keys)==len(records)==rounds*len(fixtures)*2
    assert keys=={(s,a,i) for s in sides for a in fixtures for i in range(rounds)}
    for a in fixtures:
        for s in sides:
            rows=[r for r in records if r['side']==s and r.get('app','counter')==a]
            assert sum(x['order'] for x in rows)==rounds//2
            assert [r['round'] for r in rows]==list(range(rounds))
for row in read('browser'):
    if row['app']=='tasks': assert row['info']['verified']
    if row['app']=='routes': assert row['info']['reused'] and row['info']['returned']=='1'
    if row['app']=='list': assert all(row['info'][k]==1000 for k in ('keptOther','keptReverse','keptAppend'))
assert len(read('assets'))==len(apps)*2
assert len(read('rpc'))==32 and all(len(batch['ms'])==100 for batch in read('rpc'))
fixtures=read('fixtures')
assert env['fixture_sha256']=={k:sha256(v.encode()).hexdigest() for k,v in fixtures.items()}
assert all('<script lang="py">' in text for path,text in fixtures.items() if path.endswith('.zvelte'))
csvfile=io.StringIO()
writer=csv.writer(csvfile,lineterminator='\n')
fields=['n','median','p10','p90','low','high']
writer.writerow(['metric','fixture','unit','side']+fields)
for key,row in sorted(m.items()):
    for side in sides:
        writer.writerow([row['task'],row['app'],row['unit'],side]+[row[side][k] for k in fields])
        count={'build_ms':10,'build_cpu_ms':10,'check_ms':4,'check_cpu_ms':4,'compile':30,
               'html':8,'mounted':8,'edit':8,'script':8,'released_script':8,'raw':1,'gzip':1,'js_raw':1,'js_gzip':1,'rss':6,'rate':8,'latency':8,'tail':8}.get(row['task'],10)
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
md=['# Zvelte Python frontend vs official Svelte','[Interactive report](index.html) · [Methods](METHOD.md) · [Reproduce](README.md) · [CSV](data/summary.csv)']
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
def series(key,n=6):
    return [(label,key+'_'+app) for label,app in list(zip(names,apps))[:n]]
def chart(title,sub,rows,*,data=m,tools=sides,names=labels):
    result='<figure><h3>'+esc(title)+'</h3><div class="subtitle">'+esc(sub)+'</div>'
    md.append('### '+title+'\n\n'+sub)
    lines=['| Workload | Unit | '+' | '.join(names)+' | n each |','| --- | --- |'+' ---: |'*(len(tools)+1)]
    top=max(data[key][s]['p90'] for _,key in rows for s in tools)
    result+=f'<div class="axis">Shared scale &nbsp; 0 – {fmt(top)} {data[rows[0][1]]["unit"]}</div>'
    for label,key in rows:
        r=data[key]
        unit=r['unit']
        n=r['zvelte']['n']
        cells=[]
        result+=f'<div class="entry"><div class="metric">{esc(label)}<small>{unit}</small></div>'
        for i,s in enumerate(tools):
            a=r[s]
            lo,mid,hi=[a[f]*100/top if top else 0 for f in ('p10','median','p90')]
            number=fmt(a["median"])
            spread=fmt(a['p10'])+' – '+fmt(a['p90']) if n>1 else number
            cells.append(f'{number} ({spread})' if n>1 else number)
            tip=f"{label} · {names[i]} · median {number} {unit} · n = {n} · min {fmt(a['low'])} · max {fmt(a['high'])}"
            result+=f'''<div class="stat {s[0]}" title="{esc(tip)}"><span class="rowname">{names[i]}</span>
              <span class="track" aria-hidden="true"><span class="fill" style="width:{mid:.5f}%"></span>
              <span class="whisk" style="left:{lo:.5f}%;width:{hi-lo:.5f}%"></span><span class="pin" style="left:{mid:.5f}%"></span></span>
              <output>{number}</output><span class="range">{spread}</span></div>'''
        lines.append(f'| {label} | {unit} | {" | ".join(cells)} | {n} |')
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
versions=f"Zvelte Python frontend (Rust source · CLI {zversion} · after v0.7.0 · {env['git'][:7]}) · Svelte {v['svelte']} · Vite {v['vite']} · SvelteKit {v['@sveltejs/kit']}"
build_wins=sum(m['build_ms_'+a]['zvelte']['median']<m['build_ms_'+a]['svelte']['median'] for a in apps)
gzip_wins=sum(m['gzip_'+a]['zvelte']['median']<m['gzip_'+a]['svelte']['median'] for a in apps)
def faster(metric):
    z,s=[m[metric][side]['median'] for side in sides]
    return 'Zvelte' if z<s else 'Svelte' if s<z else 'Neither'
def overlaps(metric):
    row=m[metric]
    return max(row[s]['p10'] for s in sides)<=min(row[s]['p90'] for s in sides)

grid_lead=('Full-grid timing ranges overlapped.' if overlaps('change_grid')
           else f"{faster('change_grid')} had the lower median when all 300 cells changed.")
lead=(f"Zvelte had shorter builds on {build_wins} of 6 apps and smaller gzip totals on {gzip_wins} of 6. "
      f"The unrelated grid update took {val('isolated_grid')} µs in Zvelte and {val('isolated_grid',1)} µs in Svelte. "
      f"{grid_lead} Both retained all 1,000 keyed rows.")
md.extend([date+' · '+versions,lead,'Tables give medians with the 10th–90th percentile range in parentheses. Each n counts observations per tool. Sizes are measured once. Kit means SvelteKit on the Svelte side.'])
intro=[('build_ms_tasks','Build · task list','Fresh CLI process, warm caches'),
       ('reverse_list','Reverse · 1,000 rows','Same DOM nodes, layout included'),
       ('edit_counter','Save to updated DOM','One heading changed in development')]
cards=''
for key,title,note_text in intro:
    cards+=f'''<article><div class="label">{title}</div><div class="pair"><span class="z">{val(key)}</span> <small>vs</small> <span class="s">{val(key,1)}</span> <small>ms</small></div><p>{note_text}</p></article>'''
    md.append(f'- **{title}** — Zvelte {val(key)} ms, Svelte {val(key,1)} ms.')
section('results','Overview','Where does each frontend save time?',
        'Each row compares the same action in ten fresh Chromium contexts per tool. Bar length shows how much lower the smaller median was, relative to the larger one. The direction count shows how often that side took less time in paired rounds. Overlapping p10–p90 ranges warrant caution.')
tasks=[
    ('Increment once','change_counter'),('Burst · per click','burst_counter'),
    ('Update 300 cells','change_grid'),('Unrelated grid update','isolated_grid'),
    ('Update 50 child props','change_tree'),('Add a task','add_tasks'),('Toggle a task','toggle_tasks'),
    ('Reverse 101 tasks','reorder_tasks'),('Remove a task','remove_tasks'),
    ('Create 1,000 rows','create_list'),('Append one row','append_list'),('Reverse 1,000 rows','reverse_list'),
    ('Unrelated list update','unrelated_list'),('Clear 1,001 rows','clear_list'),
    ('Create 5,000 rows','create5k_list'),('Clear 5,000 rows','clear5k_list')]
html.append('<figure class="compare"><div class="headrow"><b>Browser operation</b><b class="z">← Zvelte lower</b><b class="s">Svelte lower →</b><b>Paired rounds</b></div>')
md.append('| Operation | Zvelte | Svelte | Lower median | Paired rounds lower | P10–P90 overlap |\n|---|---:|---:|---|---:|---|')
for name,k in tasks:
    a,b=(m[k][s] for s in sides)
    lower,other=(a,b) if a['median']<=b['median'] else (b,a)
    label='Zvelte' if lower is a else 'Svelte'
    delta=(1-lower['median']/other['median'])*100
    agree=sum(x<y for x,y in zip(lower['values'],other['values'],strict=True))
    overlap=max(a['p10'],b['p10'])<=min(a['p90'],b['p90'])
    caption=f'{delta:.1f}%'
    if delta==0: label='Even'
    note_text='overlap' if overlap else 'separate'
    tip=f"{name} · Zvelte {val(k)} {m[k]['unit']} · Svelte {val(k,1)} {m[k]['unit']}"
    html.append(f"""<div class="race" title="{esc(tip)}"><span>{name}</span>
      <div class="lane {label[0].lower()}"><i style="width:{delta/2:.3f}%"></i><b>{label} {caption}</b></div>
      <small>{agree}/10 · {note_text}</small></div>""")
    md.append(f"| {name} | {val(k)} {m[k]['unit']} | {val(k,1)} {m[k]['unit']} | {label} {caption} | {agree}/10 | {note_text} |")
md[-len(tasks)-1:]=['\n'.join(md[-len(tasks)-1:])]
html.append('</figure>')
note('The first nine rows measure event handling and DOM updates without forcing layout. The last seven include a layout read. The gap chart always uses medians. Use the detailed charts below for units and ranges. No single score is computed.')
# The previous run also used Python components. Only compare matching inputs.
base=Path('baseline/v070')
old_env=json.loads((base/'environment.json').read_text())
assert old_env['fixture_sha256']==env['fixture_sha256'], 'Python baseline and current fixture sources differ'
old_assets=json.loads((base/'assets.json').read_text())
old_probe=json.loads((base/'grid-probe.json').read_text())
old={(r['metric']+'_'+r['fixture'],r['side']):float(r['median']) for r in csv.DictReader((base/'summary.csv').read_text().splitlines())}
def difference(before,after):
    return f'{100*(after/before-1):+.1f}%' if before else '—'
def script_chart(field,title):
    rows=[]
    for app,name in zip(apps,names):
        before=next(x for x in old_assets if x['side']=='zvelte' and x['app']==app)
        prev=sum(f[field] for f in before['files'] if f['path'].endswith('.js'))/1024
        key='js_'+field+'_'+app
        rows.append((name,prev,*[m[key][side]['median'] for side in sides]))
    limit=max(max(row[1:]) for row in rows)
    result=f'<figure class="scripts"><h3>{title}</h3><div class="subtitle">External JS only · KiB · one build per app</div><div class="axis">Shared scale &nbsp; 0 – {fmt(limit)} KiB</div>'
    md.append('### '+title+' (KiB)\n\n| App | Prior Zvelte | Zvelte | Change | Svelte |\n| --- | ---: | ---: | ---: | ---: |')
    for name,before,now,other in rows:
        delta=difference(before,now)
        result+=f'<div class="entry"><div class="metric">{esc(name)}<small>Zvelte {delta}</small></div>'
        for cls,label,num in [('past','Prior Zvelte',before),('z','Zvelte',now),('s','Svelte',other)]:
            result+=f'<div class="stat {cls}"><span class="rowname">{label}</span><span class="track" aria-hidden="true"><span class="fill" style="width:{100*num/limit:.4f}%"></span></span><strong>{fmt(num)}</strong></div>'
        result+='</div>'
        md[-1]+=f'\n| {name} | {fmt(before)} | {fmt(now)} | {delta} | {fmt(other)} |'
    return result+'</figure>'

section('changes','Rust changes','What changed after the 0.7.0 frontend?',
        f"The [previous build](baseline/v070/summary.csv) used the same {len(fixtures)} inputs. Its 43 Rust and JavaScript source hashes match tag v0.7.0. It was measured before the version bump and reports CLI 0.6.0. The latest build uses post-release Rust source. The script-edit section also tests the actual PyPI wheel.")
block(f"Changing all 300 grid cells took {fmt(old['change_grid','zvelte'])} µs previously and {val('change_grid')} µs now. The Svelte medians were {fmt(old['change_grid','svelte'])} and {val('change_grid',1)} µs. Unrelated clicks read {old_probe[0]['unrelated']['dataReads']} grid text values before and {read('grid-probe')[0]['unrelated']['dataReads']} now.")
block('The Rust compiler now emits one loop for adjacent arithmetic elements with the same structure, keeps one text node per element and shares setup for simple display components. It can also skip work for unchanged nested fields and derived inputs. The [nested-state check](checks/dependencies.mjs) covers correctness outside the timing runs.')
charts(script_chart('raw','Generated JavaScript'),script_chart('gzip','JavaScript after gzip'))
raw_wins=sum(m['js_raw_'+a]['zvelte']['median'] < m['js_raw_'+a]['svelte']['median'] for a in apps)
block(f"Zvelte shipped less raw JavaScript in {raw_wins} of 6 apps. The 50-child case used {val('js_raw_tree')} KiB for Zvelte and {val('js_raw_tree',1)} KiB for Svelte. After gzip the scripts occupied {val('js_gzip_tree')} KiB and {val('js_gzip_tree',1)} KiB respectively.")
block('Each external script is counted once. HTML, CSS and inline scripts are excluded here. The output section includes every generated file. Shared helpers can reduce large bundles and add overhead to small ones.')
history=[]
for label,key in [('Save heading','edit_counter'),('Start to button','mounted_counter'),('Unrelated grid click','isolated_grid'),('Change 300 cells','change_grid'),('Change 50 props','change_tree'),('One counter click','change_counter'),('Add a task','add_tasks'),('Reverse 1,000 rows','reverse_list'),*[('Build '+label.lower(),key) for label,key in series('build_ms')]]:
    before,prior_s=(old[key,side] for side in sides)
    history.append([label+' · '+m[key]['unit'],fmt(before),val(key),difference(before,m[key]['zvelte']['median']),fmt(prior_s),val(key,1)])
table(['Median','Prior Zvelte','Zvelte','Zvelte Δ','Prior Svelte','Svelte'],history)
slower=[sum(m['build_ms_'+a][side]['median']>old['build_ms_'+a,side] for a in apps) for side in sides]
block(f"Compared with the prior run, fresh-process build times increased on {slower[0]} of 6 apps for Zvelte and {slower[1]} of 6 for Svelte. The dev cache only lives inside the running Zvelte server. It cannot accelerate separate CLI launches.")
note('A negative change means fewer bytes or less time. Runs took place separately, so timing changes can include machine noise. The Svelte rerun gives context for that variation. An improvement in one interaction does not predict another. The heading edit includes detection, compilation, delivery and DOM observation. It cannot isolate compiler time or predict the cost of a script edit.')
block('Inspect the [prior environment](baseline/v070/environment.json), [prior files](baseline/v070/assets.json), [prior grid probe](baseline/v070/grid-probe.json) and [prior edit sessions](baseline/v070/dev.json).')

# Optional matched control. Ignore archived observations for different built files.
comparison=Path('data/release-comparison.json')
if comparison.is_file():
    control=read('release-comparison')
    matched=[r for r in read('assets') if r['app'] in ('grid','tree')]
    if control['assets']==matched and control['version']==meta['version']:
        samples=control['results']
        assert len(samples)==72
        block('Direct release check · In a separate run we rotated the PyPI wheel, Rust checkout and Svelte through all six execution orders twice. All three used the same Chromium process with fresh contexts. The wheel generated byte-identical grid and child files to the archived baseline. Values below are µs per click, with p10–p90 in parentheses.')
        rows=[]
        controls={}
        tools=["wheel",*sides]
        for app,task,label in [('grid','change','Change all 300 cells'),('grid','isolated','Unrelated grid click'),('tree','change','Change 50 props')]:
            values=[]
            for side in tools:
                group=[r for r in samples if r['side']==side and r['app']==app]
                assert [r['round'] for r in group]==list(range(12))
                assert sorted(r['order'] for r in group)==[0]*4+[1]*4+[2]*4
                assert all(len(r['metrics'][task])==5 for r in group)
                values.append(summarize([median(r['metrics'][task])*1000 for r in group]))
            key=task+'_'+app
            controls[key]=dict(zip(tools,values),unit='µs')
            wins=sum(b<a for a,b in zip(values[0]['values'],values[1]['values']))
            rows.append((f"{label} · source beat wheel {wins}/12",key))
        html.append(chart('Direct comparison with PyPI 0.7.0','12 fresh contexts per tool and app · synthetic clicks',rows,
                          data=controls,tools=tools,names=['Wheel','Zvelte','Svelte']))
        note('These [72 observations](data/release-comparison.json) are separate from the main charts and CSV. Each count shows how often the Rust checkout took less time than the wheel. The timings include synthetic clicks and DOM work without forced layout or paint.')
block('For older experiments, see the [original Python baseline](baseline/python/summary.csv) and [intermediate run](baseline/intermediate/summary.csv). Neither is pooled with the current samples.')
section('tasks','Task list','What does editing a task cost?',
        'Both forms trim input, reject blanks and keep a live remaining count. Each cycle adds 100 records to one existing task, toggles the new records, reverses all 101 and deletes the additions. Both sides retained the same row elements through the reorder.')
charts(chart('Form and row actions','Microseconds per operation · 3 cycles per page · 10 pages per side',[
    ('Type and submit one task','add_tasks'),('Toggle completion','toggle_tasks'),('Reverse 101 records','reorder_tasks'),('Remove one record','remove_tasks')]),
    chart('Single update vs burst','Microseconds per click · two different flushing schedules',[
    ('Flush after each click','change_counter'),('Flush after 1,000 clicks','burst_counter')]))
block('Zvelte compiles Python syntax to JavaScript with the local Rust compiler. Svelte uses reactive objects and a derived count. In the burst test, work may be batched until the last click. Both counters ended at 10,050. Neither timing measures screen refresh or a person typing.')
html.append('<details><summary>Inspect the two task-list components</summary><div class="sourcepair">')
for side in sides:
    key=side+'/tasks/App.'+side
    html.append('<pre><b>'+esc(key)+'</b>\n\n'+esc(fixtures[key])+'</pre>')
html.append('</div></details>')
block('The [fixture archive](data/fixtures.json) contains both input sets. The Python task list uses a compiled count over a filtered list. The Svelte derived value uses a counting loop. Both avoid allocating a filtered array for the count.')
section('build','Toolchain','How long does a build take?',
        'Five client apps use Svelte with its official Vite plugin. The four-route site and the separate API test use SvelteKit. Zvelte uses its release binary throughout. The command measurements include process startup and the work each tool requires to deliver the app.')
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
block(f"The 51-component app occupied {val('raw_tree')} KiB in Zvelte and {val('raw_tree',1)} KiB in Svelte before compression. With gzip those totals were {val('gzip_tree')} and {val('gzip_tree',1)} KiB. A small download can still leave more source for the browser to process.")
note('A 4-route total includes every prerendered page and shared chunk once. A visitor may fetch only some files. The browser tests used uncompressed localhost responses. Compressed sizes here are estimates of payload bytes, with no HTTP overhead.')
section('runtime','Browser','Which changes are expensive?',
        'A synthetic click changes a scalar, all 300 grid values or all 50 child props. The isolated grid click changes only a second counter. These timings include microtask flushing and exclude forced layout and paint. Each observation summarizes five batches in a fresh page.')
charts(chart('Update work per click','10 contexts per side · microseconds · lower is faster',[
    ('Single counter','change_counter'),('Change 300 cells','change_grid'),('Leave 300 cells untouched','isolated_grid'),('Update 50 child props','change_tree')]),
    chart('JavaScript heap','10 contexts · retained V8 heap after forced garbage collection',[
    ('Empty list after use','emptyBytes_list'),('With 5,000 rows','fullBytes_list'),('Paired increase','delta_list')]))
probe=read('grid-probe')
assert [x['side'] for x in probe]==sides
table(['Grid probe · one click outside timing','Zvelte','Svelte'],[[label]+[str(r[control][field]) for r in probe] for label,control,field in [
    ('Unrelated click · text data reads','unrelated','dataReads'),
    ('Unrelated click · DOM mutations','unrelated','mutations'),
    ('Grid increment · text data reads','changed','dataReads'),
    ('Grid increment · DOM mutations','changed','mutations')]])
block('An independent [DOM probe](data/grid-probe.json) counted reads through the text data getter and mutations inside the grid. Zvelte groups the 300 arithmetic expressions under the count key. Other expressions that call functions or read mutable objects still take a conservative path. Neither side rewrote cells during the unrelated update. Getter reads are only one kind of browser work.')
block('Heap figures cover retained JavaScript memory and exclude native DOM and GPU memory.')
block(f"Changing all 300 cells took {val('change_grid')} µs per click for Zvelte and {val('change_grid',1)} µs for Svelte. Updating only the second counter took {val('isolated_grid')} µs and {val('isolated_grid',1)} µs respectively. The list heap test uses integer keys and simple rows. Components with actions or local state can retain more memory.")
grid=m['change_grid']
if max(grid[s]['p10'] for s in sides) <= min(grid[s]['p90'] for s in sides):
    note('The middle 80% of full-grid timings overlap. The medians alone do not establish a consistent advantage.')
if (old['change_grid','zvelte']<old['change_grid','svelte']) != (faster('change_grid')=='Zvelte'):
    block('The lower median switched sides between the previous build and the current run. Svelte timings changed too. Treat changes in rank cautiously.')
section('lists','Lists','Did the same 1,000 rows survive?',
        'Both templates use unique integer keys. The harness verifies the visible text and ID of every row after each step, then compares actual DOM objects. The results below include synchronous layout. They do not include screen presentation.')
charts(chart('Make and clear rows','10 contexts · median of 3 cycles per context',[
    ('Create 1,000','create_list'),('Clear 1,001','clear_list'),('Create 5,000','create5k_list'),('Clear 5,000','clear5k_list')]),
    chart('Change an existing list','1,000 starting rows · forced layout after each action',[
    ('Increment an unrelated counter','unrelated_list'),('Append one row','append_list'),('Reverse the list','reverse_list')]))
table(['Existing nodes retained','Zvelte','Svelte'],[[label,val(key)+' / 1,000',val(key,1)+' / 1,000'] for label,key in [
    ('Unrelated counter','keptOther_list'),('Append','keptAppend_list'),('Reverse by key','keptReverse_list')]])
block(f"Creating 5,000 rows took {val('create5k_list')} ms and {val('create5k_list',1)} ms. Their p10–p90 intervals {'overlap' if overlaps('create5k_list') else 'are separate'}. For reversing 1,000 existing rows the intervals were {val('reverse_list',0,'p10')}–{val('reverse_list',0,'p90')} ms and {val('reverse_list',1,'p10')}–{val('reverse_list',1,'p90')} ms.")
note('Both implementations passed a reference equality check for every original row on all three actions. A separate [browser test](checks/runtime.mjs) also checks focus, typed values, object replacement, row actions, nested components and slot updates in Zvelte. Moving many live nodes can cost more than discarding them. The benchmark includes forced layout.')
section('loading','Loading','What the browser sees first',
        'Ten fresh browser contexts per app, one local static server, uncompressed responses and no network throttling. The first button is a DOM marker, including the submit button on the task list. First contentful paint measures visible content. Neither establishes that event handlers are ready.')
charts(chart('First contentful paint','Browser paint timing · navigation start to FCP',series('fcp')),
       chart('First button in the DOM','Mutation observer · navigation start to DOM presence',series('marker')))
routed=[[r['info'] for r in read('browser') if r['side']==s and r['app']=='routes'] for s in sides]
table(['Four-route site','Zvelte','SvelteKit'],[
    ['HTML files checked','4','4'],['Root page requests',val('requests_routes'),val('requests_routes',1)],
    ['Original button retained']+[f"{sum(a['reused'] for a in rows)} of {len(rows)}" for rows in routed],
    ['Counter on return after one click']+[', '.join(sorted(set(a['returned'] for a in rows))) for rows in routed]])
block('Both sites passed client navigation and retained the original prerendered button. The harness checked its click handler after startup. This demonstrates reuse on this page. FCP and button appearance do not measure hydration duration. Zvelte uses a shared root counter and Kit uses a shared layout. Both preserve the value across all four pages.')
section('dev','Dev loop','Starting the app and editing it are different waits',
        'Each session starts a server, opens the counter, clicks once, then changes the heading in the source file. Startup includes a local HTTP probe. The edit timer ends when the new text is present in Chromium.')
charts(chart('Development counter','8 fresh sessions per side · warm dependencies',[
    ('First successful HTML response','html_counter'),('Button detected from startup','mounted_counter'),('Save to updated heading','edit_counter')]),linechart('edit_counter'))
sessions=[[r for r in read('dev') if r['side']==s] for s in sides]
table(['After editing','Zvelte','Svelte + Vite'],[
 ['Full page loads']+[str(sum(x['loads'] for x in rs))+' in 8 edits' for rs in sessions],
 ['Counter still at 1']+[str(sum(x['state']=='1' for x in rs))+' of 8' for rs in sessions]])
block('Rust Zvelte reuses parsed components when their source matches. This client-only heading edit can reuse generated JS with source maps disabled. EventSource sends the changed text to mounted nodes. Compatible CSS edits can also patch in place. The separate script test checks function replacement. Structural changes still reload the page. Vite uses its own HMR channel. The state result applies only to this edit. The 5 ms HTTP probe interval limits startup precision.')
block(f"On this heading, the Zvelte median went from {fmt(old['edit_counter','zvelte'])} ms to {val('edit_counter')} ms. The Svelte median went from {fmt(old['edit_counter','svelte'])} ms to {val('edit_counter',1)} ms. Both counters live in the edited component. Other component boundaries can yield different state retention.")
block('Two separate, untimed checks cover [state and focus after text and style edits](checks/hot.mjs) and [cache reuse when one of 51 components changes](checks/incremental.mjs). The latter compares artifact modification times, node identity and recovery after a parse error.')
section('script-hmr','Script HMR','Does the new handler keep the old state?',
        'In a separate counter, the step function controls both the visible step and the click handler. After one click we changed its return value from 1 to 3. The timer ends when the new step appears. A second click must add exactly three. Each side ran eight sessions after a discarded pair.')
charts(chart('Save to visible change','Current source versus Svelte · separate sets of 8 sessions',[
        ('Text edit · heading','edit_counter'),('Script edit · step function','script_counter')]),
       chart('Script edit across runs','Each row compares the two tools within one run · milliseconds',[
        ('Prior pair · PyPI 0.7.0 and Svelte','released_script_counter'),('Latest pair · source and Svelte','script_counter')]))
edit_rows=[]
for condition,source in [('PyPI 0.7.0','released-script-edits'),('Current source','script-edits')]:
    for side in sides:
        group=[r for r in read(source) if r['side']==side]
        assert all(int(r['state'])+3 == int(r['after']) for r in group)
        edit_rows.append([condition if side=='zvelte' else 'Svelte · '+('earlier pair' if source.startswith('released') else 'latest pair'),
            str(sum(r['loads'] for r in group)),str(sum(r['state']=='1' for r in group))+' / 8',
            str(sum(r['kept'] for r in group))+' / 8','8 / 8'])
table(['Script edit','Page loads','Count kept','Same button','Correct next click'],edit_rows)
block(f"The installed Zvelte wheel took {val('released_script_counter')} ms. The post-release Rust build took {val('script_counter')} ms. Svelte measured {val('released_script_counter',1)} ms and {val('script_counter',1)} ms in the corresponding pairs. Inspect [wheel samples](data/released-script-edits.json) and [source samples](data/script-edits.json).")
note('The new dev server replaces compatible Python function bodies through a versioned script. This test keeps the state declaration, handler signature and template fixed. State schema, lifecycle, SSR or backend changes can still reload the page. An independent test covers focus, form values and worker replacement.')
section('api','Separate API test','Development HTTP, measured separately',
        'A Python client sent the same JSON and checked the sum of 128 integers on every response. Zvelte used its Python worker. SvelteKit used a JavaScript server route. The client opened a fresh local connection per POST. These results apply to the development stacks.')
charts(chart('Response time','8 batches × 100 requests per condition · lower is faster',[
    ('1 client · typical request','latency_rpc1'),('1 client · batch p95','tail_rpc1'),('8 clients · typical request','latency_rpc8'),('8 clients · batch p95','tail_rpc8')]),
    chart('Completed requests per second','Median batch rate · higher is better',[
    ('1 sequential client','rate_rpc1'),('8 concurrent clients','rate_rpc8')]))
note('The Rust server waits for socket readiness on Linux and reuses a buffered Python worker. Client overhead, HTTP parsing, serialization and development middleware are all included. The harness verified the sum on all 3,200 measured responses. Production throughput and language speed cannot be inferred from these short batches.')
section('checks','Diagnostics','What does a passing check mean?',
        'Zvelte checks the component graph and template references. The Svelte checker also runs compiler, accessibility, CSS and language diagnostics. These commands have different responsibilities. The probes below show why comparing speed alone would be misleading.')
charts(chart('Component checks','4 launches per side · svelte-check with --no-tsconfig',series('check_ms',5)),
       chart('CPU time per check','4 launches · user plus system time',series('check_cpu_ms',5)))
diagnostics=read('diagnostics')
table(['Single-file probe','Zvelte check','svelte-check'],[[z['label'],z['status'],s['status']] for z,s in zip(diagnostics[::2],diagnostics[1::2])])
probe=next(r for r in diagnostics if r['label']=='Unknown template variable' and r['side']=='svelte')
block('Accepted means the process exited successfully without a reported warning. The invalid assignment used Python syntax in Zvelte and JavaScript syntax in Svelte. With JS diagnostics enabled, the separate [checkJs probe](data/check-js.log) shows how Svelte diagnostics depend on configuration.')
section('fit','Scope','What does the comparison cover?',
        'The Python frontend shipped in version 0.7.0. These results use newer compiler and development server changes from the Rust checkout. All six Zvelte apps use Python syntax, including the 50 child files in the component tree. The Svelte side uses the official npm compiler and Vite plugin.')
block(f"Adding a task took {val('add_tasks')} µs in Zvelte and {val('add_tasks',1)} µs in Svelte. The unrelated grid counter took {val('isolated_grid')} µs and {val('isolated_grid',1)} µs respectively. These gaps are fractions of a millisecond. The difference on a large list reversal was {fmt(abs(m['reverse_list']['zvelte']['median']-m['reverse_list']['svelte']['median']))} ms including layout. Choose the workload closest to your app.")
table(['Area','Zvelte Python frontend','Official Svelte'],[
    ['Source','Python subset, templates and scoped CSS','Svelte 5 runes, JavaScript, templates and scoped CSS'],
    ['Browser','Rust emits JavaScript ahead of time. No Python interpreter or RPC requests in these six apps.','Vite bundles compiled JavaScript and Svelte runtime code.'],
    ['List strategy','Array replacement for the integer list and mutations for the task list.','Raw state for immutable list replacements and reactive objects for tasks.'],
    ['Toolchain','RustPython parses UI scripts. The measured CLI binary is '+fmt(env['binary_bytes']/1024/1024)+' MiB.','Svelte compiler, official Vite plugin and SvelteKit for routes. Dependency installation was excluded.'],
    ['Limits','See [frontend support](../docs/PYTHON_FRONTEND.md) before moving existing Python code into a component.','The checker and development server do different work from their Zvelte counterparts.']])
note('The change section uses the previous Python fixtures. The older JavaScript-authored baseline used a different toolchain and is excluded.')
section('methods','Methods','Scope and reproducibility',
        f"{env['os']} · {env['kernel']} · {env['cpu']} · {env['cpus']} logical CPUs · {env['ram_kib']/1048576:.1f} GiB visible memory.")
block(f"{versions}. Plugin {v['@sveltejs/vite-plugin-svelte']}, adapter-static {v['@sveltejs/adapter-static']}, svelte-check {v['svelte-check']}, TypeScript {v['typescript']}, Node {env['node']}, npm {env['npm']}, {env['rust']}, Python {env['python']}, Playwright {v['playwright']} and Chromium {meta['version']}.")
block('Each paired CLI and browser round alternated the first tool. Tests used fresh processes or browser contexts after warm-ups. Median and p10–p90 describe observed samples. The ranges are descriptive and small differences can be noise. Sizes use binary units. All builds used minification, hashing and no source maps.')
block('Another compilation was observed on the WSL host during part of the main run. CPU contention and changing clock speeds can affect either side. This is one WSL laptop and one browser. Mobile performance, production HTTP capacity, long-running memory behavior, real network conditions, full accessibility, security and ecosystem quality cannot be inferred from these results. The development endpoint compares entire stacks. It cannot rank Python against JavaScript.')
block('See [source and binary hashes](data/environment.json) and [Chromium version](data/browser-meta.json). Open the [measurement protocol](METHOD.md), [reproduction guide](README.md), [fixture generator](fixtures.mjs) or [CSV summary](data/summary.csv). Raw data includes [process records](data/process.json), [compiler batches](data/warm.json), [memory](data/memory.json), [assets](data/assets.json), [browser samples](data/browser.json), [development edits](data/dev.json), [HTTP requests](data/rpc.json) and [diagnostics](data/diagnostics.json).')
block('For implementation context see the [Zvelte DOM generator](../src/compiler/js_codegen.rs), [dev server](../src/devserver/server.rs), [project roadmap](../ROADMAP.md), [Svelte compiler API](https://svelte.dev/docs/svelte/svelte-compiler), [hydration API](https://svelte.dev/docs/svelte/imperative-component-api), [Svelte checker](https://svelte.dev/docs/cli/sv-check) and [static adapter](https://svelte.dev/docs/kit/adapter-static). All timings come from local runs.')
html.append('</section>')
Path('REPORT.md').write_text('\n\n'.join(md)+'\n')

links=''.join(f'<a href="#{slug}">{label}</a>' for slug,label in nav)
page=f'''<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Zvelte Python frontend vs official Svelte · Local benchmark</title>
<style>{Path('report.css').read_text()}</style></head>
<body id="top">
<div class="top"><div class="strip"><span class="eyebrow"><span class="mark"><i></i><i></i><i></i></span>Framework benchmarks <span class="smallprint">/ WSL2</span></span>
<a href="#methods">{date} &nbsp; · &nbsp; Methods ↓</a></div></div>
<header><div class="zone"><div><span class="badge">6 matched apps &nbsp; / &nbsp; Chromium &nbsp; / &nbsp; WSL2</span>
<h1>Zvelte Python <em>vs</em> Svelte</h1><p>{lead}</p></div>
<div class="machine"><strong>Rust source · after v0.7.0</strong><br>Svelte {v['svelte']} · Vite {v['vite']}<br>SvelteKit {v['@sveltejs/kit']} · Node {env['node']}<br>{env['os']}<br>Chromium {meta['version'].split('.')[0]} · Headless</div></div>
<div class="hero">{cards}</div><nav>{links}</nav></header>
<div class="toolbar"><div class="tools"><div class="legend"><span class="z">Zvelte Python</span><span class="s">Svelte · Kit where marked</span></div>
<div class="actions"><div class="switch" role="group" aria-label="Bar chart statistics"><button id="median" aria-pressed="true">Median</button><button id="spread" aria-pressed="false">P10 – P90</button></div><button id="download">↓ Save CSV</button></div></div></div>
<main><p id="mode" class="hint" aria-live="polite">Detailed bars start at zero within each chart. Select P10 – P90 to inspect variation. The overview shows relative gaps. The Rust changes section includes prior Python runs.</p>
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
  mode.textContent=active?'Intervals span p10 to p90. The vertical mark is the median. File sizes are single measurements. The overview and historical comparisons stay at the median.':help;
}}
med.onclick=()=>setRange(false);
spread.onclick=()=>setRange(true);
document.querySelector('#download').onclick=()=>{{
  const url=URL.createObjectURL(new Blob([{json.dumps(csvfile.getvalue())}],{{type:'text/csv;charset=utf-8'}}));
  const link=document.createElement('a');
  link.href=url;link.download='zvelte-python-vs-svelte.csv';link.click();
  setTimeout(()=>URL.revokeObjectURL(url),1000);
}};
</script></body></html>'''
Path('index.html').write_text(page)
print('Wrote index.html, REPORT.md and data/summary.csv for',len(m),'paired metrics')
