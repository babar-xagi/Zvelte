import { launch } from './chromium.mjs';
import { createServer } from 'node:http';
import { resolve, extname } from 'node:path';
import { readFileSync, writeFileSync, readdirSync, mkdtempSync, copyFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { spawn, execFileSync } from 'node:child_process';
import { setTimeout as pause } from 'node:timers/promises';
import { once } from 'node:events';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
const match=process.argv.includes('--bun-match');
const pair=match && process.argv.includes('--zig-only');
const work=pair?'.work/bun-zig':match?'.work/bun-match':'.work';
const sides=pair?['zig','svelte']:match?['zvelte','zig','svelte']:['zvelte','svelte'], apps=['counter','list','grid','tree','tasks','routes'];
const smoke=process.argv.includes('--smoke');
const scriptProbe=process.argv.includes('--probe-script');
const releaseProbe=scriptProbe && process.argv.includes('--released');
const compareRelease=process.argv.includes('--compare-release');
const releaseBin=process.env.ZVELTE_RELEASE_BIN;
if (releaseProbe || compareRelease) {
  assert(releaseBin,'Set ZVELTE_RELEASE_BIN to the installed 0.7.0 binary');
  assert.equal(execFileSync(releaseBin,['--version'],{encoding:'utf8'}).trim(),'zvelte version 0.7.0');
}
const folder=match?(smoke?work:pair?'bun/zig-vs-svelte/data':'bun/data'):(smoke?'.work':'data');
const save=(file,values)=>writeFileSync(folder+'/'+file+'.json', JSON.stringify(values,null,2)+'\n');
const docs=JSON.parse(readFileSync(match?folder+'/assets.json':'data/assets.json','utf8'));
const artifacts = new Map();
for (const {side,app,files} of scriptProbe?[]:docs) for (const file of files) {
  const buf=readFileSync(`${work}/${side}/${app}/dist/${file.path}`);
  assert.equal(createHash('sha256').update(buf).digest('hex'),file.sha256);
  artifacts.set([side,app,file.path].join('/'),buf);
}
// Use a separate directory for the wheel. Never overwrite measured source output.
const compareApps=['grid','tree'];
if(compareRelease) {
  const baseline=JSON.parse(readFileSync('baseline/v070/assets.json','utf8'));
  for(const app of compareApps) {
    const tmp=mkdtempSync(resolve(tmpdir(),'zvelte-wheel-'));
    try {
      const src=resolve('.work','zvelte',app);
      for(const name of readdirSync(src)) {
        if(name.endsWith('.zvelte') || name==='app.toml') copyFileSync(resolve(src,name),resolve(tmp,name));
      }
      execFileSync(releaseBin,['build'],{cwd:tmp});
      for(const file of baseline.find(r=>r.side==='zvelte' && r.app===app).files) {
        const buf=readFileSync(resolve(tmp,'dist',file.path));
        assert.equal(createHash('sha256').update(buf).digest('hex'),file.sha256);
        artifacts.set('wheel/'+app+'/'+file.path,buf);
      }
    } finally { rmSync(tmp,{recursive:true,force:true}); }
  }
}
let prefix;
const server=createServer((req,res)=>{
  let path=new URL(req.url,'http://localhost').pathname;
  if(path.endsWith('/')) path+='index.html';
  const file=artifacts.get(prefix+path);
  if(!file) return res.writeHead(404).end();
  res.writeHead(200,{'Content-Type':({'.js':'text/javascript','.css':'text/css','.html':'text/html','.json':'application/json'})[extname(path)],
    'Cache-Control':'no-store','Content-Length':file.length,
    'Cross-Origin-Opener-Policy':'same-origin','Cross-Origin-Embedder-Policy':'require-corp'});
  res.end(file);
});
server.listen(0,'127.0.0.1');
await once(server,'listening');
const base='http://127.0.0.1:'+server.address().port;
const browser=await launch();
const opts={viewport:{width:1280,height:800},reducedMotion:'reduce'};
const results=[],dev=[],meta={version:browser.version(),start:new Date().toISOString()};
function instrument(){
  const observer=new MutationObserver(()=>{
    const node=document.querySelector('#inc,form button');
    if(node) {
      window.firstButton=node;
      window.foundAt=performance.now();
      observer.disconnect();
    }
  });
  observer.observe(document,{childList:true,subtree:true});
}
async function exercise(app) {
  const q=s=>document.querySelector(s), all=s=>[...document.querySelectorAll(s)];
  const check=(ok,msg)=>{if(!ok)throw new Error(app+' failed '+msg)};
  check(crossOriginIsolated,'timer isolation');
  const metrics={}, info={};
  async function batch(name,id,n,layout=false) {
    const el=q('#'+id);
    if(layout) void document.body.offsetHeight;
    const start=performance.now();
    for(let i=0;i<n;i++) {
      el.click();
      await Promise.resolve();
      await Promise.resolve();
      if(layout) void document.body.offsetHeight;
    }
    (metrics[name]??=[]).push((performance.now()-start)/n);
  }
  const verify=(n)=>{
    check(q('#value').textContent==String(n),'counter = '+n+' actual '+q('#value').textContent);
    if(app==='grid') {
      const cells=all('section span');
      check(cells.length===300&&cells.every((e,i)=>e.textContent==String(n+i)), 'cell values');
    }
    if(app==='tree'){
      const tiles=all('article');
      check(tiles.length===50&&tiles.every((e,i)=>e.textContent==='Tile '+i+' = '+(n+i)), 'child prop values');
    }
  };
  if(app==='tasks'){
    const input=q('form input'),submit=q('form button');
    const rows=()=>all('main div').filter(el=>el.firstElementChild?.tagName==='BUTTON');
    const checkText=(n,total)=>check(q('p').textContent===n+' remaining / '+total+' total','task count '+q('p').textContent);
    const flush=async()=>{await Promise.resolve();await Promise.resolve()};
    const type=value=>{input.value=value;input.dispatchEvent(new Event('input',{bubbles:true}));};
    const measure=async(key,n,act)=>{
      const start=performance.now();
      for(let i=0;i<n;++i){act(i);await flush();}
      (metrics[key]??=[]).push((performance.now()-start)/n);
    };
    checkText(1,1);
    type('  ');submit.click();await flush();checkText(1,1);
    for(let cycle=-1;cycle<3;++cycle){
      const first=rows()[0];
      await measure('add',100,i=>{type('  Task '+i+' ');submit.click();});
      const added=rows();
      checkText(101,101);
      check(input.value==='' && added.length===101 && added[0]===first &&
        added.slice(1).every((r,i)=>r.querySelector('span').textContent==='Task '+i),'add / trim / retain');
      await measure('toggle',100,i=>added[i+1].firstElementChild.click());
      checkText(1,101);
      check(added.slice(1).every(r=>r.firstElementChild.textContent==='Undo'),'toggle');
      const reverse=all('main button').find(b=>b.textContent==='Reverse order');
      check(reverse.textContent==='Reverse order','reverse button');
      await measure('reorder',1,()=>reverse.click());
      const moved=rows();
      check(moved.every((r,i)=>r===added[100-i]),'task identity');
      await measure('remove',100,i=>moved[i].lastElementChild.click());
      checkText(1,1);
      check(rows().length===1 && rows()[0]===first && !reverse.isConnected,'remove');
      if(cycle<0) for(const key in metrics)metrics[key]=[];
    }
    info.verified=true;
    return {metrics,info};
  }
  verify(0);
  if(app==='routes'){
    info.reused=window.firstButton===q('#inc');
    check(info.reused,'SSR button identity');
    check(q('h1').textContent==='Overview','route');
    await batch('routeClick','inc',1);
    verify(1);
    return {metrics,info};
  }
  if(app==='list') {
    function verifyList(size,rev=false,append=false){
      const rows=all('li');
      check(rows.length===size,'size '+size);
      check(rows.every((el,i)=>{
        const index=rev ? (append && i===size-1?i:size-1-i-Number(append)) : i;
        return el.dataset.id===String(index)&&el.textContent==='Row '+index;
      }),'all row text and IDs');
      return rows;
    }
    for(let trial=-1;trial<3;trial++) {
      await batch('create','make',1,true);
      let rows=verifyList(1000);
      await batch('unrelated','inc',1,true);
      verify(trial+2);
      let after=verifyList(1000);
      info.keptOther=after.filter((e,i)=>e===rows[i]).length;
      await batch('reverse','reverse',1,true);
      rows=verifyList(1000,true);
      info.keptReverse=rows.filter((e,i)=>e===after[999-i]).length;
      await batch('append','append',1,true);
      after=verifyList(1001,true,true);
      info.keptAppend=rows.filter((e,i)=>e===after[i]).length;
      check([info.keptOther,info.keptReverse,info.keptAppend].every(n=>n===1000),'row identity');
      await batch('clear','clear',1,true);
      verifyList(0);
      await batch('create5k','many',1,true);
      verifyList(5000);
      await batch('clear5k','clear',1,true);
      verifyList(0);
      if(trial<0) for(const k in metrics) metrics[k]=[];
    }
  } else {
    const n=app==='counter'?1000:100;
    await batch('warm','inc',50);
    delete metrics.warm;
    verify(50);
    for(let i=1;i<=5;i++){
      await batch('change','inc',n);
      verify(50+i*n);
      if(app==='grid') {
        await batch('isolated','other',n);
        verify(50+i*n);
        check(q('#extra').textContent==String(i*n),'other');
      }
    }
  }
  if(app==='counter'){
    const el=q('#inc'),text=q('#value').firstChild;
    for(let j=1;j<=5;j++){
      const start=performance.now();
      for(let i=0;i<1000;i++)el.click();
      await Promise.resolve();await Promise.resolve();
      (metrics.burst??=[]).push((performance.now()-start)/1000);
      verify(5050+j*1000);
    }
    info.sameTextNode=text===q('#value').firstChild;
  }
  return {metrics,info};
}

async function test(side,app,round,order) {
  prefix=side+'/'+app;
  const context=await browser.newContext(opts);
  const page=await context.newPage();
  const errors=[];
  page.on('request',req=>{
    if(!req.url().startsWith(base+'/')||req.url().includes('/api/')||req.method()!=='GET')errors.push(req.url());
  });
  page.on('pageerror',e=>errors.push(e.message));
  page.on('response',res=>{if(res.status()>=400) errors.push(res.url())});
  await page.addInitScript(instrument);
  await page.goto(base+'/',{waitUntil:'load'});
  await page.waitForFunction(()=>window.foundAt!==undefined,null,{timeout:4000});
  await page.evaluate(()=>new Promise(ok=>requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(()=>ok())))));
  if(app==='routes') await pause(150);
  const nav=await page.evaluate(()=>({
    marker:window.foundAt, fcp:performance.getEntriesByName('first-contentful-paint')[0]?.startTime,
    load:performance.getEntriesByType('navigation')[0].loadEventEnd,
    requests:1+performance.getEntriesByType('resource').length
  }));
  const cdp=await context.newCDPSession(page);
  const heap=async()=>{
    await cdp.send('HeapProfiler.collectGarbage');
    return (await cdp.send('Runtime.getHeapUsage')).usedSize;
  };
  const {metrics,info}=await page.evaluate(exercise,app);
  if(app==='list'){
    info.emptyBytes=await heap();
    await page.evaluate(()=>document.querySelector('#many').click());
    await page.waitForFunction(()=>document.querySelectorAll('li').length===5000);
    info.fullBytes=await heap();
    info.nodes=await page.evaluate(()=>document.querySelectorAll('*').length);
    info.delta=info.fullBytes-info.emptyBytes;
  }
  if(app==='routes'){
    for (const title of ['Catalog','Reports','Settings','Overview']){
      await page.locator('nav a',{hasText:title}).click();
      await page.waitForFunction(t=>document.querySelector('h1')?.textContent===t,title,{timeout:3000});
    }
    info.returned=await page.locator('#value').textContent();
    assert.equal(info.returned,'1');
    for(const path of ['','catalog/','reports/','settings/']){
      const src=artifacts.get(prefix+'/'+path+'index.html').toString();
      assert(src.includes('<h1>'+(path?path[0].toUpperCase()+path.slice(1,-1):'Overview')+'</h1>'));
    }
  }
  assert.deepEqual(errors,[]);
  await context.close();
  return {side,app,round,order,nav,metrics,info};
}

async function devTest(side,round,order,script=false) {
  const z=side!=='svelte',dir=resolve(work,side,'counter'),src=dir+'/App.'+(z?'zvelte':'svelte');
  const original=readFileSync(src,'utf8');
  const source=script ? original.replace('count += 1','count += step()')
    .replace('</script>',(z?'def step():\n    return 1':'function step() { return 1; }')+'\n</script>')
    .replace('</main>','<output id="step">{step()}</output></main>') : original;
  const port=z?4181:4182;
  const url='http://127.0.0.1:'+port+'/';
  const context=await browser.newContext(opts);
  const page=await context.newPage();
  let logs='',loads=0;
  page.on('load',()=>loads++);
  if(script) writeFileSync(src,source);
  const start=performance.now();
  const binary=side==='zig'?'../zigsrc/zig-out/bin/zvelte':releaseProbe?releaseBin:'../target/release/zvelte';
  const command=z?[resolve(binary),'dev']:[
    ...(match?['bun','--bun',resolve('node_modules/vite/bin/vite.js')]:[resolve('node_modules/.bin/vite')]),
    '--host','127.0.0.1','--port',String(port),'--strictPort'];
  const child=spawn(command[0],command.slice(1),{cwd:dir,detached:true});
  const closed=once(child,'close');
  for(const stream of [child.stdout,child.stderr]) stream.on('data',b=>logs+=b);
  try {
    while(true) {
      if(child.exitCode!==null||performance.now()-start>10000) throw Error(logs);
      try {
        const res=await fetch(url,{headers:{connection:'close'}});
        if(res.ok && (await res.text()).includes('id="app"')) break;
      } catch {}
      await pause(5);
    }
    const html=performance.now()-start;
    await page.goto(url);
    await page.waitForSelector('#inc',{state:'attached',timeout:5000});
    const mounted=performance.now()-start;
    await page.evaluate(()=>document.querySelector('#inc').click());
    await page.waitForFunction(()=>document.querySelector('#value')?.textContent==='1',null,{timeout:3000});
    // Give the initial version poll and HMR connection time to settle.
    await pause(720+((round+1)*137)%500);
    if (script) {
      assert.equal(await page.textContent('#step'),'1');
      await page.evaluate(()=>window.originalButton=document.querySelector('#inc'));
      const before=loads,editStart=performance.now();
      writeFileSync(src,source.replace('return 1','return 3'));
      await page.waitForFunction(()=>document.querySelector('#step')?.textContent==='3',null,{timeout:6000});
      const edit=performance.now()-editStart;
      const state=await page.textContent('#value');
      const kept=await page.evaluate(()=>window.originalButton===document.querySelector('#inc'));
      await page.evaluate(()=>document.querySelector('#inc').click());
      await page.waitForFunction(v=>document.querySelector('#value').textContent===String(+v+3),state,{timeout:3000});
      return {side,round,order,edit,state,kept,loads:loads-before,after:await page.textContent('#value')};
    }
    const before=loads,editStart=performance.now();
    writeFileSync(src,original.replace('Counter A','Counter B'));
    await page.waitForFunction(()=>document.querySelector('h1')?.textContent==='Counter B',null,{timeout:6000});
    const edit=performance.now()-editStart;
    const state=await page.locator('#value').textContent();
    return {side,round,order,html,mounted,edit,state,loads:loads-before};
  } finally {
    if(child.exitCode===null) process.kill(-child.pid,'SIGTERM');
    await closed;
    writeFileSync(src,original);
    await context.close();
  }
}
// Separate from timing. Count reads of the native text data property and
// actual DOM mutations for one click on each grid control.
async function gridProbe(){
  const readings=[];
  for(const side of sides){
    prefix=side+'/grid';
    const page=await browser.newPage(opts);
    try{
      await page.goto(base+'/');
      await page.waitForFunction(()=>document.querySelectorAll('section span').length===300);
      const counts=await page.evaluate(async()=>{
        const grid=document.querySelector('section');
        const proto=CharacterData.prototype,original=Object.getOwnPropertyDescriptor(proto,'data');
        const nodes=new Set([...grid.querySelectorAll('span')].map(el=>el.firstChild));
        let reads=0;
        Object.defineProperty(proto,'data',{...original,get(){if(nodes.has(this))reads++;return original.get.call(this);}});
        const click=async(id)=>{
          reads=0;
          document.querySelector(id).click();
          await Promise.resolve();await Promise.resolve();
          return reads;
        };
        let mutations=0;
        const log=new MutationObserver(changes=>mutations+=changes.length);
        log.observe(grid,{subtree:true,childList:true,characterData:true});
        try{
          const sample=async(id)=>{
            mutations=0;
            const dataReads=await click(id);
            return {dataReads,mutations};
          };
          return {unrelated:await sample('#other'),changed:await sample('#inc')};
        }finally{
          Object.defineProperty(proto,'data',original);
          log.disconnect();
        }
      });
      assert.equal(counts.unrelated.mutations,0);
      assert.equal(counts.changed.mutations,300);
      readings.push({side,...counts});
    }finally{await page.close();}
  }
  console.log(readings);
  save('grid-probe',readings);
}
try {
  if(match) {
    const orders=pair?['01','10']:['012','120','201','210','102','021'];
    const sequence=(i)=>[...orders[(i+orders.length)%orders.length]].map(k=>sides[k]);
    // All selected tools run in each block. Rotate apps as well as tool order.
    if(!process.argv.includes('--only-dev')){
      for(let round=smoke?0:-1;round<(smoke?1:12);round++){
        for(let j=0;j<apps.length;j++){
          const i=(j+round+apps.length)%apps.length, app=apps[i];
          for(const [order,side] of sequence(round+i).entries()){
            console.log('page',round,side,app);
            const row=await test(side,app,round,order);
            if(round>=0) results.push(row);
          }
        }
        save('browser',results);
      }
      await gridProbe();
    }
    for(let round=smoke?0:-1;round<(smoke?1:6);round++){
      for(const script of [false,true]){
        for(const [order,side] of sequence(round+Number(script)).entries()){
          console.log('dev',round,side,script?'script':'text');
          const row=await devTest(side,round,order,script);
          if(round>=0)dev.push({...row,script});
        }
      }
      save('dev',dev);
    }
    save('browser-meta',{...meta,end:new Date().toISOString()});
  } else if(compareRelease) {
    const tools=['wheel',...sides];
    const orders=['012','120','201','210','102','021'];
    for(let round=-1;round<12;round++) {
      for(const app of round%2 ? [...compareApps].reverse() : compareApps) {
        const sequence=orders[(round+orders.length)%orders.length];
        for(let order=0;order<3;order++) {
          const row=await test(tools[sequence[order]],app,round,order);
          if(round>=0) results.push(row);
        }
      }
      console.log('release comparison',round);
    }
    save('release-comparison',{...meta,end:new Date().toISOString(),
      binary:createHash('sha256').update(readFileSync(releaseBin)).digest('hex'),
      assets:docs.filter(r=>compareApps.includes(r.app)),results});
  } else if(scriptProbe) {
    // Separate fixture and sessions keep the historical heading edit unchanged.
    const scripts=[];
    for(let round=smoke?0:-1;round<(smoke?1:8);round++) {
      for(let order=0;order<2;order++) {
        const side=sides[(round+order+2)%2];
        console.log('script',round,side);
        const sample=await devTest(side,round,order,true);
        if(round>=0) scripts.push(sample);
      }
    }
    save(releaseProbe?'released-script-edits':'script-edits',scripts);
  } else if(process.argv.includes('--probe-grid')) await gridProbe();
  else {
  for(let round=smoke?0:-1;round<(smoke?1:10);round++) {
    for(let i=0;i<apps.length;i++) {
      const index=(i+round+apps.length)%apps.length,app=apps[index];
      for(let order=0;order<2;order++){
        const side=sides[(round+index+order+2)%2];
        console.log('page',round,side,app);
        const row=await test(side,app,round,order);
        if(round>=0) results.push(row);
      }
    }
    save('browser',results);
  }
  for(let round=smoke?0:-1;round<(smoke?1:8);round++){
    for(let order=0;order<2;order++){
      const side=sides[(round+order+2)%2];
      console.log('dev',round,side);
      const row=await devTest(side,round,order);
      if(round>=0) dev.push(row);
    }
    save('dev',dev);
  }
  save('browser-meta',{...meta,end:new Date().toISOString()});
  }
} finally {
  await browser.close();
  server.close();
}
