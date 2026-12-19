from pathlib import Path
import statistics as st, json, io,base64,zipfile,csv,hashlib,math
read=lambda k:json.loads(Path(k+'.json').read_text())
ids='zgrn'
names={'z':'Rust Zvelte','g':'Zig Zvelte','r':'Reflex','n':'Next.js'}
def pct(a,p):
 a=sorted(a); j=(len(a)-1)*p
 return a[int(j)]+(j-int(j))*(a[math.ceil(j)]-a[int(j)])
def metrics():
 raw={k:read(k) for k in ['environment','build','browser','api']}
 data={}
 def record(k,s,x):
  assert x>=0 and math.isfinite(x),(k,s,x)
  data.setdefault(k,{i:[] for i in ids})[s].append(x)
 for part,n in [('build',6),('browser',9),('api',6)]:
  for i in ids:assert sorted(r['round'] for r in raw[part] if r['side']==i)==list(range(n)),part
 for r in raw['build']:
  for k in ['build','rss']:record(k,r['side'],r[k])
 for r in raw['browser']:
  s=r['side']
  for k in ['fcp','load','marker']:record(k,s,r['nav'][k])
  for k in ['initial','full','empty','requests']:record(k,s,r[k])
  for k in ['bytes','raw']:record(k,s,sum(f[k] for f in r['files'])/1024)
  record('js',s,sum(f['bytes'] for f in r['files'] if f['rel'].endswith(('.js','.mjs')))/1024)
  assert r['perf']['count']==67 and r['geometry'][0]==20
  for k,xs in r['perf']['series'].items():
   assert len(xs)==(50 if k=='counter' else 5)
   record(k,s,st.median(xs))
  for k,vals in r['perf']['keep'].items():record(k+'Kept',s,min(vals))
 for r in raw['api']:
  for k in ['resident','start','rate1','rate8']:record(k,r['side'],r[k])
  for c in ['1','8']:
   a=r['ms'+c];assert len(a)==100
   record('latency'+c,r['side'],st.median(a))
   record('tail'+c,r['side'],pct(a,.95))
 return raw,data
if __name__=='__main__':
 raw,d=metrics()
 for k,v in d.items():
  print(k,'  '.join('%.3f [%.3f–%.3f]'%(st.median(v[s]),pct(v[s],.1),pct(v[s],.9)) for s in ids))
 for s in ids:
  print(s,'network & identity',set((r['sessions'],r['wsCount'],r['extraSends'],r['extraReplies'],r['onlineExtra'],r['perf']['retained'],r['geometry'][1]) for r in raw['browser'] if r['side']==s))
