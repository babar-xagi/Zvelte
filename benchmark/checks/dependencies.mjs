// Behavioral checks independent of the timing fixtures.
import assert from 'node:assert/strict';
import {mkdtempSync,writeFileSync,readFileSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {pathToFileURL} from 'node:url';
import {execFileSync} from 'node:child_process';
import {launch} from '../chromium.mjs';

const bin=resolve(process.env.ZVELTE_BIN || '../target/release/zvelte');
const dir=mkdtempSync(tmpdir()+'/zvelte-deps-');
const browser=await launch();
const constants=[3,7,0,1,11,4,60];
const source=`<script lang="py">
user = {"info": {"points": 2}}
rows = [{"score": 5}]
factor = 3
visible = True
noise = 0
total = derived(user.info.points * factor)
def unrelated():
    noise += 1
def edit():
    user.info.points += 1
    rows[0]["score"] += 2
    factor += 1
def hide():
    visible = False
</script>
<main><button id="other" onclick={unrelated}>{noise}</button><button id="edit" onclick={edit}>Edit</button><button id="hide" onclick={hide}>Hide</button>
<output title={user.info.points + rows[0]["score"]}>{total}</output>
<p>{user.info.points if visible else "hidden"}</p>
<section>${constants.map(n=>'<i>{factor * '+n+'}</i>').join(' ')}<i id="plain">{factor + 2}</i></section>
</main><style>i { color: #123456; }</style>`;
try {
  for (const ssr of [false,true]) for (const maps of [false,true]) {
    writeFileSync(dir+'/app.toml','[project]\nname="deps"\n[build]\nminify=true\nsource_maps='+maps+'\nssr='+ssr+'\n');
    writeFileSync(dir+'/app.zvelte',source);
    execFileSync(bin,['build'],{cwd:dir});
    const js=readFileSync(dir+'/dist/app.js','utf8');
    assert.equal(js.includes('function __series('),!maps);
    assert(!js.includes('__zvelteBind'));
    assert(js.includes('__dirty0'));
    const page=await browser.newPage();
    page.setDefaultTimeout(3000);
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    await page.goto(pathToFileURL(dir+'/dist/index.html').href);
    assert.equal(await page.textContent('output'),'6');
    const checks=await page.evaluate(()=>{
      const output=document.querySelector('output');
      const nodes=[...document.querySelectorAll('i')];
      const attr=output.getAttribute;
      let reads=0;
      output.getAttribute=function(name){ if(name==='title') reads++; return attr.call(this,name); };
      document.getElementById('other').click();
      const unrelated=reads;
      document.getElementById('edit').click();
      const after=reads;
      document.getElementById('hide').click();
      return {unrelated,after,reads,kept:nodes.every((n,i)=>n===document.querySelectorAll('i')[i]),
        color:getComputedStyle(nodes[0]).color, values:nodes.map(n=>n.textContent)};
    });
    assert.deepEqual(errors,[]);
    assert.deepEqual(checks,{unrelated:0,after:1,reads:1,kept:true,color:'rgb(18, 52, 86)',values:[...constants.map(n=>String(n*4)),'6']});
    assert.equal(await page.textContent('output'),'12');
    assert.equal(await page.getAttribute('output','title'),'10');
    assert.equal(await page.textContent('p'),'hidden');
    await page.close();
    console.log('Passed nested mutations, conditional, derived, mixed leaves and scoped CSS',{ssr,maps});
  }
} finally {await browser.close();rmSync(dir,{recursive:true,force:true});}
