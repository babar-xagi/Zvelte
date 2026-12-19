"""Run local, verified HTTPS CRUD traffic. No pip dependencies in the driver."""
import concurrent.futures as cf, contextlib, datetime, gzip, hashlib, http.client, json, os
from pathlib import Path
import secrets, shutil, signal, sqlite3, ssl, statistics, subprocess as sp, sys, tempfile, time, traceback

LAB=Path(__file__).resolve().parent
ROOT=LAB.parents[2]
DIR=LAB/'ledger'
OUT=DIR/'results'
OUT.mkdir(exist_ok=True)
BIN=ROOT/'target/release/zvelte'
METHODS='create_order,get_order,update_order,list_orders,delete_order'
PORT={'g':4784,'z':4781,'r':4782,'n':4783}
APPS={'g':'zig','z':'zvelte','r':'reflex','n':'next'}
CLIENTS=8
OPS=['create','read','update','readPaid','listPaid','delete','missing','listOpen']
clock=time.perf_counter

def pct(a,p):
    a=sorted(a)
    k=(len(a)-1)*p
    i=int(k)
    return round(a[i]+(a[min(i+1,len(a)-1)]-a[i])*(k-i),4)

def save(name,obj):
    dest=OUT/(name+'.json')
    temp=dest.with_suffix('.tmp')
    temp.write_text(json.dumps(obj,separators=(',',':')))
    temp.replace(dest)

def mem(pid):
    total=0
    for p in Path('/proc').glob('[0-9]*'):
        try:
            if os.getpgid(int(p.name))==pid:
                total+=int(next(s for s in (p/'smaps_rollup').read_text().splitlines() if s.startswith('Pss:')).split()[1])
        except (ProcessLookupError,FileNotFoundError,PermissionError):
            pass
    return round(total/1024,3)

def setup(temp):
    global ctx,root,token,other
    root=Path(temp)
    token,other=secrets.token_urlsafe(32),secrets.token_urlsafe(32)
    (root/'auth').write_text(f'demo:{token}\nelsewhere:{other}\n')
    (root/'auth').chmod(0o600)
    sp.run(['openssl','req','-x509','-newkey','rsa:2048','-nodes','-days','1','-subj','/CN=localhost',
        '-addext','subjectAltName=IP:127.0.0.1,DNS:localhost','-keyout',root/'key.pem','-out',root/'cert.pem'],
        check=True,stderr=sp.DEVNULL)
    ctx=ssl.create_default_context(cafile=str(root/'cert.pem'))
    ctx.minimum_version=ssl.TLSVersion.TLSv1_3
    ctx.set_alpn_protocols(['http/1.1'])
    sp.run([sys.executable,DIR/'zvelte/init_db.py',root/'seed.db'],check=True)
    src=(DIR/'zvelte/app.zvelte').read_text().split('<script lang="python">')[1].split('</script>')[0]
    (DIR/'reflex/store.py').write_text(src)
    shutil.copyfile(ROOT/'benchmark/secure/asgi.py',DIR/'reflex/asgi.py')

def connection(s):
    return http.client.HTTPSConnection('127.0.0.1',PORT[s],timeout=8,context=ctx)

def exchange(conn,method,params,credential=None,code=200):
    headers={'Content-Type':'application/json'}
    if credential is not None:
        headers['Authorization']='Bearer '+credential
    body=json.dumps({'method':method,'params':params},separators=(',',':'))
    conn.request('POST','/api/rpc',body,headers)
    response=conn.getresponse()
    data=response.read()
    if response.status!=code:
        raise ValueError(f'HTTP {response.status}, expected {code}')
    if code==200:
        return json.loads(data)['result']

def probe(s):
    c=connection(s)
    try:
        exchange(c,'get_order',[1],code=401)
        assert c.sock.version()=='TLSv1.3'
        c.close()
        exchange(c,'get_order',[1],credential='invalid',code=401)
        c.close()
        def call(m,p):
            return exchange(c,m,p,token)
        assert call('get_order',[1])['name']=='Customer 2'
        assert exchange(c,'get_order',[1],other)=={'error':'not_found'}
        assert call('create_order',[20000,1,[[1,1],[1,1]]])=={'error':'conflict'}
        assert call('get_order',[20000])=={'error':'not_found'}
        assert call('update_order',[1,123,'paid'])=={'error':'conflict'}
        assert call('delete_order',[1,123])=={'error':'conflict'}
        assert call('create_order',[20000,1,[[1,0]]])=={'error':'invalid'}
        assert call('list_orders',['paid',10001,100])=={'error':'invalid'}
        for m,p,want in operations(40000):
            got=call(m,p)
            if got!=want:raise AssertionError((m,str(got)[:140],str(want)[:140]))
    finally:c.close()

@contextlib.contextmanager
def start(s,tag,rate):
    db=root/(tag+s+'.sqlite')
    shutil.copyfile(root/'seed.db',db)
    port=str(PORT[s])
    cert,key,auth=(str(root/k) for k in ('cert.pem','key.pem','auth'))
    env=dict(os.environ,ORDERS_DB=str(db),ORDERS_AUTH=auth,ORDERS_RATE=str(rate),
        ORDERS_CERT=cert,ORDERS_KEY=key,ORDERS_PORT=port,REFLEX_BACKEND_ONLY='true',REFLEX_ENV_MODE='prod',__REFLEX_SKIP_COMPILE='true',
        NODE_ENV='production',NEXT_TELEMETRY_DISABLED='1',REFLEX_TELEMETRY_ENABLED='false',
        REFLEX_SECRET_KEY=secrets.token_urlsafe(36),REFLEX_USE_NPM='1',REFLEX_DIR=str(LAB/'.reflex-home'))
    commands={
        'z':[BIN,'start','--workers','4','--port',port,'--allow',METHODS,'--serialize','create_order,update_order,delete_order','--tls-cert',cert,'--tls-key',key,
             '--auth-file',auth,'--rate-limit',str(rate)],
        'r':[LAB/'reflexdemo/.venv/bin/granian','--interface','asgi','--host','127.0.0.1','--port',port,
             '--workers','1','--http','1','--ssl-certificate',cert,'--ssl-keyfile',key,'asgi:application'],
        'n':['node','https.mjs']}
    commands['g']=[ROOT/'zigsrc/zig-out/bin/zvelte',*commands['z'][1:]]
    with (DIR/(tag+s+'.log')).open('w') as log:
        p=sp.Popen(commands[s],cwd=DIR/APPS[s],env=env,stdout=log,stderr=log,start_new_session=True)
        try:
            for _ in range(300):
                if p.poll()!=None:raise RuntimeError('startup failed, check '+log.name)
                try:probe(s);break
                except (ConnectionRefusedError,ConnectionResetError,http.client.RemoteDisconnected):time.sleep(.05)
            else:raise TimeoutError('startup timeout')
            print('ready',s,tag,'TLS 1.3, authentication, tenant isolation, CRUD and rollback verified',flush=True)
            yield p,db
        finally:
            try:os.killpg(p.pid,signal.SIGTERM)
            except ProcessLookupError:pass
            try:p.wait(timeout=8)
            except sp.TimeoutExpired:
                os.killpg(p.pid,signal.SIGKILL);p.wait()

def listing(status):
    ids=[i for i in range(10000,9900,-1) if (i%3==0)==(status=='paid')][:20]
    return [dict(id=i,name=f'Customer {i%1000+1}',status=status,version=1,cents=698) for i in ids]
PAID,OPEN=listing('paid'),listing('open')

def operations(oid):
    customer=oid%1000+1
    qty=oid%9+1
    order=dict(id=oid,name=f'Customer {customer}',status='open',version=1,cents=107*qty+114*2+121*3)
    return [
        ('create_order',[oid,customer,[[1,qty],[2,2],[3,3]]],{'id':oid,'version':1}),
        ('get_order',[oid],order),
        ('update_order',[oid,1,'paid'],{'id':oid,'version':2}),
        ('get_order',[oid],dict(order,status='paid',version=2)),
        ('list_orders',['paid',10001,20],PAID),
        ('delete_order',[oid,2],{'id':oid,'version':2}),
        ('get_order',[oid],{'error':'not_found'}),
        ('list_orders',['open',10001,20],OPEN)]

def client(s,no,start_time,duration,steady):
    c=connection(s)
    results=[]
    i=0
    try:
        while (i<duration if steady else clock()<start_time+duration):
            if steady and i and i%120==0:
                c.close()
            oid=100000+no*10000000+i
            for j,(m,params,want) in enumerate(operations(oid)):
                due=start_time+i+j/8+no/64+'zgrn'.index(s)/256 if steady else start_time
                if due>clock():time.sleep(max(0,due-clock()))
                begin=clock()
                error=''
                try:
                    got=exchange(c,m,params,token)
                    if got!=want:error='wrong result'
                except Exception as exc:
                    error=type(exc).__name__+(': '+str(exc) if isinstance(exc,ValueError) else '')
                    c.close()
                end=clock()
                results.append((round(begin-start_time,6),round((end-begin)*1000,5),j,error,round((begin-due)*1000,4) if steady else 0))
            i+=1
    finally:c.close()
    return results

def summary(rows,seconds):
    errors=[r for r in rows if r[3]]
    ok=[r[1] for r in rows if not r[3]]
    return dict(total=len(rows),errors=len(errors),rps=round(len(ok)/seconds,3),**{f'p{k}':pct(ok,k/100) if ok else None for k in (50,95,99)},max=max(ok,default=None))

def verify(db,n):
    with sqlite3.connect(db) as conn:
        orders,items,audit,owners=[conn.execute(query).fetchone()[0] for query in
            ['SELECT COUNT(*) FROM orders','SELECT COUNT(*) FROM items','SELECT COUNT(*) FROM audit','SELECT COUNT(DISTINCT owner) FROM orders']]
        info=dict(orders=orders,items=items,audit=audit,owners=owners,
                  integrity=conn.execute('PRAGMA integrity_check').fetchone()[0],fk=len(conn.execute('PRAGMA foreign_key_check').fetchall()))
        info['ok']=orders==10000 and items==30000 and audit==3*(n//8+1) and owners==1 and info['integrity']=='ok' and info['fk']==0
        return info

def run(sides,tag,duration,steady):
    rate=512 if steady else 10000
    with contextlib.ExitStack() as contexts:
        servers={s:contexts.enter_context(start(s,tag,rate)) for s in sides}
        failed=[]
        t0=clock()+.5
        stamp=datetime.datetime.now(datetime.timezone.utc).isoformat()
        print('start',tag,sides,stamp,duration,flush=True)
        with cf.ThreadPoolExecutor(CLIENTS*len(sides)) as threads:
            tasks={s:[threads.submit(client,s,i,t0,duration,steady) for i in range(CLIENTS)] for s in sides}
            ram={s:[] for s in sides}
            while any(not f.done() for fs in tasks.values() for f in fs):
                sec=round(clock()-t0,2)
                for s,(p,db) in servers.items():
                    ram[s].append([sec,mem(p.pid)])
                if steady:print('elapsed',sec,'PSS MiB',[x[-1][1] for x in ram.values()],flush=True)
                cf.wait([f for fs in tasks.values() for f in fs],timeout=15 if steady else 2)
            for s,fs in tasks.items():
                rows=sorted(r for f in fs for r in f.result())
                length=max(duration,max(x[0]+x[1]/1000 for x in rows))
                p,db=servers[s]
                ram[s].append([round(length,3),mem(p.pid)])
                info=verify(db,len(rows))
                result=dict(start=stamp,duration=round(length,4),targetSeconds=duration,clients=CLIENTS,rate=rate,
                    tls='TLSv1.3',serialWrites=(s in 'zg'),side=s,tag=tag,db=info,memory=ram[s],summary=summary(rows,length),
                    byOp={key:summary([r for r in rows if r[2]==j],length) for j,key in enumerate(OPS)},
                    scheduleP99=pct([r[4] for r in rows],.99))
                if steady:
                    result['minutes']=[summary(rows[i:i+3840],min(60,duration-i/64)) for i in range(0,len(rows),3840)]
                save(tag+s,result)
                with gzip.open(OUT/(tag+s+'.csv.gz'),'wt') as f:
                    f.write('start_s,latency_ms,operation,error,schedule_delay_ms\n')
                    for t,ms,j,err,late in rows:
                        f.write(f'{t},{ms},{OPS[j]},{err},{late}\n')
                print(tag,s,result['summary'],info,flush=True)
                if not info['ok'] or result['summary']['errors']:failed.append((s,[r for r in rows if r[3]][:2]))
        if failed:raise RuntimeError(failed)

if __name__=='__main__':
    if not __debug__:raise RuntimeError('Assertion checks must be enabled')
    with tempfile.TemporaryDirectory(prefix='ledger-',dir=DIR) as tmp:
        setup(tmp)
        if sys.argv[1]=='check':run('zgrn','check',3,True)
        elif sys.argv[1]=='soak':run('zgrn','soak',600,True)
        elif sys.argv[1]=='peak':
            for i,seq in enumerate(['zgrn','grnz','rnzg']):
                for s in seq:run(s,'peak'+str(i),12,False)
        else:raise ValueError('choose check, soak or peak')
