// One specification for both sides. All generated files are disposable under .work/.
import { mkdirSync, writeFileSync } from 'node:fs';
import { dirname } from 'node:path';
const put = (file, body) => {
  mkdirSync(dirname(file), {recursive:true});
  writeFileSync(file, body + '\n');
};
const repeat = (n, f) => Array.from({length:n}, (_,i) => f(i)).join('\n');
const routes = ['Overview','Catalog','Reports','Settings'];
for (const side of ['zvelte','svelte']) {
  const z = side === 'zvelte';
  const decl = (key, val) => 'let '+key+' = '+(z ? val : (val==='[]'?'$state.raw':'$state')+'('+val+')')+';';
  const inc = decl('count','0')+'\nfunction increment() { count += 1; }';
  const button = (id, fn, label) => `<button id="${id}" ${z?'click':'onclick'}={${fn}}>${label}</button>`;
  const counter = button('inc','increment','Increment')+'<output id="value">{count}</output>';
  const page = (script, body, css='') => `<script>\n${script}\n</script>\n<main>${body}</main>`+(css?'\n<style>\n'+css+'\n</style>':'');
  const rows = `${decl('items','[]')}
${inc}
function make() { items = Array.from({length: 1000}, (_, i) => i); }
function many() { items = Array.from({length: 5000}, (_, i) => i); }
function reverse() { items = items.slice().reverse(); }
function append() { items = items.concat(items.length); }
function clear() { items = []; }`;
  const list = counter+['make','many','reverse','append','clear'].map(i=>button(i,i,i)).join('')+
    '<ol>{#each items as item (item)}<li data-id={item}>Row {item}</li>{/each}</ol>';
  const tiles = repeat(50,i=>`import Tile${i} from './Tile${i}.${side}';`);
  const pages = routes.map((name,i)=>({name,path:i?'/'+name.toLowerCase()+'/':'/'}));
  const nav = '<nav>'+pages.map(p=>z?`<Link to="${p.path}">${p.name}</Link>`:`<a href="${p.path}">${p.name}</a>`).join(' ')+'</nav>';
  const apps = {
    counter: page(inc,'<h1>Counter A</h1>'+counter),
    list: page(rows,list),
    grid: page(inc+'\n'+decl('other','0')+'\nfunction bump() { other += 1; }',
      counter+button('other','bump','Other')+'<output id="extra">{other}</output>'+
      '<section>'+repeat(300,i=>`<span>{count + ${i}}</span>`)+'</section>',
      'section {display:grid;grid-template-columns:repeat(10,1fr)}\nspan {padding:2px}'),
    tree: page(tiles+'\n'+inc,counter+repeat(50,i=>`<Tile${i} value={count} />`)),
    routes: page(inc,nav+'<Router>'+pages.map(p=>`<Route path="${p.path}"><h1>${p.name}</h1>${counter}</Route>`).join('')+'</Router>')
  };
  for (const [name,source] of Object.entries(apps)) {
    const dir = '.work/'+side+'/'+name+'/';
    const kit = name==='routes';
    if(z) {
      put(dir+'app.toml',`[project]
name = "Benchmark"
entry = "App.zvelte"
[dev]
host = "127.0.0.1"
port = 4181
[build]
minify = true
source_maps = false
asset_hashing = true` + (kit?'\nssr = true\n[routing]\nprerender = '+JSON.stringify(pages.map(p=>p.path)):''));
    } else if(kit) {
      put(dir+'vite.config.js', "import {sveltekit} from '@sveltejs/kit/vite';\nimport adapter from '@sveltejs/adapter-static';\nexport default {plugins:[sveltekit({adapter:adapter({pages:'dist',assets:'dist'})})]};");
      put(dir+'src/app.html','<!doctype html><html lang="en"><head><meta charset="utf-8">%sveltekit.head%</head><body><div style="display:contents">%sveltekit.body%</div></body></html>');
      put(dir+'src/routes/+layout.js',"export const prerender = true;\nexport const trailingSlash = 'always';");
      for(const p of pages) put(dir+'src/routes'+p.path+'+page.svelte',page(inc,nav+'<h1>'+p.name+'</h1>'+counter));
      continue;
    } else {
      put(dir+'vite.config.js', "import {svelte} from '@sveltejs/vite-plugin-svelte';\nexport default {plugins:[svelte()],build:{sourcemap:false,minify:true}};");
      put(dir+'index.html','<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Benchmark</title></head><body><div id="app"></div><script type="module" src="/main.js"></script></body></html>');
      put(dir+'main.js',"import {mount} from 'svelte';\nimport App from './App.svelte';\nmount(App,{target:document.getElementById('app')});");
    }
    put(dir+'App.'+side,source);
    if(name==='tree') for(let i=0;i<50;i++)
      put(dir+'Tile'+i+'.'+side,`<script>\nlet { value = 0 } = $props();\n</script>\n<article>Tile ${i} = {value + ${i}}</article>\n<style>\narticle {padding: ${i%5+1}px}\n</style>`);
  }
}
