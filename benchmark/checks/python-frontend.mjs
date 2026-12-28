// Run from benchmark with ZVELTE_BIN pointing at the Rust CLI.
import assert from 'node:assert/strict';
import {mkdtempSync,writeFileSync,readFileSync,existsSync,rmSync} from 'node:fs';
import {gzipSync} from 'node:zlib';
import {tmpdir} from 'node:os';
import {resolve} from 'node:path';
import {execFileSync,spawn} from 'node:child_process';
import {once} from 'node:events';
import {pathToFileURL} from 'node:url';
import {launch} from '../chromium.mjs';

const exe=resolve(process.env.ZVELTE_BIN || '../target/release/zvelte');
const dir=mkdtempSync(tmpdir()+'/zvelte-python-');
const browser=await launch();
const app=readFileSync('../examples/python-frontend/app.zvelte','utf8');
const problems=[];
async function pageFor(url){
  const p=await browser.newPage();
  p.setDefaultTimeout(3500);
  p.on('pageerror',e=>problems.push(e.message));
  await p.goto(url);
  return p;
}
async function build(source,ssr,minify){
  writeFileSync(dir+'/app.zvelte',source);
  writeFileSync(dir+'/app.toml','[project]\nname="frontend"\n[build]\nssr='+ssr+'\nminify='+minify+'\nsource_maps=false\n');
  execFileSync(exe,['build'],{cwd:dir});
  assert(!existsSync(dir+'/dist/worker.py'));
  assert(!readFileSync(dir+'/dist/app.js','utf8').includes('/api/rpc'));
  return pageFor(pathToFileURL(dir+'/dist/index.html').href);
}
const counter=`<script lang="py">
    Badge = component("./Badge.zvelte")
    count: int = 0
    doubled = derived(count * 2)
    message = ""
    ready = False

    @on_mount
    def mount():
        ready = True

    def increment(step=1):
        count += step

    def reset():
        count = 0

    def calculate(event):
        total = 0
        for i in range(5):
            if i == 2:
                continue
            total += i
        title = event.target.textContent.lower()
        message = f"{title}: {total} / {count}"

    async def later():
        response = await fetch("data:text/plain,done")
        message = await response.text()
</script>
<button id="inc" onclick={increment}>+</button>
<button id="plus" onclick={increment(4)}>More</button>
<button id="reset" onclick={reset}>Reset</button>
<button id="calc" onclick={calculate}>Compute</button>
<button id="later" onclick={later}>Load</button>
{#if ready}<Badge value={doubled}/>{/if}
<output>{message}</output>`;
try {
  const simple=await build(`<script lang="py">
    count = 0
    def increment():
        count += 1
</script>
<button onclick={increment}>{count}</button>`,false,true);
  const bundle=readFileSync(dir+'/dist/app.js');
  assert(!bundle.includes('__py_'));
  const requests=[];
  simple.on('request',r=>requests.push(r.url()));
  const result=await simple.evaluate(()=>{
    const button=document.querySelector('button');
    const text=button.firstChild;
    for(let i=0;i<1000;i++)button.click();
    return [button.textContent,button.firstChild===text];
  });
  assert.deepEqual(result,['1000',true]);
  assert.deepEqual(requests,[]);
  await simple.close();
  console.log('Counter passed 1000 clicks, reused text node, zero requests', {bytes:bundle.length,gzip:gzipSync(bundle).length});
  writeFileSync(dir+'/Badge.zvelte','<script lang="py">value = prop(0)</script><strong>{value}</strong>');
  for(const ssr of [false,true])for(const minify of [false,true]){
    const p=await build(app,ssr,minify);
    if(ssr)assert.match(readFileSync(dir+'/dist/index.html','utf8'),/1 remaining \/ 1 total/);
    const stats=()=>p.locator('p').innerText();
    assert.equal(await stats(),'1 remaining / 1 total');
    const input=p.getByRole('textbox');
    await input.fill('  ');
    await input.press('Enter');
    assert.equal(await stats(),'1 remaining / 1 total');
    await input.fill('  Test the compiler  ');
    await input.press('Enter');
    assert.equal(await input.inputValue(),'');
    assert.equal(await stats(),'2 remaining / 2 total');
    await p.getByText('Finish',{exact:true}).last().click();
    assert.equal(await stats(),'1 remaining / 2 total');
    const first=await p.getByText('Try Zvelte',{exact:true}).elementHandle();
    await p.getByText('Reverse order').click();
    assert(await first.evaluate(el=>el.isConnected));
    assert.equal(await p.locator('main div span').first().innerText(),'Test the compiler');
    await p.getByText('Remove',{exact:true}).first().click();
    assert.equal(await stats(),'1 remaining / 1 total');
    assert.deepEqual(problems,[]);
    await p.close();

    const q=await build(counter,ssr,minify);
    await q.click('#inc');
    await q.click('#plus');
    assert.equal(await q.locator('strong').innerText(),'10');
    await q.click('#calc');
    assert.equal(await q.locator('output').innerText(),'compute: 8 / 5');
    await q.click('#reset');
    assert.equal(await q.locator('strong').innerText(),'0');
    await q.click('#later');
    await q.waitForFunction(()=>document.querySelector('output').textContent==='done');
    assert.deepEqual(problems,[]);
    await q.close();
    console.log('Passed offline Python forms, keyed rows, component, state and async handler',{ssr,minify});
  }
  const extras=await build(`<script lang="py">
    import json
    values = []
    status = ""
    changed = False
    def add():
        values += [1, 2, 3, 4]
        total = sum(map(lambda x: x * x, values))
        status = f"{total}: {values[-1]}"
    def clear():
        values.clear()
        try:
            json.loads("not JSON")
        except Exception:
            status = "caught"
        finally:
            changed = True
    def tick():
        status = "done"
    def later():
        setTimeout(tick, 10)
</script>
<button id="push" onclick={add}>Add</button>
<button id="clear" onclick={clear}>Clear</button>
<button id="delay" onclick={later}>Timer</button>
<button id="inline" onclick={changed = not changed}>Toggle</button>
{#if values}<b>Populated</b>{/if}
{#if changed}<i>Changed</i>{/if}
<output>{status}</output>`,true,true);
  assert.equal(await extras.locator('b').count(),0);
  await extras.click('#push');
  assert.equal(await extras.locator('b').count(),1);
  assert.equal(await extras.locator('output').innerText(),'30: 4');
  await extras.click('#clear');
  assert.equal(await extras.locator('b').count(),0);
  assert.equal(await extras.locator('i').count(),1);
  assert.equal(await extras.locator('output').innerText(),'caught');
  await extras.click('#inline');
  assert.equal(await extras.locator('i').count(),0);
  await extras.click('#delay');
  await extras.waitForFunction(()=>document.querySelector('output').textContent==='done');
  assert.deepEqual(problems,[]);
  await extras.close();
  console.log('Passed lambda, list updates, errors, inline handlers and timers');
  writeFileSync(dir+'/app.zvelte',`<script lang="py">
    result = ""
    async def compute():
        result = await square(9)
</script>
<script context="server">
    def square(n):
        return n * n
</script>
<button onclick={compute}>Calculate</button><output>{result}</output>`);
  const server=spawn(exe,['dev'],{cwd:dir,stdio:['ignore','pipe','inherit']});
  try {
    const url=await new Promise((resolve,reject)=>{
      const t=setTimeout(()=>reject(Error('dev timeout')),8000);
      server.stdout.on('data',b=>{
        const match=b.toString().match(/http:\/\/127\.0\.0\.1:\d+\//);
        if(match){clearTimeout(t);resolve(match[0]);}
      });
    });
    const page=await pageFor(url);
    const calls=[];
    page.on('request',req=>{if(req.url().endsWith('/api/rpc'))calls.push(req.postDataJSON().method)});
    await page.click('button');
    await page.waitForFunction(()=>document.querySelector('output').innerText==='81');
    assert.deepEqual(calls,['square']);
    assert.deepEqual(problems,[]);
    console.log('Passed live Python client → Python server RPC');
    await page.close();
  }finally{if(server.exitCode===null){const exit=once(server,'exit');server.kill();await exit;}}
}finally{
  await browser.close();
  rmSync(dir,{recursive:true,force:true});
}
