"""Measure RSS separately via a small launcher to avoid Python's pre-exec RSS floor."""
import json, shutil, subprocess as sp
from pathlib import Path
root = Path.cwd()
work = root/'.work'
samples=[]
cases=['counter','list','grid','tree','tasks','routes']
for app in cases:
    for side in ['zvelte','svelte']:
        d=work/'rss'/side/app
        if d.exists():
            shutil.rmtree(d)
        shutil.copytree(work/side/app,d,ignore=shutil.ignore_patterns('node_modules','dist','.svelte-kit','previous-config.txt','.zvelte'))
for i in range(-1,6):
    for j in range(len(cases)):
        app=cases[(i+j)%len(cases)]
        for pos,side in enumerate(['zvelte','svelte'][::1 if (i+cases.index(app))%2==0 else -1]):
            d=work/'rss'/side/app
            if (d/'dist').exists():
                shutil.rmtree(d/'dist')
            tool=root.parent/'target/release/zvelte' if side=='zvelte' else root/'node_modules/.bin/vite'
            sp.run(['/usr/bin/time','-f','%M','-o',work/'rss.txt',tool,'build'],cwd=d,stdout=sp.DEVNULL,check=True)
            val=int((work/'rss.txt').read_text().strip())
            assert val>0
            if i>=0: samples.append(dict(round=i,app=app,side=side,order=pos,kib=val))
    print('RSS round',i,flush=True)
Path('data/memory.json').write_text(json.dumps(samples,indent=2)+'\n')
