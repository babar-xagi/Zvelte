// Run from benchmark/. Untimed correctness gate for Rust dev patches.
import assert from 'node:assert/strict';
import {mkdtempSync,writeFileSync,statSync,rmSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {setTimeout as pause} from 'node:timers/promises';
import {launch} from '../chromium.mjs';

const bin=resolve(process.env.ZVELTE_BIN || '../target/release/zvelte');
const browser=await launch();
try {
  for (const maps of [false,true]) {
    const dir=mkdtempSync(tmpdir()+'/zvelte-hot-');
    const write=(file,source)=>writeFileSync(dir+'/'+file,source);
    const backend = maps ? `<script context="server">
def read_status():
    return "private v1"
</script>` : '';
    const root=`${backend}<script lang="py">
Label = component("./Label.zvelte")
count = 0
next = 2
other = 0
def unrelated():
    other += 1
def increment():
    count += 1
def both():
    count += 1
    next += 1
</script>
<main><button id="inc" onclick={increment}>Add</button><button id="both" onclick={both}>Both</button>
<button id="other" onclick={unrelated}>{other}</button>
<input /><output>{count}</output><span title={count + next}>{count + next}</span><Label /><Label /></main>`;
    const label=(text,color='red')=>`<b>${text}</b><style>b { color: ${color}; }</style>`;
    write('app.toml',`[project]\nname="Hot"\n[dev]\nport=4573\n[build]\nminify=${!maps}\nsource_maps=${maps}\nasset_hashing=false\n`);
    write('app.zvelte',root);
    write('Label.zvelte',label('before'));
    const child=spawn(bin,['dev'],{cwd:dir});
    let logs='';
    for(const stream of [child.stdout,child.stderr]) stream.on('data',b=>logs+=b);
    const closed=once(child,'close');
    const page=await browser.newPage();
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    page.setDefaultTimeout(4000);
    try {
      for(let i=0;i<200&&!logs.includes('http://');i++) await pause(25);
      const url=logs.match(/http:\/\/127\.0\.0\.1:\d+\//)?.[0];
      assert(url, logs);
      await page.goto(url);
      if (maps) {
        assert.equal(await page.evaluate(()=>window.read_status()),'private v1');
        const module=await (await fetch(url+'__zvelte_handlers.js?v=1')).text();
        assert(module.includes('function increment(') && !module.includes('private v1'));
      }
      const reads=await page.evaluate(()=>{
        const target=document.querySelector('main > span');
        const proto=CharacterData.prototype;
        const data=Object.getOwnPropertyDescriptor(proto,'data');
        const attr=target.getAttribute;
        let text=0, title=0;
        Object.defineProperty(proto,'data',{...data,get(){
          if(this===target.firstChild) text++;
          return data.get.call(this);
        }});
        target.getAttribute=function(k){ if(k==='title') title++; return attr.call(this,k); };
        try {
          document.querySelector('#other').click();
          const before={text,title};
          document.querySelector('#both').click();
          return [before,{text,title}];
        } finally {
          Object.defineProperty(proto,'data',data);
          delete target.getAttribute;
        }
      });
      assert.deepEqual(reads,[{text:0,title:0},{text:0,title:1}]);
      assert.equal(await page.locator('main > span').first().getAttribute('title'),'4');
      assert.equal(await page.locator('main > span').first().textContent(),'4');
      await page.fill('input','preserved');
      await page.evaluate(()=>window.saved=document.activeElement);
      const js=()=>statSync(dir+'/.zvelte/dev/app.js',{bigint:true}).mtimeNs;
      const mtime=js();
      write('Label.zvelte',label('after'));
      await page.waitForFunction(()=>[...document.querySelectorAll('b')].every(n=>n.textContent==='after'));
      assert.equal(await page.locator('b').count(),2);
      if (!maps) assert.equal(js(),mtime);
      assert.match(logs,/reused 1\/2 parses, hot patch/);
      await pause(100);
      write('Label.zvelte',label('after','blue'));
      await page.waitForFunction(()=>getComputedStyle(document.querySelector('b')).color==='rgb(0, 0, 255)');
      assert(await page.evaluate(()=>window.saved===document.activeElement && window.saved.value==='preserved'));
      assert.equal(await page.textContent('output'),'1');
      await page.click('#inc');
      assert.equal(await page.textContent('output'),'2');
      await pause(100);
      await page.focus('input');
      await page.evaluate(()=>window.btn=document.querySelector('#inc'));
      const ready=page.waitForRequest(r=>r.url().endsWith('/__zvelte_reload?v=4'));
      const moduleLoaded=page.waitForResponse(r=>r.url().includes('__zvelte_handlers.js?') && r.ok());
      const edited=root.replace('count += 1','count += 3');
      write('app.zvelte',edited);
      await Promise.all([moduleLoaded,ready]);
      assert.equal(await page.textContent('output'),'2');
      assert(await page.evaluate(()=>window.btn===document.querySelector('#inc') && window.saved===document.activeElement));
      await page.click('#inc');
      assert.equal(await page.textContent('output'),'5');
      write('app.zvelte',edited.replace('count = 0','count = 7'));
      await page.waitForFunction(()=>document.querySelector('output')?.textContent==='7');
      assert(await page.evaluate(()=>!window.btn));
      await page.click('#inc');
      assert.equal(await page.textContent('output'),'10');
      assert.equal(await page.locator('b').first().textContent(),'after');
      if (maps) {
        const reloaded=page.waitForEvent('load');
        write('app.zvelte',edited.replace('count = 0','count = 7').replace('private v1','private v2'));
        await reloaded;
        assert.equal(await page.evaluate(()=>window.read_status()),'private v2');
      }
      assert.deepEqual(errors,[]);
      console.log('Passed multi-key update, child text, CSS, focus, script replacement and incompatible state reload', {maps});
    } catch(e) { console.error(logs,errors); throw e; }
    finally {
      await page.close();
      child.kill();
      await closed;
      rmSync(dir,{recursive:true,force:true});
    }
  }
} finally { await browser.close(); }
