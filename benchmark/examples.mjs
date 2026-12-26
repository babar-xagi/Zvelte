// Smoke-test application output independently of timed runs.
import {launch} from './chromium.mjs';
import {cpSync,readdirSync,readFileSync,mkdtempSync,rmSync,writeFileSync} from 'node:fs';
import {resolve,basename} from 'node:path';
import {execFileSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import assert from 'node:assert/strict';
const dir=mkdtempSync(tmpdir()+'/zvelte-check-');
const browser=await launch();
const records=[];
try{
  const examples=readdirSync('../examples').filter(n=>/^\d\d-/.test(n)).sort();
  assert(examples.includes('11-orders-api'));
  for(const example of examples){
    {
      const exe=process.env.ZVELTE_BIN || '../target/release/zvelte';
      const side=resolve(exe).split('/').includes('zigsrc') ? 'Zig' : 'Rust';
      const cwd=resolve(dir,side,example);
      cpSync('../examples/'+example,cwd,{recursive:true,filter:p=>!['.zvelte','dist','.local'].includes(basename(p))&&!/\.sqlite|\.pem$/.test(p)});
      execFileSync(resolve(exe),['build'],{cwd,stdio:'pipe'});
      const page=await browser.newPage({reducedMotion:'reduce'});
      const errors=[];
      page.on('pageerror',e=>errors.push(e.message));
      await page.route('**/*',async r=>{
        const u=new URL(r.request().url());
        if(u.host!=='local.test')return r.abort();
        const path=u.pathname==='/'?'index.html':basename(u.pathname);
        if(!/^(index\.html|app[.\w]+)$/.test(path))return r.fulfill({status:404,body:''});
        return r.fulfill({body:readFileSync(cwd+'/dist/'+path),contentType:path.endsWith('.html')?'text/html':path.endsWith('.js')?'text/javascript':'application/wasm'});
      });
      await page.goto('http://local.test/');
      await page.waitForTimeout(150);
      const text=()=>page.locator('body').innerText();
      const initial=(await text()).replace(/\s+/g,' ').trim();
      const id=Number(example.slice(0,2));
      if(id===12){
        assert.equal(initial,'click me');
        const button=page.getByRole('button',{name:'click me'});
        assert.equal(await button.evaluate(el=>getComputedStyle(el).fontSize),'32px');
        const dialogs=[],requests=[];
        page.on('request',req=>requests.push(req.url()));
        page.on('dialog',async dialog=>{
          dialogs.push([dialog.type(),dialog.message()]);
          await dialog.dismiss();
        });
        await button.click();
        assert.deepEqual(dialogs,[['alert','Welcome to Svelte!']]);
        assert.deepEqual(requests,[]);
      }else assert(initial.length>30);
      if(id===1){await page.locator('.btn-primary').click();assert.equal(await page.locator('.value').innerText(),'1')}
      if(id===2){await page.locator('.input-task').fill('Check browser');await page.locator('.btn-add').click();assert((await text()).includes('Check browser'))}
      if(id===7){await page.getByText('Parent +5',{exact:true}).click();assert((await text()).includes('totalCount=8'))}
      if(id===8){assert.equal(await page.evaluate(()=>window.fib_wasm(10)),55)}
      if(id===9){await page.getByText('Rust Core',{exact:true}).click();assert((await text()).includes('Article: rust-core'))}
      if(id===10){assert.equal(await page.evaluate(()=>window.to_uppercase_wasm('abc')),'ABC')}
      if(id===11)assert.match(initial,/Order ledger/);
      assert.deepEqual(errors,[],example+' '+side);
      records.push({example,side,initial,errors});
      console.log(example,side,initial.length);
      await page.close();
    }
  }
  assert.equal(records.length,examples.length);
  console.log('Verified',records.length,'examples in Chromium');
}finally{
 await browser.close();
 rmSync(dir,{recursive:true,force:true});
}
