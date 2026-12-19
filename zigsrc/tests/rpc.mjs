// Exercise the standalone RPC bridge, including failures after delivery.
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {runInNewContext} from 'node:vm';
const bridge=readFileSync(new URL('../src/compiler/rpc.js',import.meta.url),'utf8');
function client(WebSocket) {
  const calls=[];
  const window={location:{host:'example.test',protocol:'https:'}};
  async function fetch(url) {
    calls.push(url);
    return {json:async()=>({result:42}),text:async()=>'data: {"chunk":"42"}\n\n'};
  }
  runInNewContext(bridge,{window,WebSocket,fetch,console});
  return {window,calls};
}
{
  const {window,calls}=client(undefined);
  assert.equal(await window.__zvelte_ws_rpc('total',[]),42);
  assert.equal(await window.__zvelte_ws_stream('total',[]),'42');
  assert.deepEqual(calls,['/api/rpc','/api/rpc/stream']);
}
for(const failure of ['server','close','send']) {
  let sends=0;
  class Socket {
    constructor(url) {
      assert.equal(url,'wss://example.test/api/ws');
      queueMicrotask(()=>this.onopen());
    }
    send(payload) {
      sends++;
      const {id}=JSON.parse(payload);
      if(failure==='send')throw new Error('send failed');
      if(failure==='close')return this.onclose();
      this.onmessage({data:JSON.stringify({id,error:'Unknown method'})});
    }
  }
  const {window,calls}=client(Socket);
  for (const fn of [window.__zvelte_ws_rpc,window.__zvelte_ws_stream]) {
    await assert.rejects(fn('write',[]),/send failed|WebSocket closed|Unknown method/);
  }
  assert.equal(sends,2);
  assert.deepEqual(calls,[],'an RPC sent on the socket must never be replayed');
}
