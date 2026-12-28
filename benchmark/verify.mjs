import { launch } from './chromium.mjs';
import {mkdirSync,readFileSync,existsSync} from 'node:fs';
import {resolve} from 'node:path';
import {pathToFileURL,fileURLToPath} from 'node:url';
import assert from 'node:assert/strict';
mkdirSync('.work',{recursive:true});
const browser=await launch();
try{
  const page=await browser.newPage();
  const errors=[];
  page.on('pageerror',e=>errors.push(String(e)));
  await page.goto(pathToFileURL(resolve('index.html')).href);
  for(const a of await page.locator('a').evaluateAll(as=>as.map(a=>a.href))){
    if(a.startsWith('file:')) assert(existsSync(fileURLToPath(a)),a);
    if(new URL(a).hash) assert.equal(await page.locator(new URL(a).hash).count(),1);
  }
  assert.equal(await page.locator('#script-hmr figure').count(),2);
  const scriptRows=await page.locator('#script-hmr tbody tr').allTextContents();
  assert.equal(scriptRows.length,4);
  assert(scriptRows[0].includes('PyPI 0.7.0') && scriptRows[2].includes('Current source'));
  for(const w of [1440,1024,768,390,320]){
    await page.setViewportSize({width:w,height:980});
    for(const mode of ['median','spread']){
      await page.locator('#'+mode).click();
      assert.equal(await page.locator('#'+mode).getAttribute('aria-pressed'),'true');
      const overflow=await page.evaluate(()=>[...document.querySelectorAll('body,figure,header,.entry,.hero,article,.tools')].filter(el=>el.scrollWidth>el.clientWidth+1).map(el=>el.outerHTML.slice(0,80)));
      assert.deepEqual(overflow,[],w+'px '+mode);
      if([1440,390].includes(w)) await page.screenshot({path:'.work/check-'+w+mode+'.png'});
    }
  }
  const [download]=await Promise.all([page.waitForEvent('download'),page.locator('#download').click()]);
  assert.equal(readFileSync(await download.path(),'utf8'),readFileSync('data/summary.csv','utf8'));
  console.log('Verified CSV, local links and',await page.locator('figure').count(),'figures');
  assert.deepEqual(errors,[]);
} finally {await browser.close()}
