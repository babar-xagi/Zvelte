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
    const root=`<script lang="py">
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
      write('app.zvelte',root.replace('count += 1','count += 3'));
      await page.waitForFunction(()=>document.querySelector('output')?.textContent==='0');
      await page.click('#inc');
      assert.equal(await page.textContent('output'),'3');
      assert.equal(await page.locator('b').first().textContent(),'after');
      assert.deepEqual(errors,[]);
      console.log('Passed multi-key update, child text, CSS, focus, state and script reload', {maps});
    } catch(e) { console.error(logs,errors); throw e; }
    finally {
      await page.close();
      child.kill();
      await closed;
      rmSync(dir,{recursive:true,force:true});
    }
  }
} finally { await browser.close(); }
