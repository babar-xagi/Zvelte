// Run from benchmark/. Exercise real emitted scripts, including prerendered
// markup captured before the application script is allowed to execute.
import assert from 'node:assert/strict';
import {mkdtempSync,writeFileSync,readFileSync,rmSync,readdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {execFileSync} from 'node:child_process';
import {launch} from '../chromium.mjs';

const exe=resolve(process.env.ZVELTE_BIN || '../target/release/zvelte');
const dir=mkdtempSync(tmpdir()+'/zvelte-runtime-');
const browser=await launch();
const app = `<script>
import Badge from './Badge.zvelte';
let items = [{id:1,name:"One"},{id:2,name:"Two"},{id:3,name:"Three"}];
let ids = [2, 3, 5];
function useList() { ids = window.nextList; }
let count = 0;
let shown = true;
let selected = "";
let typed = "initial";
function reverse() { items = items.slice().reverse(); }
function replace() { items = [{id:3,name:"Third"},{id:4,name:"Four"},{id:1,name:"First"}]; }
function mutate() { items[0].name = "Changed"; }
function clear() { items = []; }
function pick(v) { selected = v; }
function observe(node) {
  return { destroy() { window.destroyed.push(node.dataset.key); } };
}
</script>
<script lang="py">
\tdef greet() :
\talert('Welcome to Svelte!');
\tdef welcome(name):
\t\talert("Hello, " + name + "!")
</script>
<main>
  <button id="greet" onclick={greet}>click me</button>
  <button id="welcome" onclick={welcome('Zvelte')}>Welcome</button>
  <button id="inc" click={count++}>+</button>
  <button id="flip" click={shown = !shown}>Toggle</button>
  <button id="reverse" click={reverse}>Reverse</button>
  <button id="replace" click={replace}>Replace</button>
  <button id="mutate" click={mutate}>Mutate</button>
  <button id="clear" click={clear}>Clear</button>
  <input id="bound" bind:value={typed}><output id="typed">{typed}</output>
  <output id="selection">{selected}</output>
  {#if shown}
    <section>{#each items as item, i (item.id)}<article data-key={item.id} use:observe><button click={pick(item.name)}>{i}:{item.name}</button><input><Badge name={item.name}>{count}</Badge></article><small>{item.id}</small>{/each}</section>
  {/if}
  <ol>{#each items as x}<li>{x.name}</li>{/each}</ol>
  <button id="apply" click={useList}>Apply</button>
  <div id="compact">{#each ids as v (v)}<u data-id={v}>{v}</u>{/each}</div>
  <footer>End</footer>
</main>`;
try {
  writeFileSync(dir+'/app.zvelte',app);
  writeFileSync(dir+'/Badge.zvelte','<script>\nexport let name = "";\n</script>\n<b>{name}<slot/></b>');
  for(const [ssr,minify] of [[false,false],[false,true],[true,false],[true,true]]){
    writeFileSync(dir+'/app.toml','[project]\nname="runtime"\n[build]\nssr='+ssr+'\nminify='+minify+'\nsource_maps=true\n');
    execFileSync(exe,['build'],{cwd:dir,stdio:'pipe'});
    const html=readFileSync(dir+'/dist/index.html','utf8');
    const js=readFileSync(dir+'/dist/app.js','utf8');
    const map=JSON.parse(readFileSync(dir+'/dist/app.js.map'));
    assert.equal(map.sources.length,2);
    const page=await browser.newPage();
    const errors=[];
    page.on('pageerror',e=>errors.push(e.message));
    await page.setContent(html.replace(/<script src="[^"]+"><\/script>/,''));
    const before=await page.evaluate(()=>{
      window.destroyed=[];
      window.nodes=[...document.querySelectorAll('#app *')];
      if(window.nodes.length){
        document.querySelector('#bound').value='typed before startup';
        document.querySelector('footer').insertAdjacentHTML('beforebegin','<aside>stale</aside>');
      }
      return window.nodes.length;
    });
    await page.addScriptTag({content:js});
    await page.evaluate(()=>document.dispatchEvent(new Event('DOMContentLoaded')));
    assert.deepEqual(errors,[]);
    assert.equal(await page.locator('article').count(),3);
    if(ssr){
      assert(before>15);
      assert.deepEqual(await page.evaluate(()=>window.nodes.filter(n=>!n.isConnected).map(n=>n.outerHTML.slice(0,80))),[]);
      assert.equal(await page.locator('aside').count(),0);
      assert.equal(await page.locator('#typed').innerText(),'typed before startup');
    }
    const click=id=>page.evaluate(id=>document.querySelector('#'+id).click(),id);
    const messages=[];
    page.on('dialog',async dialog=>{
      messages.push(dialog.message());
      await dialog.accept();
    });
    await click('greet');
    await click('welcome');
    assert.deepEqual(messages,['Welcome to Svelte!','Hello, Zvelte!']);
    await page.evaluate(()=>{
      window.firstLi=document.querySelector("li");
      window.rows=Array.from(document.querySelectorAll('article'));
      window.field=rows[0].querySelector('input');
      field.value='keep me';
      field.focus();
    });
    await page.evaluate(()=>{
      const root=document.querySelector("section");
      window.changes=0;
      window.writes=new MutationObserver(records=>window.changes+=records.length);
      writes.observe(root,{attributes:true,subtree:true,attributeFilter:["data-key"]});
    });
    await click('inc');
    assert.equal(await page.locator('article b').first().innerText(),'One1');
    assert.equal(await page.evaluate(()=>window.changes),0);
    await click('reverse');
    assert.deepEqual(await page.locator('article button').allTextContents(),['0:Three','1:Two','2:One']);
    assert.deepEqual(await page.locator('small').allTextContents(),['3','2','1']);
    assert(await page.evaluate(()=>Array.from(document.querySelectorAll('article')).every((n,i)=>n===rows[2-i])));
    assert(await page.evaluate(()=>field.value==='keep me' && field===document.activeElement));
    assert(await page.evaluate(()=>firstLi===document.querySelector("li") && firstLi.textContent==="Three"));
    await click('replace');
    assert.deepEqual(await page.locator('article b').allTextContents(),['Third1','Four1','First1']);
    assert.deepEqual(await page.evaluate(()=>window.destroyed),['2']);
    await page.locator('article button').last().click();
    assert.equal(await page.locator('#selection').innerText(),'First');
    await click('mutate');
    assert.equal(await page.locator('article button').first().innerText(),'0:Changed');
    await click('flip');
    assert.equal(await page.locator('article').count(),0);
    assert.deepEqual(await page.evaluate(()=>window.destroyed.slice().sort()),['1','2','3','4']);
    await click('flip');
    await click('clear');
    await click('inc');
    assert.equal(await page.locator('article').count(),0);
    assert.equal(await page.evaluate(()=>window.destroyed.length),7);
    assert.deepEqual(errors,[]);
    // Deterministic inserts, deletions, rotations, shuffles and clears.
    // The reference model retains only nodes whose keys survived each edit.
    await page.evaluate(()=>{
      const read=()=>[...document.querySelectorAll('#compact u')];
      let seed=1234;
      const random=()=>((seed=Math.imul(seed,1664525)+1013904223>>>0)/4294967296);
      for(let step=0;step<100;step++){
        const old=new Map(read().map(n=>[+n.dataset.id,n]));
        const values=Array.from({length:24},(_,i)=>i);
        for(let j=values.length-1;j>0;j--){
          const k=Math.floor(random()*(j+1));
          [values[k],values[j]]=[values[j],values[k]];
        }
        window.nextList=values.slice(0,step%11===0?0:Math.floor(random()*25));
        document.querySelector('#apply').click();
        const rows=read();
        if(rows.length!==nextList.length)throw Error('row count at '+step);
        rows.forEach((n,i)=>{
          const id=nextList[i];
          if(n.textContent!==String(id)||n.dataset.id!==String(id)||(old.has(id)&&old.get(id)!==n))
            throw Error('row mismatch at '+step+' index '+i);
        });
      }
    });
    assert.deepEqual(errors,[]);
    await page.close();
    console.log('Passed keyed rows, cleanup, focus, child props and slot updates',{ssr,minify,before});
  }
} finally {
  await browser.close();
  rmSync(dir,{recursive:true,force:true});
}
