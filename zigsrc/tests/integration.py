"""Release tests in temporary projects. Run from zigsrc after zig build."""
import json, os, re, shutil, signal, socket, subprocess as sp, tempfile, time, zipfile
from pathlib import Path
from urllib.request import urlopen
root=Path(__file__).resolve().parents[1]
repo=root.parent
exe=root/'zig-out/bin/zvelte'
def run(cwd,*cmd,stdin=None):
    proc=sp.run(cmd,cwd=cwd,capture_output=True,input=stdin,text=True,timeout=40)
    if proc.returncode: raise RuntimeError((cwd,cmd,proc.stdout,proc.stderr))
    return proc.stdout

def project(d,source,config=''):
    d.mkdir(exist_ok=True)
    (d/'app.toml').write_text('[project]\nname="test"\n'+config)
    (d/'app.zvelte').write_text(source)
    run(d,exe,'build')
    return d/'dist'

def live(d):
    with socket.socket() as sock:
        sock.bind(('127.0.0.1',0))
        port=sock.getsockname()[1]
    config=d/'app.toml'
    config.write_text(re.sub('port = [0-9]+',f'port = {port}',config.read_text()))
    url=f'http://127.0.0.1:{port}'
    def fetch(path,body=None):
        return urlopen(url+path,None if body is None else json.dumps(body).encode(),timeout=3).read().decode()
    p=sp.Popen([exe,'dev'],cwd=d,start_new_session=True,stdout=sp.DEVNULL)
    try:
        for _ in range(100):
            try:
                if 'Article: rust-core' in fetch('/posts/rust-core?x=1'):break
            except OSError:time.sleep(.04)
        else:raise RuntimeError('Dev server failed')
        fallback=fetch('/posts/unknown')
        script=re.search(r'<script src="([^"]+)"',fallback)[1]
        assert script.startswith('/app.') and 'function navigate' in fetch(script)
        assert 'Rust Compiler' in json.loads(fetch('/api/rpc',dict(id=8,method='get_post_meta',params=['rust-core'])))['result']
        frames=fetch('/api/rpc/stream',dict(method='stream_ws_updates',params=['ok']))
        assert frames.count('data: ')==5 and '"done": true' in frames
        run(d,'node',root/'tests/socket.mjs',url)
        old=fetch('/__zvelte_version')
        assert 'EventSource' in fetch('/')
        updates=urlopen(url+'/__zvelte_reload?v='+old,timeout=4)
        assert updates.readline().strip()==b': ready'
        assert not updates.readline().strip()
        with (d/'components/PostBadge.zvelte').open('a') as child:child.write('\n')
        with updates:
            assert updates.readline().strip()==b'data: reload'
        for _ in range(30):
            time.sleep(.1)
            if old!=fetch('/__zvelte_version'):break
        else:raise AssertionError('No child component reload')
    finally:
        if p.poll() is None:os.killpg(p.pid,signal.SIGTERM)
        p.wait()
    print('HTTP, fallback, query, SSE, WebSockets and child edit passed')

with tempfile.TemporaryDirectory() as temp:
    base=Path(temp)
    run(base,"node",root/"tests/rpc.mjs")
    run(base,exe,'new','demo')
    demo=base/'demo'
    for cmd in ['check','build','clean']:run(demo,exe,cmd)
    assert (demo/'app.zvelte').exists() and not (demo/'dist').exists()
    (demo/'app.toml').write_text('[routing]\nmode = "bad"\n')
    assert sp.run([exe,'check'],cwd=demo,capture_output=True).returncode!=0
    (demo/'app.toml').write_text('[project]\nname="demo"\n[ssr]\nenabled=true\nroutes=["/", "/docs/welcome"]\n')
    (demo/'app.zvelte').write_text('<Route path="/docs/:topic"><p>{$params.topic}</p></Route>')
    run(demo,exe,'build')
    assert 'welcome' in (demo/'dist/docs/welcome/index.html').read_text()
    (demo/'app.zvelte').write_text("<script>\nimport Loop from './Loop.zvelte';\n</script>\n<Loop/>")
    (demo/'Loop.zvelte').write_text("<script>\nimport Self from './Loop.zvelte';\n</script>\n<Self/>")
    assert sp.run([exe,'build'],cwd=demo,capture_output=True).returncode!=0
    for example in sorted((repo/'examples').glob('[0-9]*')):
        d=base/example.name
        shutil.copytree(example,d,ignore=shutil.ignore_patterns('dist','.zvelte','.local','*.sqlite*','*.pem'))
        run(d,exe,'check')
        run(d,exe,'build')
        dist=d/'dist'
        js,=dist.glob('*.js')
        run(d,'node','--check',js)
        assert js.name in (dist/'index.html').read_text()
        for m in dist.glob('*.js.map'):
            source_map=json.loads(m.read_text())
            assert source_map['version']==3 and source_map['mappings'] and m.name in js.read_text()
        if (dist/'worker.py').exists():run(d,'python3','-m','py_compile',dist/'worker.py')
        if (dist/'app.wasm').exists():
            run(d,'node','-e','new WebAssembly.Module(require("fs").readFileSync("dist/app.wasm"))')
        if example.name.startswith('09'):
            assert len(list(dist.rglob('index.html')))==4
            live(d)
        print(example.name,'passed')
    suite=(repo/'tests/comprehensive_tests.rs').read_text()
    wasm=suite.split('fn test_v040_wasm_linear_memory_allocator')[1].split('let rust_wasm = r#"')[1].split('"#;')[0]
    wasm+="""
pub extern "C" fn store_float(x: f64) -> f64 {
    let ptr: i32 = mem_alloc(8);
    mem_store_f64(ptr, x);
    mem_load_f64(ptr)
}
pub extern "C" fn store_int(x: i32) -> i32 {
    let ptr: i32 = mem_alloc(4);
    mem_store_i32(ptr, x);
    mem_load_i32(ptr)
}
pub extern "C" fn from_literal() -> i32 {
    let ptr: i32 = str_lit_ptr("xyz");
    mem_load_u8(ptr + 1)
}
pub extern "C" fn identity_text(s: &str) -> String { s }
pub extern "C" fn forward_text(s: &str) -> String { identity_text(s) }
pub extern "C" fn pages() -> i32 { mem_size() }
pub extern "C" fn grow_one() -> i32 { mem_grow(1) }
pub extern "C" fn log_message() { wasi_log_str("Worker log"); }
"""
    dist=project(base/'wasm','<script lang="rust" context="wasm">'+wasm+'</script>\n<p>WASM</p>')
    run(dist,'node',root/'tests/wasm.mjs')
    print('WASM, Unicode, JSON, WASI clock, stdout, memory growth and reset passed')
    fixture=suite.split('fn test_v030_ssr_and_multi_page')[1].split('// Direct SSR')[0]
    cfg,banner,app=re.findall('r#"(.*?)"#',fixture,re.S)
    d=base/'ssr'
    (d/'components').mkdir(parents=True)
    (d/'components/Banner.zvelte').write_text(banner)
    (d/'app.toml').write_text(cfg)
    (d/'app.zvelte').write_text(app)
    run(d,exe,'build')
    home=(d/'dist/index.html').read_text()
    post=(d/'dist/posts/hello-world/index.html').read_text()
    assert all(x in home for x in ['Alpha','Beta','Home Page','<em>Trusted</em>','data-zvelte-ssr="true"'])
    assert 'onerror=' not in home and '<script>alert' not in home and 'Home Page' not in post
    assert all(x in post for x in ['Slotted Body','Post: hello-world','Path is /posts/hello-world','data-zv-','src="/app.js"'])
    print('SSR, branches, lists, imported component, slots and raw HTML checks passed')
    dist=project(base/'native','''<script lang="rust" context="native">
use std::os::raw::c_char;
#[no_mangle]
pub extern "C" fn echo(value: *const c_char) -> *const c_char { value }
</script>
<p>Native</p>''')
    assert json.loads(run(dist,'python3','worker.py',stdin='{"method":"echo","params":["Héllo"]}\n'))['result']=='Héllo'
    run(repo,'python3','scripts/build_wheel.py','--binary',exe,'--out-dir',base,'--version','0.4.0')
    with zipfile.ZipFile(next(base.glob('*.whl'))) as z: assert z.read('zvelte/bin/zvelte')==exe.read_bytes()
    print('C ABI UTF-8 and wheel binary inclusion passed')
