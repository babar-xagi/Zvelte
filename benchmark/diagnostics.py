"""Probe what each default check command actually diagnoses. These are untimed."""
from pathlib import Path
import json, re, subprocess
root = Path.cwd()
probes = {
    "Valid control": "<p>{1 + 1}</p>",
    "Unknown template variable": "<p>{misspelled}</p>",
    "Mismatched closing tag": "<section>hello</article>",
    "Invalid script assignment": "<script>\nlet count = ;\n</script>\n<p>Hello</p>",
    "Clickable div without keyboard support": '<div EVENT={() => console.log(1)}>Action</div>',
    "Unused CSS selector": '<p>hello</p>\n<style>\n.missing { color: red }\n</style>'
}
# A previous checkJs follow-up must never affect the default probes.
followup_config = root/'.work/probes/svelte/jsconfig.json'
followup_config.unlink(missing_ok=True)
results = []
for label, source in probes.items():
    for side in ('zvelte','svelte'):
        z = side=='zvelte'
        d = root/'.work/probes'/side
        d.mkdir(parents=True,exist_ok=True)
        if z:
            (d/'app.toml').write_text('[project]\nentry = "App.zvelte"\n')
        body = source.replace('EVENT','onclick')
        if z and label=='Invalid script assignment':
            body='<script lang="py">\ncount =\n</script>\n<p>Hello</p>'
        elif z and label.startswith('Clickable'):
            body='<script lang="py">\ndef log():\n    print(1)\n</script>\n<div onclick={log}>Action</div>'
        elif z:
            body='<script lang="py">\nx = 1\n</script>\n'+body
        (d/('App.'+side)).write_text(body+'\n')
        cmd = [root.parent/'target/release/zvelte','check'] if z else [
            root/'node_modules/.bin/svelte-check','--no-tsconfig','--output','machine','--no-color']
        proc=subprocess.run(cmd,cwd=d,capture_output=True,text=True,timeout=30)
        log = re.sub(r'\x1b\[[0-9;]*m','',proc.stdout+proc.stderr).replace(str(d),'.').strip()
        if not z: assert 'COMPLETED' in log
        state = 'Error' if proc.returncode else ('Warning' if ' WARNING ' in log else 'Accepted')
        if label=='Valid control': assert state=='Accepted'
        print(side,label,state)
        results.append(dict(label=label,side=side,code=body,status=state,exit=proc.returncode,log=log))
Path('data/diagnostics.json').write_text(json.dumps(results,indent=2)+'\n')
# Isolate the effect of enabling JS diagnostics.
d = root/'.work/probes/svelte'
(d/'App.svelte').write_text(probes['Unknown template variable']+'\n')
(d/'jsconfig.json').write_text(json.dumps({'compilerOptions':{'allowJs':True, 'checkJs':True, 'skipLibCheck':True, 'module':'esnext','moduleResolution':'bundler','target':'esnext'}, 'include':['*.svelte']}))
proc=subprocess.run([root/'node_modules/.bin/svelte-check','--tsconfig','./jsconfig.json','--output','machine','--no-color'],cwd=d,capture_output=True,text=True,timeout=30)
Path('data/check-js.log').write_text((proc.stdout+proc.stderr).replace(str(d),'.'))

followup_config.unlink(missing_ok=True)
