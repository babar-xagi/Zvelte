"""Summarize one independent launch or one browser context per observation."""
import json, math, statistics as st
from pathlib import Path
from collections import defaultdict

def read(name):
    return json.loads(Path('data/'+name+'.json').read_text())

def percentile(values, q):
    ordered = sorted(values)
    index = (len(ordered)-1)*q
    lo = int(index)
    return ordered[lo]+(ordered[math.ceil(index)]-ordered[lo])*(index-lo)

def summarize(xs):
    return dict(n=len(xs),median=st.median(xs),p10=percentile(xs,.1),p90=percentile(xs,.9),
                low=min(xs),high=max(xs),values=xs)

def collect():
    samples=defaultdict(list)
    for r in read('process'):
        for field,unit,scale in [('ms','ms',1),('cpu_ms','ms',1)]:
            samples[(r['task']+'_'+field,r['app'],unit,r['side'])].append(r[field]*scale)
    for r in read('memory'):
        samples[('rss',r['app'],'MiB',r['side'])].append(r['kib']/1024)
    for r in read('warm'):
        samples[('compile',r['app'],'ms',r['side'])]=r['ms']
    for r in read('assets'):
        for field in ['raw','gzip']:
            samples[(field,r['app'],'KiB',r['side'])]=[sum(f[field] for f in r['files'])/1024]
            scripts=[f for f in r['files'] if f['path'].endswith('.js')]
            samples[('js_'+field,r['app'],'KiB',r['side'])]=[sum(f[field] for f in scripts)/1024]
    for r in read('browser'):
        side,app=r['side'],r['app']
        for field in ['marker','fcp','load','requests']:
            if field in r['nav']:
                samples[(field,app,'ms' if field!='requests' else 'files',side)].append(r['nav'][field])
        for field,xs in r['metrics'].items():
            if app=='routes': continue
            scale=1 if app=='list' else 1000
            samples[(field,app,'ms' if app=='list' else 'µs',side)].append(st.median(xs)*scale)
        if app=='list':
            for field in ['emptyBytes','fullBytes','delta']:
                samples[(field,app,'MiB',side)].append(r['info'][field]/1048576)
            for field in ['keptOther','keptReverse','keptAppend']:
                samples[(field,app,'rows',side)].append(r['info'][field])
    for r in read('dev'):
        for field in ['html','mounted','edit']:
            samples[(field,'counter','ms',r['side'])].append(r[field])
    for field,source in [('script','script-edits'),('released_script','released-script-edits')]:
        for r in read(source):
            samples[(field,'counter','ms',r['side'])].append(r['edit'])
    for r in read('rpc'):
        app='rpc'+str(r['clients'])
        for key,q in [('latency',.5),('tail',.95)]:
            samples[(key,app,'ms',r['side'])].append(percentile(r['ms'],q))
        samples[('rate',app,'req/s',r['side'])].append(r['rate'])
    result={}
    for (task,app,unit,side),xs in samples.items():
        assert all(math.isfinite(x) for x in xs)
        result.setdefault(task+'_'+app,dict(task=task,app=app,unit=unit))[side]=summarize(xs)
    return result

if __name__=='__main__':
    for k,m in collect().items():
        print(k,*(round(m[s]['median'],4) for s in ['zvelte','svelte']),m['unit'])
