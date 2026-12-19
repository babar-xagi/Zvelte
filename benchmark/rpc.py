"""A development-only JSON workload. No production server claim."""
from pathlib import Path
import http.client, subprocess, time, json, os, signal, socket
from concurrent.futures import ThreadPoolExecutor

root=Path.cwd()
work=root/'.work'/'rpc'
sides=['zvelte','svelte']
def put(path, content):
    path.parent.mkdir(exist_ok=True,parents=True)
    path.write_text(content+'\n')
put(work/'zvelte/app.toml','[project]\nname = "rpc"\n[dev]\nport = 4183')
put(work/'zvelte/app.zvelte','''<script lang="python">
def total(values):
    return sum(values)
</script>
<p>RPC</p>''')
put(work/'svelte/vite.config.js',"""import {sveltekit} from '@sveltejs/kit/vite';
export default {plugins:[sveltekit()]};""")
put(work/'svelte/src/app.html','<!doctype html><html lang="en"><head>%sveltekit.head%</head><body><div>%sveltekit.body%</div></body></html>')
put(work/'svelte/src/routes/api/rpc/+server.js',"""export async function POST({request}) {
  const {method,params} = await request.json();
  if(method !== 'total') return new Response('Unknown method', {status:400});
  return Response.json({result:params[0].reduce((a,b)=>a+b,0)});
}""")
for port in (4183,4184):
    with socket.socket() as sock:
        sock.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
        sock.bind(('127.0.0.1',port))
def call(i):
    body=json.dumps({'method':'total','params':[list(range(i,i+128))]},separators=(',',':'))
    conn=http.client.HTTPConnection('127.0.0.1',port,timeout=10)
    start=time.perf_counter_ns()
    conn.request('POST','/api/rpc',body,headers={'Content-Type':'application/json','Connection':'close'})
    res=conn.getresponse()
    content=res.read()
    ms=(time.perf_counter_ns()-start)/1e6
    conn.close()
    if res.status!=200 or json.loads(content)!={'result':128*i+8128}:
        raise RuntimeError((res.status, content[:300]))
    return ms
out=[]
for r in range(-1,8):
    for idx,side in enumerate(sides[::1 if r%2==0 else -1]):
        z=side=='zvelte'
        port=4183 if z else 4184
        cmd=[root.parent/'target/release/zvelte','dev'] if z else [root/'node_modules/.bin/vite','--host','127.0.0.1','--port',str(port),'--strictPort']
        with (work/'last.log').open('w') as log:
            p=subprocess.Popen(cmd,cwd=work/side,start_new_session=True,stdout=log,stderr=log)
            try:
                for _ in range(150):
                    if p.poll() is not None:
                        raise RuntimeError((work/'last.log').read_text())
                    try:
                        call(0)
                        break
                    except ConnectionRefusedError:
                        time.sleep(.04)
                for i in range(25): call(i)
                with ThreadPoolExecutor(max_workers=8) as pool:
                    list(pool.map(call,range(16)))
                    for n in ([1,8] if r%2 else [8,1]):
                        start=time.perf_counter_ns()
                        times=[call(i) for i in range(100)] if n==1 else list(pool.map(call,range(100)))
                        elapsed=(time.perf_counter_ns()-start)/1e9
                        if r>=0: out.append(dict(side=side,round=r,order=idx,clients=n,rate=100/elapsed,ms=times))
            finally:
                if p.poll() is None: os.killpg(p.pid,signal.SIGTERM)
                p.wait(timeout=5)
    print('API round',r,flush=True)
Path('data/rpc.json').write_text(json.dumps(out,indent=2)+'\n')
