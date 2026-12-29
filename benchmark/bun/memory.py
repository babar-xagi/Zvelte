"""Isolate peak RSS from the Python launcher's own resident memory."""
from run import root, work, apps, sides, orders, commands, save, digest, data
from pathlib import Path
import json, shutil, subprocess as sp

env=json.loads((data/'environment.json').read_text())
for s,h in env['binary_sha256'].items():
    exe=Path(shutil.which('bun')) if s=='bun' else commands[s][0]
    assert digest(exe)==h
base=work/'rss'
if base.exists():shutil.rmtree(base)
for side in sides:
    for app in apps:
        src=work/side/app
        dst=base/side/app
        shutil.copytree(src,dst,ignore=shutil.ignore_patterns('dist','.zvelte','node_modules','.svelte-kit'))
        for path,h in env['fixture_sha256'].items():
            prefix=('zvelte' if side=='zig' else side)+'/'+app+'/'
            if path.startswith(prefix):assert digest(dst/path[len(prefix):])==h
rows=[]
for r in range(-1,6):
    for j in range(6):
        i=(r+j)%6
        app=apps[i]
        for order,k in enumerate(orders[(i+r)%6]):
            side=sides[int(k)]
            cwd=base/side/app
            if (cwd/'dist').exists(): shutil.rmtree(cwd/'dist')
            with (base/'last.log').open('wb') as f:
                sp.run(['/usr/bin/time','-f','%M','-o',base/'rss.txt',*commands[side]],cwd=cwd,stdout=f,stderr=f,check=True)
            kib=int((base/'rss.txt').read_text().strip())
            assert kib>0
            if r>=0:rows.append(dict(app=app,side=side,order=order,round=r,kib=kib))
    print('RSS round',r,flush=True)
save('memory',rows)
