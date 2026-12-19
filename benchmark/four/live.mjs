import {launch} from './launch.mjs';
import {spawn} from 'node:child_process';
import {resolve} from 'node:path';
import {once} from 'node:events';
import assert from 'node:assert/strict';
const zig=process.argv[2]==='g';
const server=spawn(resolve(zig?'../../../zigsrc/zig-out/bin/zvelte':'../../../target/release/zvelte'),['start','--port','4711','--workers','4','--allow','total'],{cwd:zig?'zig':'zvelte',stdio:['ignore','pipe','inherit']});
const exit=once(server,'exit');
try{
 const boot=await Promise.race([once(server.stdout,'data'),exit]);
 console.log(boot[0].toString());
 const b=await launch();
 try{
 const page=await b.newPage();
 const errors=[]; page.on('pageerror',e=>errors.push(e.message));
 let rpc=0;
 page.on('request',req=>{if(req.url().includes('api/rpc'))rpc++});
 await page.goto('http://127.0.0.1:4711/');
 await page.click('#make'); assert.equal(await page.locator('.entry').count(),1000);
 const answers=await page.evaluate(async()=>{
 const results=[await window.__zvelte_rpc('total',[[2,3]]),await window.__zvelte_rpc_stream('total',[[4,5]]),await window.__zvelte_ws_rpc('total',[[6,7]]),await window.__zvelte_ws_stream('total',[[8,9]])];
 try{await window.__zvelte_ws_rpc('hidden',[])}catch(e){results.push(e.message)}
 return results;
 });
 console.log(answers,errors,rpc);assert.deepEqual(answers,[5,'9',13,'17','Unknown method']);assert.equal(rpc,2);assert.deepEqual(errors,[]);
 }finally{await b.close()}
}finally{server.kill();await exit}
