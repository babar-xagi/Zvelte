"""Render the offline four-way report from completed runs. Never estimates missing samples."""
from pathlib import Path
from collections import Counter
import os, io, base64, csv, gzip, hashlib, json, statistics as st, subprocess as sp, zipfile, sys
from analyse import ids, names, metrics, pct, read

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[1]
LAB = ROOT / 'benchmark/.work/four'
os.chdir(LAB)

def digest(path):
    return hashlib.sha256(Path(path).read_bytes()).hexdigest()

def archive(files):
    buf = io.BytesIO()
    with zipfile.ZipFile(buf,'w',zipfile.ZIP_DEFLATED) as out:
        for name, content in files.items():
            out.writestr(name,content)
    return buf.getvalue()

def request_audit(record, data):
    """Recompute each summary from raw request rows, independently of the driver."""
    rows = list(csv.DictReader(io.StringIO(gzip.decompress(data).decode())))
    summary = record['summary']
    assert len(rows)==summary['total'] and record['db']['ok']
    assert len(rows)%8==0 and record['db']['audit']==3*(len(rows)//8+1)
    assert record['db']['integrity']=='ok' and record['db']['fk']==0
    assert record['clients']==8 and record['tls']=='TLSv1.3'
    assert Counter(r['operation'] for r in rows)==Counter({k:len(rows)//8 for k in record['byOp']})
    def verify(sample,group):
        assert len(sample)==group['total']
        times=[float(r['latency_ms']) for r in sample if not r['error']]
        assert len(sample)-len(times)==group['errors']
        assert times and abs(max(times)-group['max'])<.00001
        for n in (50,95,99):
            assert abs(pct(times,n/100)-group['p'+str(n)])<.00011
    verify(rows,summary)
    for op,group in record['byOp'].items():
        verify([r for r in rows if r['operation']==op],group)
    duration=max(record['targetSeconds'],max(float(r['start_s'])+float(r['latency_ms'])/1000 for r in rows))
    assert abs(duration-record['duration'])<.0001
    assert abs((len(rows)-summary['errors'])/duration-summary['rps'])<.002
    if record['tag']=='soak':
        assert len(rows)==38400 and len(record['minutes'])==10
        for i,group in enumerate(record['minutes']):
            verify(rows[i*3840:(i+1)*3840],group)

def read_phase(folder, phase, side, traces, prefix=''):
    base=folder+'/results/'+phase+side
    record=read(base)
    assert record['tag']==phase and record['side']==side
    assert record['targetSeconds']=={'check':3,'soak':600}.get(phase,12)
    trace=Path(base+'.csv.gz').read_bytes()
    request_audit(record,trace)
    traces[prefix+phase+side+'.csv.gz']=trace
    return record

def builds(folder):
    rows=Path(folder+'/binaries.sha256').read_text().splitlines()
    hashes={row.split()[1]:row.split()[0] for row in rows}
    assert len(hashes)==4
    for name,sha in hashes.items():
        if folder=='first-pass' and name.endswith('zigsrc/zig-out/bin/zvelte'):
            continue
        assert digest(name)==sha, name
    assert hashes['ledger/zvelte/dist/worker.py']==hashes['ledger/zig/dist/worker.py']
    return hashes

def gather():
    raw, values = metrics()
    raw.update({k:read(k) for k in ['production','scaling','memo']})
    assert len(raw['production'])==24 and len(raw['scaling'])==24 and len(raw['memo'])==12
    for row in raw['browser']+raw['memo']:
        assert row['perf']['count']==67 and not row['extraSends'] and not row['extraReplies'] and not row['onlineExtra']
    for r in raw['production']+raw['scaling']:
        assert len(r['ms1'])==len(r['ms8'])==100
    for s in ids:
        rr=[r for r in raw['production'] if r['side']==s]
        assert sorted(r['round'] for r in rr)==list(range(6))
        for key in ['rate1','rate8','resident','start']:
            values.setdefault('prod_'+key,{})[s]=[r[key] for r in rr]
        for c in '18':
            for key,q in [('latency',.5),('tail',.95)]:
                values.setdefault('prod_'+key+c,{})[s]=[pct(r['ms'+c],q) for r in rr]
        for key in ['htmlButton','retained']:
            values.setdefault(key,{})[s]=[int((r['nav'] if key=='htmlButton' else r['perf'])[key]) for r in raw['browser'] if r['side']==s]
    for s in 'zg':
        for n in (1,4):
            rows=[r for r in raw['scaling'] if r['workers']==n and r['side']==s]
            assert sorted(r['round'] for r in rows)==list(range(6))
            for key in ('start','rate1','rate8','resident'):
                values.setdefault('w'+str(n)+'_'+key,{})[s]=[r[key] for r in rows]
    for s in 'nm':
        for key in ('other','append','reverse'):
            rows=[r for r in raw['memo'] if r['side']==s]
            assert sorted(r['round'] for r in rows)==list(range(6))
            values.setdefault('memo_'+key,{})[s]=[st.median(r['perf']['series'][key]) for r in rows]
    secure={}
    traces={}
    for phase in ['check','soak','peak0','peak1','peak2']:
        secure[phase]={}
        for s in ids:
            record=read_phase('ledger',phase,s,traces)
            secure[phase][s]=record
            if phase=='check':continue
            for metric in ('rps','p50','p95','p99','max','errors','total','peakPss','scheduleP99'):
                key=('soak_' if phase=='soak' else 'peak_')+metric
                value=max(x[1] for x in record['memory']) if metric=='peakPss' else record['scheduleP99'] if metric=='scheduleP99' else record['summary'][metric]
                values.setdefault(key,{}).setdefault(s,[]).append(value)
            if phase=='soak':
                for op,sample in record['byOp'].items():
                    for k2 in ['p50','p95','p99']:
                        values.setdefault('op_'+op+'_'+k2,{})[s]=[sample[k2]]
    raw.update(database=secure,metrics=values)
    raw['secure_build']=builds('ledger')
    assert raw['environment']['binary']==digest(ROOT/'target/release/zvelte')
    assert raw['environment']['zigBinary']==digest(ROOT/'zigsrc/zig-out/bin/zvelte')
    # Refuse a partially overwritten soak plus stale throughput rounds.
    for side in ids:
        starts=[secure[phase][side]['start'] for phase in secure]
        assert all(a<b for a,b in zip(starts,starts[1:]))
    if Path('first-pass').is_dir():
        raw['first_build']=builds('first-pass')
        raw['first_database']={p:{s:read_phase('first-pass',p,s,traces,'first-pass/') for s in ids} for p in secure}
        assert raw['first_database']['peak2']['g']['start'] < secure['check']['z']['start']
    return raw,values,archive(traces)

def labels():
    fields={}
    def add(section,key,label,unit='ms'):
        fields[key]=[section,label,unit]
    for key,label,unit in [
        ('build','Warm build','ms'),('rss','Peak build RSS','MiB'),('bytes','Gzip transfer','KiB'),('js','Gzip JS','KiB'),
        ('raw','Uncompressed assets','KiB'),('requests','Static requests','files'),('fcp','First contentful paint','ms'),
        ('load','Window load','ms'),('marker','First button in DOM','ms'),('initial','Initial JS heap','MiB'),
        ('full','JS heap with 1,000 rows','MiB'),('empty','JS heap after clear','MiB'),('counter','Counter click','ms'),
        ('create','Create 1,000 rows','ms'),('reverse','Reverse 1,000 rows','ms'),('append','Append one row','ms'),
        ('other','Unrelated counter','ms'),('clear','Clear 1,001 rows','ms'),('otherKept','Reused after counter','rows'),
        ('reverseKept','Reused after reversal','rows'),('appendKept','Reused after append','rows'),
        ('htmlButton','Same button on load','flag'),('retained','Same button after cycles','flag')]:
        add('Build' if key in ('build','rss') else 'Browser',key,label,unit)
    for pre,section in [('','Dev JSON'),('prod_','Production JSON'),('w1_','1 worker'),('w4_','4 workers')]:
        add(section,pre+'start','First successful call')
        add(section,pre+'resident','Process group PSS','MiB')
        for n in '18':
            tag=' · '+n+(' client' if n=='1' else ' clients')
            add(section,pre+'rate'+n,'Throughput'+tag,'req/s')
            if not pre.startswith('w'):
                add(section,pre+'latency'+n,'P50'+tag)
                add(section,pre+'tail'+n,'P95'+tag)
    for key in ('other','append','reverse'):
        add('Next.js memo comparison','memo_'+key,fields[key][1])
    for pre,section in [('soak_','Paced CRUD'),('peak_','Isolated CRUD')]:
        for k,label,u in [('rps','Verified throughput','req/s'),('peakPss','Peak PSS','MiB'),('total','Requests','calls'),('errors','Errors','calls'),('max','Longest response','ms'),('scheduleP99','P99 scheduling delay','ms')]:
            add(section,pre+k,label,u)
        for q in ['p50','p95','p99']:add(section,pre+q,q.upper()+' response')
    for op in ('create','read','update','readPaid','listPaid','delete','missing','listOpen'):
        for q in ['p50','p95','p99']:add('Paced CRUD by operation','op_'+op+'_'+q,op+' '+q.upper())
    return fields

def render():
    raw,values,traces=gather()
    spec=labels()
    assert set(spec)==set(values),set(spec)^set(values)
    buf=io.StringIO()
    rows=csv.writer(buf,lineterminator='\n')
    rows.writerow('phase key label unit framework n median p10 p90 min max'.split())
    names['m']='Next.js + memo'
    for k,field in spec.items():
        for s,x in values[k].items():
            rows.writerow([field[0],k,field[1],field[2],names[s],len(x),st.median(x),pct(x,.1),pct(x,.9),min(x),max(x)])
    source={}
    paths=sp.check_output(['git','ls-files','-co','--exclude-standard','--','benchmark/four','benchmark/secure','zigsrc','examples/11-orders-api','tests/production.py','tests/secure.py','tests/server_support.py','benchmark/checks/runtime.mjs','benchmark/examples.mjs'],cwd=ROOT,text=True)
    for name in paths.splitlines():
        data=(ROOT/name).read_bytes()
        assert b'-----BEGIN ' + b'PRIVATE KEY-----' not in data and os.fsencode(Path.home()) not in data,name
        source[name]=data
    patch=sp.check_output(['git','diff','HEAD','--','Cargo.toml','Cargo.lock','src','python',':(exclude)**/*.md'],cwd=ROOT)
    if patch:
        source['rust-server.patch']=patch
    for name in ['mod','access','rpc','pool','assets']:
        source['src/server/'+name+'.rs']=(ROOT/'src/server'/f'{name}.rs').read_bytes()
    raw['base_revision']=sp.check_output(['git','rev-parse','HEAD'],cwd=ROOT,text=True).strip()
    note='Base Zvelte commit '+raw['base_revision']+'\nUnpack in a fresh checkout of that commit. '
    if patch:
        note+='Apply the local Rust changes once with git apply rust-server.patch. '
    source['READ-ME-FIRST.txt']=(note+'See benchmark/four/README.md.\n').encode()
    if 'first_database' in raw:
        snapshot=Path('first-pass/timed-compiler.zip')
        with zipfile.ZipFile(snapshot) as timed:
            for name in source:
                if name.startswith(('zigsrc/src/server/','zigsrc/src/compiler/worker_')):
                    assert source[name]==timed.read(name),name
        source['first-pass-compiler.zip']=snapshot.read_bytes()
    kit=archive(source)
    raw['source_zip_sha256']=hashlib.sha256(kit).hexdigest()
    raw['timings_zip_sha256']=hashlib.sha256(traces).hexdigest()
    view={'first':raw.get('first_database'),'db':raw['database'],'env':raw['environment'],'metrics':values,'labels':spec,'names':names,
          'hashes':raw['secure_build'],'browser':raw['browser'][0]['browser']}
    blobs={'csv':buf.getvalue().encode(),'json':json.dumps(raw,separators=(',',':')).encode(),'zip':kit,'timings':traces}
    view['files']={k:base64.b64encode(b).decode() for k,b in blobs.items()}
    html=(HERE/'template.html').read_text().replace('@@CSS@@',(HERE/'style.css').read_text()).replace('@@JS@@',(HERE/'view.js').read_text())
    html=html.replace('@@DATA@@',json.dumps(view,separators=(',',':')).replace('<','\\u003c'))
    dest=ROOT/'benchmark/zvelte-reflex-nextjs.html'
    temp=dest.with_suffix('.tmp')
    temp.write_text(html)
    temp.replace(dest)
    print(dest, dest.stat().st_size,'bytes,',len(buf.getvalue().splitlines())-1,'summary rows,',len(source),'kit files')
if __name__=='__main__':
    if not __debug__:raise RuntimeError('Run without -O to verify each trace')
    render()
