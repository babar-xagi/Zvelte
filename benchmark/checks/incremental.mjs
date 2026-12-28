// Untimed dev-cache probe using the archived tree sources, outside benchmark loops.
import assert from 'node:assert/strict';
import {mkdtempSync,writeFileSync,readFileSync,statSync,rmSync,readdirSync} from 'node:fs';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {spawn} from 'node:child_process';
import {once} from 'node:events';
import {setTimeout as pause} from 'node:timers/promises';
import {launch} from '../chromium.mjs';

const exe=resolve(process.env.ZVELTE_BIN || '../target/release/zvelte');
const src=JSON.parse(readFileSync('data/fixtures.json'));
const dir=mkdtempSync(tmpdir()+'/zvelte-cache-');
for(const [path,code] of Object.entries(src)) {
  if(path.startsWith('zvelte/tree/')) writeFileSync(dir+'/'+path.slice('zvelte/tree/'.length),code);
}
const browser=await launch();
const server=spawn(exe,['dev'],{cwd:dir});
const closed=once(server,'close');
let logs='';
for(const stream of [server.stdout,server.stderr]) stream.on('data',b=>logs+=b);
try {
  const page=await browser.newPage();
  page.setDefaultTimeout(5000);
  const errors=[];
  page.on('pageerror', e=>errors.push(e.message));
  for(let i=0;i<200&&!logs.includes('http://');i++) await pause(25);
  const url=logs.match(/http:\/\/127\.0\.0\.1:\d+\//)?.[0];
  assert(url,logs);
  await page.goto(url);
  const folder=dir+'/.zvelte/dev/';
  const stamp=()=>Object.fromEntries(readdirSync(folder).map(name=>[name,statSync(folder+name,{bigint:true}).mtimeNs]));
  const initial=stamp();
  await page.click('#inc');
  assert.equal(await page.locator('article').count(),50);
  await page.evaluate(()=>window.refs=[...document.querySelectorAll('article')]);
  const name='Tile17.zvelte';
  const edit=value=>writeFileSync(dir+'/'+name,value);
  const original=src['zvelte/tree/'+name];
  edit(original.replace('Tile 17','Edited'));
  await page.waitForFunction(()=>document.querySelectorAll('article')[17]?.textContent==='Edited = 18');
  assert.match(logs,/reused 50\/51 parses, hot patch/);
  assert.deepEqual(stamp(),initial);
  assert(await page.evaluate(()=>[...document.querySelectorAll('article')].every((n,i)=>n===window.refs[i])));
  await page.click('#inc');
  assert.equal(await page.locator('article').nth(17).textContent(),'Edited = 19');
  // An invalid edit should leave the last good page and cache usable.
  edit('<script lang="py" context="client">def bad(:</script>');
  for(let i=0;i<100&&!logs.includes('compile error');i++) await pause(25);
  assert.match(logs,/compile error/);
  assert.deepEqual(stamp(),initial);
  edit(original);
  await page.waitForFunction(()=>document.querySelectorAll('article')[17]?.textContent==='Tile 17 = 19');
  assert.deepEqual(stamp(),initial);
  await page.reload();
  assert.equal(await page.locator('article').nth(17).textContent(),'Tile 17 = 17');
  assert.deepEqual(errors,[]);
  console.log('Passed one changed child, 50 cached parses, no artifact rewrites, 50 retained nodes and recovery from a parse error');
} catch(e) { console.error(logs); throw e; }
finally {
  await browser.close();
  server.kill();
  await closed;
  rmSync(dir,{recursive:true,force:true});
}
