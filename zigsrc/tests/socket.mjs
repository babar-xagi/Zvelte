import assert from 'node:assert/strict';
const url=process.argv[2];
const w=new WebSocket(url.replace('http:','ws:')+'/api/ws');
const timeout=setTimeout(()=>{throw Error('WebSocket timeout')},5000);
let chunks=0, gotMeta=false;
w.onopen=()=>{
  w.send(JSON.stringify({id:1,method:'get_post_meta',params:['rust-core']}));
  w.send(JSON.stringify({id:2,method:'stream_ws_updates',params:['x'.repeat(512)],stream:true}));
};
w.onmessage=async evt=>{
  const msg=JSON.parse(evt.data);
  if(msg.id===1)gotMeta=msg.result.includes('Rust Compiler');
  else if(msg.chunk)chunks++;
  else{
    assert.equal(msg.done,true);
    assert.equal(chunks,4);
    assert(gotMeta);
    assert((await fetch(url+'/__zvelte_version')).ok);
    clearTimeout(timeout);
    w.close();
  }
};
w.onerror=()=>{throw Error('WebSocket failed')};
