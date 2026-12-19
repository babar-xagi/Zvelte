import { readFileSync } from 'node:fs';
import { compile } from 'svelte/compiler';
const source = readFileSync(process.argv[2], 'utf8');
let total = 0;
for(let batch=0;batch<40;batch++) {
  const start = performance.now();
  for(let i=0;i<10;i++) {
    const out = compile(source, {filename:'App.svelte',generate:'client',dev:false});
    total += out.js.code.length + (out.css?.code.length || 0);
  }
  if(batch>=10) console.log((performance.now()-start)/10);
}
if (!total) throw Error('empty output');
