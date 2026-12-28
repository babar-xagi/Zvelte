"""Linux process benchmarks. Always run from benchmark/."""
from pathlib import Path
import gzip, json, os, platform, shutil, subprocess as sp, time, datetime
from hashlib import sha256

root = Path(__file__).resolve().parent
os.chdir(root)
work = root/'.work'
data = root/'data'
data.mkdir(exist_ok=True)
sides = ['zvelte','svelte']
apps = ['counter','list','grid','tree','tasks','routes']
z = str(root.parent/'target/release/zvelte')
vite = str(root/'node_modules/.bin/vite')
checker = str(root/'node_modules/.bin/svelte-check')
def output(*cmd):
    return sp.check_output(cmd, text=True).strip()
def save(file, obj):
    (data/file).write_text(json.dumps(obj,indent=2)+'\n')
def process(cmd, cwd):
    # wait4 reports rusage for this reaped child, independently per launch.
    with (work/'latest.log').open('wb') as log:
        start = time.perf_counter_ns()
        with sp.Popen(cmd,cwd=cwd,stdout=log,stderr=log) as p:
            _,status,usage = os.wait4(p.pid,0)
            elapsed = time.perf_counter_ns()-start
            p.returncode = os.waitstatus_to_exitcode(status)
    if p.returncode:
        raise RuntimeError((cmd,(work/'latest.log').read_text()))
    return dict(ms=elapsed/1e6, cpu_ms=1000*(usage.ru_utime+usage.ru_stime), rss_kib=usage.ru_maxrss)

sp.run(['cargo','build','--locked','--offline','--release'],cwd='..',check=True)
sp.run(['node','fixtures.mjs'],check=True)
# Support hashed Cargo build directories as well as target/release/deps.
libdirs={Path('../target/release/deps')}
for pattern in ('*.rlib','*.so'):
    libdirs.update(p.parent for p in Path('../target/release/build').rglob(pattern))
sp.run(['rustc','--edition=2024','-O','-C','panic=abort','--extern',
        'zvelte=../target/release/libzvelte.rlib',*['-Ldependency='+str(p) for p in sorted(libdirs)],'warm.rs','-o','.work/warm'],check=True)
env=dict(utc=datetime.datetime.now(datetime.UTC).isoformat(), kernel=platform.release(),
    os=platform.freedesktop_os_release()['PRETTY_NAME'], cpu=next(l.split(':')[1].strip()
    for l in Path('/proc/cpuinfo').read_text().splitlines() if l.startswith('model name')),
    cpus=len(os.sched_getaffinity(0)), ram_kib=int(Path('/proc/meminfo').read_text().split()[1]),
    rust=output('rustc','--version'), node=output('node','-v'), npm=output('npm','-v'),
    python=platform.python_version(), zvelte=output(z,'--version'), git=output('git','rev-parse','HEAD'),
    modified=output('git','diff','HEAD','--name-only','--','../src','../Cargo.toml'),
    npm_versions=json.loads(output('npm','ls','--depth=0','--json'))['dependencies'],
    binary_bytes=Path(z).stat().st_size, lock_sha256=sha256(Path('package-lock.json').read_bytes()).hexdigest())
env['npm_versions']={k:v['version'] for k,v in env['npm_versions'].items()}
env['binary_sha256']=sha256(Path(z).read_bytes()).hexdigest()
env['source_sha256']={str(p.relative_to('..')):sha256(p.read_bytes()).hexdigest() for p in
    sorted(Path('../src').rglob('*')) if p.suffix in ('.rs','.js') and p.is_file()}
env['fixture_sha256']={str(p.relative_to(work)):sha256(p.read_bytes()).hexdigest()
    for side in sides for app in apps for p in sorted((work/side/app).rglob('*'))
    if p.is_file() and not set(p.relative_to(work).parts)&{'dist','.svelte-kit','.zvelte','node_modules'}}
env['frontend']='Rust source build, lang=py (unreleased)'
env['modified']=output('git','status','--short','-uall','--','../src','../Cargo.toml','../Cargo.lock')
save('environment.json',env)
save('fixtures.json',{path:(work/path).read_text() for path in env['fixture_sha256']})
results=[]
# Rotate scenario order and alternate which tool runs first within a pair.
for task,n in [('build',10),('check',4)]:
    cases = apps if task=='build' else apps[:-1]
    for r in range(-2 if task=='build' else -1,n):
        for i in range(len(cases)):
            app=cases[(i+r)%len(cases)]
            for pos,side in enumerate(sides[::(-1 if (r+apps.index(app))%2 else 1)]):
                cwd=work/side/app
                if task=='build' and (cwd/'dist').exists():
                    shutil.rmtree(cwd/'dist')
                cmd = [z,task] if side=='zvelte' else ([vite,'build'] if task=='build' else
                    [checker,'--no-tsconfig','--ignore','dist','--output','machine'])
                sample=process(cmd,cwd)
                if r>=0:
                    results.append(dict(side=side,app=app,task=task,round=r,order=pos,**sample))
            print(task,r,app,flush=True)
        save('process.json',results)
assets=[]
for app in apps:
    for side in sides:
        cwd=work/side/app
        out=cwd/'dist'
        files=[]
        for p in sorted(out.rglob('*')):
            if p.is_file() and p.name != ".zvelte-build":
                content=p.read_bytes()
                files.append(dict(path=str(p.relative_to(out)),raw=len(content),
                    gzip=len(gzip.compress(content,compresslevel=9,mtime=0)),sha256=sha256(content).hexdigest()))
        assert sum(f['path'].endswith('.html') for f in files)==(4 if app=='routes' else 1)
        assert all(f['path'].endswith(('.js','.html','.css','.json')) for f in files)
        src=[p for p in cwd.rglob('*.'+side) if p.is_file() and not any(part in ('.svelte-kit','node_modules','.zvelte','dist') for part in p.parts)]
        assets.append(dict(side=side,app=app,files=files,components=len(src),
             source_bytes=sum(p.stat().st_size for p in src)))
save('assets.json',assets)
warm=[]
for i,app in enumerate(apps[:3]):
    for side in sides[::1 if i%2==0 else -1]:
        cmd=['.work/warm'] if side=='zvelte' else ['node','warm.mjs']
        values=list(map(float,output(*cmd,work/side/app/('App.'+side)).splitlines()))
        assert len(values)==30
        warm.append(dict(side=side,app=app,ms=values))
save('warm.json',warm)
print('Process benchmarks complete')
