"""Rebuild the archived six apps with Zig, optionally Rust, and Bun + Vite."""
from pathlib import Path
from hashlib import sha256
from datetime import datetime, timezone
import gzip, json, os, platform, shutil, subprocess as sp, sys, time

root=Path(__file__).resolve().parents[1]
os.chdir(root)
pair='--zig-only' in sys.argv
work=root/('.work/bun-zig' if pair else '.work/bun-match')
smoke='--smoke' in sys.argv
data=work if smoke else root/('bun/zig-vs-svelte/data' if pair else 'bun/data')
sides=['zig','svelte'] if pair else ['zvelte','zig','svelte']
apps=['counter','list','grid','tree','tasks','routes']
orders=['01','10']*3 if pair else ['012','120','201','210','102','021']
commands={
    'zvelte':[root.parent/'target/release/zvelte','build'],
    'zig':[root.parent/'zigsrc/zig-out/bin/zvelte','build'],
    'svelte':['bun','--bun',root/'node_modules/vite/bin/vite.js','build']
}
def save(key,value):
    (data/(key+'.json')).write_text(json.dumps(value,indent=2)+'\n')
def output(*args):
    return sp.check_output(args,text=True).strip()
def digest(p):
    return sha256(p.read_bytes()).hexdigest()
def measure(side,app):
    cwd=work/side/app
    out=cwd/'dist'
    if out.exists():shutil.rmtree(out)
    with (work/'last.log').open('wb') as log:
        start=time.perf_counter_ns()
        with sp.Popen(commands[side],cwd=cwd,stdout=log,stderr=log) as proc:
            _,status,ru=os.wait4(proc.pid,0)
            ms=(time.perf_counter_ns()-start)/1e6
            proc.returncode=os.waitstatus_to_exitcode(status)
    if proc.returncode:raise RuntimeError((work/'last.log').read_text())
    return dict(ms=ms,cpu_ms=(ru.ru_utime+ru.ru_stime)*1000,rss_kib=ru.ru_maxrss)
def run():
    if work.exists():shutil.rmtree(work)
    work.mkdir(parents=True)
    data.mkdir(parents=True,exist_ok=True)
    sources=json.loads(Path('data/fixtures.json').read_text())
    inputs={name:sha256(code.encode()).hexdigest() for name,code in sources.items()}
    assert inputs==json.loads(Path('data/environment.json').read_text())['fixture_sha256']
    for name,code in sources.items():
        file=work/name
        assert file.resolve().is_relative_to(work)
        file.parent.mkdir(parents=True,exist_ok=True)
        file.write_text(code)
    shutil.copytree(work/'zvelte',work/'zig')
    for name in sources:
        if name.startswith('zvelte/'):assert digest(work/name)==digest(work/'zig'/name[7:])
    version=output('bun','--bun',commands['svelte'][2],'--version')
    assert 'bun-' in version,version
    env=dict(utc=datetime.now(timezone.utc).isoformat(),kernel=platform.release(),
        cpu=next(x.split(':')[-1].strip() for x in Path('/proc/cpuinfo').read_text().splitlines() if 'model name' in x),
        cpu_count=os.cpu_count(),zig=output('zig','version'),
        bun=output('bun','--version'),vite_runtime=version,driver=output('node','--version'),
        parser=output('pkg-config','--modversion','python3-embed'),
        revision=output('git','rev-parse','HEAD'),fixture_sha256=inputs,
        npm={p:json.loads((root/'node_modules'/p/'package.json').read_text())['version']
             for p in ['svelte','@sveltejs/kit','vite','@sveltejs/vite-plugin-svelte','playwright']},
        binary_sha256={s:digest(commands[s][0]) for s in sides if s!='svelte'},
        source_sha256={str(p.relative_to('..')):digest(p) for tree in (['../zigsrc/src'] if pair else ['../src','../zigsrc/src'])
                       for p in sorted(Path(tree).rglob('*')) if p.is_file() and p.suffix!='.md' and '__pycache__' not in p.parts})
    if pair:
        env['binary_sha256']['bun']=digest(Path(shutil.which('bun')))
        env['lockfile_sha256']=digest(Path('package-lock.json'))
        env['order']=orders
    else:
        env['rust']=output('rustc','--version')
    save('environment',env)
    results=[]
    for r in range(0 if smoke else -1,1 if smoke else 6):
        for j in range(6):
            i=(r+j)%6
            app=apps[i]
            for order,k in enumerate(orders[(r+i)%6]):
                side=sides[int(k)]
                row=measure(side,app)
                if r>=0:results.append(dict(app=app,side=side,order=order,round=r,**row))
            print('build',r,app,flush=True)
    save('builds',results)
    assets=[]
    for app in apps:
        for side in sides:
            dist=work/side/app/'dist'
            files=[]
            for p in sorted(dist.rglob('*')):
                if not p.is_file() or p.name=='.zvelte-build':continue
                content=p.read_bytes()
                assert p.suffix in ['.html','.css','.json','.js'],p
                files.append(dict(path=str(p.relative_to(dist)),raw=len(content),
                        gzip=len(gzip.compress(content,compresslevel=9,mtime=0)),sha256=digest(p)))
            assert sum(f['path'].endswith('.html') for f in files)==(4 if app=='routes' else 1)
            assets.append(dict(side=side,app=app,files=files))
    save('assets',assets)
if __name__=='__main__':
    run()
    sp.run(['node','browser.mjs','--bun-match']+(['--zig-only'] if pair else [])+(['--smoke'] if smoke else []),check=True)
