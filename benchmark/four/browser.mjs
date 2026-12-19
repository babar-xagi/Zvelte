import {launch} from './launch.mjs';
import {createServer} from 'node:http';
import {readFileSync,writeFileSync,statSync,existsSync} from 'node:fs';
import {resolve,extname} from 'node:path';
import {gzipSync} from 'node:zlib';
import {createHash} from 'node:crypto';
import {setTimeout as pause} from 'node:timers/promises';
import assert from 'node:assert/strict';
const roots={g:'zig/dist',z:'zvelte/dist',r:'reflexdemo/.web/build/client',n:'nextdemo/out',m:'memo-out'};
const types={'.html':'text/html','.js':'text/javascript','.mjs':'text/javascript','.css':'text/css','.json':'application/json','.woff2':'font/woff2','.svg':'image/svg+xml','.png':'image/png','.ico':'image/x-icon','.txt':'text/plain','.data':'application/octet-stream'};
const samples=Number(process.argv[3]||0),ids=process.argv[2]||'zgrn';
const cache=new Map(),results=[];
let side='z',files=[],missing=[];
const server=createServer((req,res)=>{
 const url=new URL(req.url,'http://localhost');
 const rel=decodeURIComponent(url.pathname).slice(1)||'index.html';
 const dir=resolve(roots[side]),path=resolve(dir,rel);
 if(!path.startsWith(dir+'/')||!types[extname(path)]||!existsSync(path)||!statSync(path).isFile()){
   if(rel==='favicon.ico'){res.writeHead(204);res.end();return}
   missing.push(rel);res.writeHead(404);res.end('missing');return;
 }
 if(!cache.has(path)){
   const data=readFileSync(path),gz=gzipSync(data,{level:9});
   cache.set(path,{gz,raw:data.length,sha256:createHash('sha256').update(data).digest('hex')});
 }
 const {gz,raw,sha256}=cache.get(path);
 files.push({rel,raw,bytes:gz.length,sha256});
 res.writeHead(200,{'Content-Type':types[extname(path)],'Cache-Control':'public, max-age=600',
  'Content-Length':gz.length,'Content-Encoding':'gzip','Cross-Origin-Opener-Policy':'same-origin',
  'Cross-Origin-Embedder-Policy':'require-corp'});res.end(gz)
});
await new Promise(r=>server.listen(4714,'127.0.0.1',r));
const base='http://127.0.0.1:'+server.address().port;
async function exercise(){
 const q=s=>document.querySelector(s),all=()=>Array.from(document.querySelectorAll('#list .entry'));
 function ok(b,label){if(!b)throw Error(label)}
 ok(crossOriginIsolated,'crossOriginIsolated');
 const list=q('#list'),out=q('#value'),btn=q('#inc');
 const now=()=>performance.now();
 // Gain the same DOM completion point for React and synchronous DOM updates.
 async function action(id,root,ready){
  const target=q('#'+id);
  void document.body.offsetHeight;
  return new Promise((resolve,reject)=>{
    const timer=setTimeout(()=>{obs.disconnect();reject(Error(id+' DOM timeout '+root.innerText.slice(0,70)))},4000);
    const obs=new MutationObserver(()=>{
      if(!ready())return;
      void document.body.offsetHeight;
      const dt=now()-start;
      obs.disconnect();clearTimeout(timer);resolve(dt);
    });
    obs.observe(root,{childList:true,subtree:true,characterData:true});
    const start=now();
    target.click();
  })
 }
 let count=+out.textContent;
 const inc=()=>{count++;return action('inc',out,()=>out.textContent===String(count))};
 const series={counter:[],create:[],reverse:[],append:[],other:[],clear:[]};
 const keep={other:[],reverse:[],append:[]};
 const verify=(size,rev=false,extra=false)=>{
   const nodes=all();ok(nodes.length===size,'list count '+nodes.length);
   nodes.forEach((el,i)=>{
    const num=rev&&(!extra||i<1000)?999-i:i;
    ok(el.textContent.trim()==='Row '+num,'content '+i+' '+el.textContent);
   });
   return nodes;
 };
 const cycle=async(sample)=>{
   const save=(key,t)=>{if(sample)series[key].push(t)};
   save('create',await action('make',list,()=>list.querySelectorAll('.entry').length===1000));
   const first=verify(1000);
   save('other',await inc());
   const other=verify(1000);
   keep.other.push(other.filter((n,i)=>n===first[i]).length);
   save('reverse',await action('reverse',list,()=>list.querySelector('.entry')?.textContent.trim()==='Row 999'));
   const reverse=verify(1000,true);
   keep.reverse.push(reverse.filter((n,i)=>n===other[999-i]).length);
   save('append',await action('append',list,()=>list.querySelectorAll('.entry').length===1001));
   const appended=verify(1001,true,true);
   keep.append.push(reverse.filter((n,i)=>n===appended[i]).length);
   save('clear',await action('clear',list,()=>!list.querySelector('.entry')));
   verify(0)
 };
 ok(count===0,'initial count');
 const firstClick=await inc();
 for(let i=0;i<10;i++)await inc();
 for(let i=0;i<50;i++)series.counter.push(await inc());
 await cycle(false);
 for(let i=0;i<5;i++)await cycle(true);
 ok(count===67,'count after cycles');
 return {series,firstClick,keep,retained:btn===window.firstButton,count};
}
const browser=await launch();
try{
 for(let round=-1;round<samples;round++){
  for(let j=0;j<ids.length;j++){
   side=ids[(j+round+ids.length)%ids.length];
   const context=await browser.newContext({viewport:{width:1280,height:800},reducedMotion:'reduce',serviceWorkers:'block'});
   files=[];missing=[];
   const page=await context.newPage(),errors=[],external=[];
   let sessions=0,wsCount=0, sends=0, replies=0;
   page.on('websocket',ws=>{
    wsCount++;
    ws.on('framesent',()=>sends++);
    ws.on('framereceived',()=>replies++);
    ws.on('socketerror',e=>errors.push(String(e)));
   });
   page.on('pageerror',e=>errors.push(e.message));
   page.on('request',q=>{if(side==='r'&&q.url()==='http://127.0.0.1:4712/_reflex/session'){sessions++;return}if(!q.url().startsWith(base)&&!q.url().startsWith('data:'))external.push(q.url())});
   page.on('console',m=>{if(m.type()==='error')errors.push(m.text().slice(0,200))});
   await page.addInitScript(()=>{
     const observer=new MutationObserver(()=>{
      const btn=document.getElementById('inc');
      if(btn){window.firstButton=btn;window.marker=performance.now();observer.disconnect()}
     });observer.observe(document,{childList:true,subtree:true});
   });
   await page.goto(base+'/',{waitUntil:'load',timeout:15000});
   await page.waitForSelector('#inc',{timeout:5000});
   await pause(500);
   const nav=await page.evaluate(()=>{
     const n=performance.getEntriesByType('navigation')[0];
     return {fcp:performance.getEntriesByName('first-contentful-paint')[0]?.startTime,marker:window.marker,
     load:n.loadEventEnd,htmlButton:document.getElementById('inc')===window.firstButton};
   });
   if(errors.length||missing.length||external.length)console.log({errors,missing,external});
   assert.ok(nav.fcp>0);assert.deepEqual(errors,[]);assert.deepEqual(missing,[]);assert.deepEqual(external,[]);
   const cdp=await context.newCDPSession(page);
   async function heap(){await cdp.send('HeapProfiler.collectGarbage');return (await cdp.send('Runtime.getHeapUsage')).usedSize/1048576}
   const initial=await heap();
   const n0=files.length, preSends=sends, preReplies=replies;
   const perf=await page.evaluate(exercise);
   const empty=await heap();
   await page.evaluate(()=>document.getElementById('make').click());
   await page.waitForFunction(()=>document.querySelectorAll('#list .entry').length===1000,null,{timeout:3000});
   const full=await heap();
   const geometry=await page.locator('.entry').first().evaluate(e=>[e.getBoundingClientRect().height,getComputedStyle(e).font]);
   assert.deepEqual(errors,[]);assert.deepEqual(external,[]);assert.deepEqual(missing,[]);
   const rec={side,round,nav,perf,sessions,wsCount,preSends,preReplies,extraSends:sends-preSends,extraReplies:replies-preReplies,initial,empty,full,delta:full-empty,geometry,files,requests:files.length,onlineExtra:files.length-n0,browser:browser.version()};
   console.log(side,round,'FCP',nav.fcp.toFixed(2),'KiB',Math.round(files.reduce((x,v)=>x+v.bytes,0)/1024),'reused',perf.keep.reverse.at(-1),'moreRequests',rec.onlineExtra,'height',geometry[0]);
   if(samples===0)writeFileSync('smoke-'+side+'.json',JSON.stringify(rec,null,1));
   if(round>=0)results.push(rec);
   await context.close();
  }
  if(round>=0)writeFileSync(process.argv[4]||'browser.json',JSON.stringify(results,null,1));
 }
}finally{await browser.close();server.close()}
