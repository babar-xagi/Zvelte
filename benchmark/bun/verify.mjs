// From benchmark/ run node bun/verify.mjs
import {launch} from '../chromium.mjs';
import assert from 'node:assert/strict';
import {existsSync,readFileSync} from 'node:fs';
import {fileURLToPath} from 'node:url';
const pair=process.argv.includes('--zig-only');
const folder=pair?'zig-vs-svelte/':'';
const browser=await launch();
try{
 const page=await browser.newPage();
 const errors=[];
 page.on('pageerror',e=>errors.push(String(e)));
 page.on('request',r=>assert(r.url().startsWith('file:')));
 await page.goto(new URL('./'+folder+'index.html',import.meta.url).href);
 const figures=await page.locator('figure').count();
 assert.equal(figures,75);
 assert.equal(await page.locator('figure .row').count(),(pair?2:3)*figures);
 for(const link of await page.locator('a').evaluateAll(items=>items.map(a=>a.href))){
   const u=new URL(link);
   if(u.hash)assert.equal(await page.locator(u.hash).count(),1);
   else assert(existsSync(fileURLToPath(u)),link);
 }
 for(const width of [1440,1024,768,390,320]){
   await page.setViewportSize({width,height:940});
   for(const mode of ['median','spread']){
     await page.click('#'+mode);
     assert.equal(await page.getAttribute('#'+mode,'aria-pressed'),'true');
     const overflow=await page.evaluate(()=>Array.from(document.querySelectorAll('body,figure,.row,article,header,.tools')).filter(el=>el.scrollWidth>el.clientWidth+1).map(el=>el.outerHTML.slice(0,90)));
     assert.deepEqual(overflow,[],width+' '+mode+' '+JSON.stringify(overflow.slice(0,2)));
     if(width===1440||width===390)await page.screenshot({path:'.work/bun-'+(pair?'zig-':'')+width+mode+'.png'});
   }
 }
 const [download]=await Promise.all([page.waitForEvent('download'),page.click('#download')]);
 assert.equal(readFileSync(await download.path(),'utf8'),readFileSync('bun/'+folder+'data/summary.csv','utf8'));
 if(pair){
   assert.equal(await page.locator('figure .reading').count(),figures);
   assert.equal(await page.locator('figure .zig').count(),figures);
   assert.equal(await page.locator('figure .svelte').count(),figures);
   assert(!(await page.locator('body').innerText()).includes('Rust'));
   assert.equal(readFileSync('bun/'+folder+'data/summary.csv','utf8').trim().split('\n').length,151);
 }else{
 await page.goto(new URL('./zig-builds.html',import.meta.url).href);
 const data=JSON.parse(readFileSync('bun/data/zig-builds.json','utf8'));
 assert.equal(await page.locator('article').count(),2*Object.keys(data.samples).length);
 for(const link of await page.locator('a').evaluateAll(items=>items.map(a=>a.href))){
   assert(existsSync(fileURLToPath(link)),link);
 }
 for(const width of [1440,768,390,320]){
   await page.setViewportSize({width,height:940});
   assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));
   assert.equal(await page.locator('.bar b').evaluateAll(bars=>bars.filter(b=>b.offsetWidth>0).length),28);
 }
 }
 assert.deepEqual(errors,[]);
 console.log('Verified',figures,'charts, viewport widths, ranges, links and CSV.');
}finally{await browser.close()}
