import { launch } from './chromium.mjs';
import { createServer } from 'node:http';
import { resolve, extname } from 'node:path';
import { readFileSync, writeFileSync, readdirSync, existsSync } from 'node:fs';
import { spawn } from 'node:child_process';
import { setTimeout as pause } from 'node:timers/promises';
import { once } from 'node:events';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
const sides=['zvelte','svelte'], apps=['counter','list','grid','tree','routes'];
const smoke=process.argv.includes('--smoke');
const folder=smoke?'.work':'data';
const save=(file,values)=>writeFileSync(folder+'/'+file+'.json', JSON.stringify(values,null,2)+'\n');
const docs=JSON.parse(readFileSync('data/assets.json','utf8'));
const artifacts = new Map();
for (const {side,app,files} of docs) for (const file of files) {
  const buf=readFileSync(`.work/${side}/${app}/dist/${file.path}`);
  assert.equal(createHash('sha256').update(buf).digest('hex'),file.sha256);
  artifacts.set([side,app,file.path].join('/'),buf);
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
    const node=document.querySelector('#inc');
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
  return {metrics,info};
}

async function test(side,app,round,order) {
  prefix=side+'/'+app;
  const context=await browser.newContext(opts);
  const page=await context.newPage();
  const errors=[];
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
    for(const path of ['','catalog/','reports/','settings/']){
      const src=artifacts.get(prefix+'/'+path+'index.html').toString();
      assert(src.includes('<h1>'+(path?path[0].toUpperCase()+path.slice(1,-1):'Overview')+'</h1>'));
    }
  }
  assert.deepEqual(errors,[]);
  await context.close();
  return {side,app,round,order,nav,metrics,info};
}

async function devTest(side,round,order) {
  const z=side==='zvelte',dir=resolve('.work',side,'counter'),src=dir+'/App.'+side;
  const original=readFileSync(src,'utf8');
  const port=z?4181:4182;
  const url='http://127.0.0.1:'+port+'/';
  const context=await browser.newContext(opts);
  const page=await context.newPage();
  let logs='',loads=0;
  page.on('load',()=>loads++);
  const start=performance.now();
  const child=spawn(resolve(z?'../target/release/zvelte':'node_modules/.bin/vite'),
    z?['dev']:['--host','127.0.0.1','--port',String(port),'--strictPort'],{cwd:dir,detached:true});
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
try {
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
} finally {
  await browser.close();
  server.close();
}
