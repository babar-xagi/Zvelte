"""Run from the generated benchmark directory. Output paths live under this folder."""
from pathlib import Path
import json,os,sys,subprocess as sp,statistics as st,time,platform,http.client,signal,socket,shutil,hashlib
from concurrent.futures import ThreadPoolExecutor
from datetime import datetime,timezone
base=Path(__file__).resolve().parent
os.chdir(base)
os.environ.update(REFLEX_USE_NPM='1',REFLEX_CHECK_LATEST_VERSION='false',REFLEX_TELEMETRY_ENABLED='false',TELEMETRY_ENABLED='false',NEXT_TELEMETRY_DISABLED='1',CI='1',REFLEX_DIR=str(base/'.reflex-home'),npm_config_audit='false',npm_config_fund='false',npm_config_prefer_offline='true',npm_config_fetch_retries='3')
D=dict(g=base/'zig',z=base/'zvelte',r=base/'reflexdemo',n=base/'nextdemo')
binz=Path(os.environ.get('ZVELTE_BIN',base/'../../../target/release/zvelte')).resolve()
bing=(base/'../../../zigsrc/zig-out/bin/zvelte').resolve()
rx=D['r']/'.venv/bin/reflex'
nxt=D['n']/'node_modules/.bin/next'
cmd=dict(g=[bing,'build'],z=[binz,'build'],r=[rx,'export','--frontend-only','--no-zip'],n=[nxt,'build'])
out=dict(g=D['g']/'dist',z=D['z']/'dist',r=D['r']/'.web/build/client',n=D['n']/'out')
ports=dict(g=4715,z=4711,r=4712,n=4713)
def save(f,d): Path(f+'.json').write_text(json.dumps(d,indent=1))
def check(c,d=base):return sp.check_output(c,cwd=d,text=True).strip()
def env():
 e=dict(zig=check(['zig','version']),zigCLI=check([bing,'--version']),zigBinary=hashlib.sha256(bing.read_bytes()).hexdigest(),utc=datetime.now(timezone.utc).isoformat(),system=platform.platform(),os=platform.freedesktop_os_release()['PRETTY_NAME'],cpu=next(l.split(':')[1].strip() for l in Path('/proc/cpuinfo').read_text().splitlines() if l.startswith('model name')),threads=len(os.sched_getaffinity(0)),memory=round(int(Path('/proc/meminfo').read_text().split()[1])/1048576,2),rust=check(['rustc','--version']),zvelte=check([binz,'--version']),binary=hashlib.sha256(binz.read_bytes()).hexdigest(),node=check(['node','-v']),npm=check(['npm','-v']),uv=check(['uv','--version']),python=check(['/usr/bin/python3.14','--version']),reflexPython=check([rx.parent/'python','--version']),reflex=check([rx.parent/'python','-c','from importlib.metadata import version;print(version("reflex"))']),next=json.loads((D['n']/'node_modules/next/package.json').read_text())['version'],react=json.loads((D['n']/'node_modules/react/package.json').read_text())['version'])
 save('environment',e)
def build(side,i):
 # Keep compiler caches. Remove only the prior published output.
 if out[side].exists():shutil.rmtree(out[side])
 with open('build-'+side+'.log','w') as log:
  t=time.perf_counter()
  run=sp.run(['/usr/bin/time','-f','%M %U %S','-o',base/'usage.txt',*cmd[side]],cwd=D[side],stdout=log,stderr=log,timeout=200)
  elapsed=(time.perf_counter()-t)*1000
 if run.returncode:raise RuntimeError(Path('build-'+side+'.log').read_text()[-1800:])
 assert (out[side]/'index.html').exists(),out[side]
 rss,user,system=map(float,Path('usage.txt').read_text().split())
 print('build',side,i,round(elapsed,2),round(rss/1024,2),flush=True)
 return dict(side=side,round=i,build=elapsed,rss=rss/1024,cpu=(user+system)*1000)
def call(side,i):
 b=json.dumps(dict(method='total',params=[list(range(i,i+128))]),separators=(',',':'))
 conn=http.client.HTTPConnection('127.0.0.1',ports[side],timeout=20)
 t=time.perf_counter_ns()
 try:
  conn.request('POST','/api/rpc',b,headers={'Content-Type':'application/json','Connection':'close'})
  response=conn.getresponse()
  payload=response.read()
  dt=(time.perf_counter_ns()-t)/1e6
  assert response.status==200 and json.loads(payload)=={'result':128*i+8128},(side,response.status,payload[:300])
  return dt
 finally:conn.close()
def mem(pid):
 # Linux proportional set size sums process memory with shared pages apportioned.
 total=0
 for path in Path('/proc').glob('[0-9]*'):
  try:
   if os.getpgid(int(path.name))==pid:
    total+=int(next(l for l in (path/'smaps_rollup').read_text().splitlines() if l.startswith('Pss:')).split()[1])
  except (ProcessLookupError,FileNotFoundError,PermissionError):pass
 assert total>0
 return total/1024
def api(side,i,production=False,workers=4):
 commands=dict(g=[bing,'dev'],z=[binz,'dev'],r=[rx,'run','--backend-only','--backend-port','4712','--backend-host','127.0.0.1'],n=[nxt,'dev','--hostname','127.0.0.1','--port','4713'])
 if production:
  commands['z']=[binz,'start','--port','4711','--allow','total','--workers',str(workers)]
  commands['g']=[bing,'start','--port','4715','--allow','total','--workers',str(workers)]
  commands['n'][1]='start'
  commands['r']+=['--env','prod']
 with socket.socket() as sock:
  sock.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
  sock.bind(('127.0.0.1',ports[side]))
 with open(('prod-' if production else 'api-')+side+'.log','w') as log:
  t=time.perf_counter()
  proc=sp.Popen(commands[side],cwd=D[side],start_new_session=True,stdout=log,stderr=log)
  try:
   while True:
    if proc.poll()!=None or time.perf_counter()-t>65:raise RuntimeError(Path(log.name).read_text()[-1700:])
    try: call(side,0);break
    except (ConnectionRefusedError,ConnectionResetError,http.client.RemoteDisconnected):time.sleep(.005)
   record=dict(side=side,round=i,start=(time.perf_counter()-t)*1000)
   for j in range(25):call(side,j)
   with ThreadPoolExecutor(max_workers=8) as pool:
    list(pool.map(lambda j:call(side,j),range(16)))
    for k in ([1,8] if i%2 else [8,1]):
     t=time.perf_counter()
     xs=[call(side,j) for j in range(100)] if k==1 else list(pool.map(lambda j:call(side,j),range(100)))
     record['rate'+str(k)]=100/(time.perf_counter()-t)
     record['ms'+str(k)]=xs
   time.sleep(.1)
   record['resident']=mem(proc.pid)
   print('api',side,i,round(record['start']),round(record['rate1']),round(record['rate8']),flush=True)
   return record
  finally:
   try:os.killpg(proc.pid,signal.SIGTERM)
   except ProcessLookupError:pass
   try:proc.wait(timeout=8)
   except sp.TimeoutExpired:os.killpg(proc.pid,signal.SIGKILL);proc.wait()
   time.sleep(.35)
def next_mode(api_mode):
 config=D['n']/'next.config.mjs'
 route=D['n']/'app/api/rpc/route.js'
 if api_mode:
  config.write_text('export default {devIndicators:false};\n')
  route.parent.mkdir(parents=True,exist_ok=True)
  shutil.copyfile('api-next/app/api/rpc/route.js',route)
 else:
  config.write_text('export default {output:"export",devIndicators:false};\n')
  route.unlink(missing_ok=True)
if __name__=='__main__':
 phase=sys.argv[1]
 ids=sys.argv[2] if len(sys.argv)>2 else 'zgrn'
 count=int(sys.argv[3]) if len(sys.argv)>3 else 0
 if phase=='env':env();sys.exit()
 if 'n' in ids:next_mode(phase=='api')
 try:
  rows=[]
  for i in range(-1,count):
   seq=ids[i%len(ids):]+ids[:i%len(ids)]
   for s in seq:
    r=(api if phase=='api' else build)(s,i)
    if i>=0:rows.append(r)
   if i>=0:save(phase,rows)
 finally:
  if 'n' in ids:next_mode(False)
