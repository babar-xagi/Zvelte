// Run from benchmark/.work/four. Use file:// to verify the offline deliverable.
import {launch} from './launch.mjs';
import {pathToFileURL} from 'node:url';
import {resolve} from 'node:path';
import {mkdtemp,rm,readFile} from 'node:fs/promises';
import {tmpdir} from 'node:os';
import {createHash} from 'node:crypto';
import assert from 'node:assert/strict';

const tmp=await mkdtemp(tmpdir()+'/zvelte-qa-');
const browser=await launch();
try {
 const page=await browser.newPage({acceptDownloads:true});
 const errors=[];
 page.on('pageerror',e=>errors.push(e.message));
 page.on('request',r=>{if(/^https?:/.test(r.url()))errors.push(r.url())});
 await page.goto(pathToFileURL(resolve('../../zvelte-reflex-nextjs.html')).href);
 assert.deepEqual(errors,[]);
 const figures=await page.locator('figure').count();
 assert(figures>=42);
 assert.equal(await page.locator('#trend circle').count(),40);
 assert.equal(await page.locator('#ops tbody tr').count(),8);
 assert.equal(await page.locator('#score .scoreLine').count(),5);
 assert(await page.evaluate(()=>[...document.links].every(l=>!l.hash||document.querySelector(l.hash))));
 const measure=()=>page.locator('#steady').innerText();
 const p95=await measure();
 for(const which of ['P50','P99','P95']){
  await page.locator('#percentile').getByText(which).click();
  assert.equal(await measure()===p95,which==='P95');
 }
 const cards=()=>page.locator('#ui .grid').first().innerText();
 const median=await cards();
 await page.locator('#aggregate').getByText('P90').click();
 assert.notEqual(median,await cards());
 await page.locator('#aggregate').getByText('Median').click();
 assert.equal(median,await cards());
 await page.evaluate(()=>{document.querySelectorAll('details').forEach(n=>n.open=true);window.scrollTo(0,0)});
 for(const width of [1440,1280,1024,810,768,390,320]){
  await page.setViewportSize({width,height:900});
  const issues=await page.evaluate(()=>[...document.querySelectorAll('html,figure,.kpis,article,.grid,.pair,.bar,.heroGrid,#score,.panel')].filter(e=>e.scrollWidth>e.clientWidth+2).map(e=>e.tagName+e.className));
  assert.deepEqual(issues,[],String(width)+' overflow '+issues);
  if(process.env.SCREENSHOTS && [1280,390].includes(width)){
   await page.screenshot({path:resolve(process.env.SCREENSHOTS,'hero-'+width+'.png')});
   await page.locator('#db').evaluate(e=>e.scrollIntoView());
   await page.screenshot({path:resolve(process.env.SCREENSHOTS,'database-'+width+'.png')});
   await page.evaluate(()=>window.scrollTo(0,0));
  }
 }
 const files={};
 for(const name of ['csv','json','zip','timings']){
  const event=page.waitForEvent('download',{timeout:8000});
  await page.locator('[data-file="'+name+'"]').click();
  const download=await event;
  const path=resolve(tmp,download.suggestedFilename());
  await download.saveAs(path);
  files[name]=await readFile(path);
 }
 const data=JSON.parse(files.json);
 assert.equal(data.environment.binary,data.secure_build['../../../target/release/zvelte']);
 assert.equal(data.environment.zigBinary,data.secure_build['../../../zigsrc/zig-out/bin/zvelte']);
 assert.equal(await page.locator('#repeat').isVisible(),Boolean(data.first_database));
 if(data.first_database)assert.equal(await page.locator('#comparison tbody tr').count(),4);
 for(const s of 'zgrn'){
  assert.equal(data.database.soak[s].summary.total,38400);
  assert.equal(data.database.soak[s].summary.errors,0);
  assert(data.database.soak[s].db.ok);
 }
 const hash=b=>createHash('sha256').update(b).digest('hex');
 assert.equal(hash(files.zip),data.source_zip_sha256);
 assert.equal(hash(files.timings),data.timings_zip_sha256);
 const rows=files.csv.toString().trim().split('\n').length-1;
 assert.equal(rows,Object.values(data.metrics).reduce((n,x)=>n+Object.keys(x).length,0));
 assert.deepEqual(errors,[]);
 console.log({figures,rows,downloads:4,viewports:7,errors});
} finally {
 await browser.close();
 await rm(tmp,{recursive:true,force:true});
}
