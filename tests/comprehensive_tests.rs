use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::Duration;

use zvelte::cli::args::VERSION;
use zvelte::cli::run;
use zvelte::cli::scaffold::{create_project, validate_project_name};
use zvelte::compiler::codegen::{build_project, generate_python_worker};
use zvelte::compiler::components::{compute_scope_attr, load_component_graph, scope_component_css};
use zvelte::compiler::js_codegen::JsCodegen;
use zvelte::compiler::minify::{minify_css, minify_html, minify_js, minify_js_with_mappings};
use zvelte::compiler::native_compiler::{
    compile_native_library, generate_ctypes_bindings, parse_exported_functions,
};
use zvelte::compiler::ssr::{match_route_pattern, render_graph_ssr};
use zvelte::compiler::tailwind::compile_tailwind;
use zvelte::compiler::unocss::{compile_all_styles, expand_variant_groups};
use zvelte::compiler::wasm_compiler::{compile_wasm_module, generate_wasm_js_bridge};
use zvelte::config::toml_parser::{parse_app_toml, TomlError};
use zvelte::config::types::{AppMode, Renderer, TailwindConfig, UnoCssConfig};
use zvelte::devserver::server::DevServer;
use zvelte::devserver::ws::{compute_ws_accept_key, read_ws_frame, WsOpcode};
use zvelte::semantic::analyzer::{analyze, SemanticError};
use zvelte::source::ast::{NodeType, ScriptContext, ScriptLang};
use zvelte::source::parser::{parse_component, ParseError};

static COUNTER: AtomicUsize = AtomicUsize::new(0);

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(prefix: &str) -> Self {
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!(
            "zvelte_test_{}_{}_{}",
            prefix,
            std::process::id(),
            id
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp dir");
        Self { path: dir }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

// =========================================================================
// 1. TOML Configuration Parser Tests
// =========================================================================

#[test]
fn test_toml_full_config_and_backcompat() {
    let toml = r##"
[project]
name = "demo-app"
version = "0.2.0"
entry = "main.zvelte"

[app]
target = "web"
mode = "python"
renderer = "wasm"
strict = false

[toolchain]
zig = "0.17.1"
python = "3.12"

[python]
enabled = true
executable = "python3"
execution = "server"
zig_acceleration = false

[dev]
host = "0.0.0.0"
port = 8080
hot_reload = false
open_browser = true

[build]
output = "out"
cache = ".cache"
optimization = "release-fast"
minify = true
source_maps = false
"##;

    let cfg = parse_app_toml(toml).expect("valid toml should parse");
    assert_eq!(cfg.project.name, "demo-app");
    assert_eq!(cfg.project.version, "0.2.0");
    assert_eq!(cfg.project.entry, "main.zvelte");
    assert_eq!(cfg.app.mode, AppMode::Python);
    assert_eq!(cfg.app.renderer, Renderer::Wasm);
    assert!(!cfg.app.strict);
    assert_eq!(cfg.toolchain.rust, "0.17.1");
    assert_eq!(cfg.toolchain.python, "3.12");
    assert_eq!(cfg.python.executable, "python3"); // Explicit settings override platform defaults.
    assert!(!cfg.python.rust_acceleration);
    assert_eq!(cfg.dev.host, "0.0.0.0");
    assert_eq!(cfg.dev.port, 8080);
    assert!(!cfg.dev.hot_reload);
    assert!(cfg.dev.open_browser);
    assert_eq!(cfg.build.output, "out");
    assert!(cfg.build.minify);
    assert!(!cfg.build.source_maps);
}

#[test]
fn test_toml_invalid_mode_renderer_port_errors() {
    let bad_mode = "[app]\nmode = \"ruby\"\n";
    assert_eq!(
        parse_app_toml(bad_mode),
        Err(TomlError::InvalidValue("ruby".to_string()))
    );

    let bad_renderer = "[app]\nrenderer = \"opengl\"\n";
    assert_eq!(
        parse_app_toml(bad_renderer),
        Err(TomlError::InvalidValue("opengl".to_string()))
    );

    let bad_port = "[dev]\nport = not_a_number\n";
    assert_eq!(
        parse_app_toml(bad_port),
        Err(TomlError::InvalidValue("not_a_number".to_string()))
    );
}

#[test]
fn test_toml_hash_inside_quoted_string_claim() {
    // Quoted strings in TOML containing '#' should NOT be truncated as comments
    let toml = r##"
[project]
name = "Color #ff0000 App"
"##;
    let cfg = parse_app_toml(toml).expect("parse toml");
    assert_eq!(cfg.project.name, "Color #ff0000 App");
}

// =========================================================================
// 2. Component (.zvelte) Parser Tests
// =========================================================================

#[test]
fn test_python_browser_handlers() {
    let source = "<script lang=\"py\">\r\n\tdef greet() :\r\n\talert('Welcome to Svelte!');\r\n</script>\r\n<button onclick={greet}>click me</button>";
    let component = parse_component(source).unwrap();
    let script = &component.scripts[0];
    assert_eq!(script.context, ScriptContext::Client);
    assert_eq!(script.lang, ScriptLang::Js);
    assert!(script.code.contains("window.alert('Welcome to Svelte!');"));

    let mixed = parse_component(
        r#"
        <script lang="python" context="client">
            # Browser events
            def hello(name):
                alert("Hi " + name)
            def goodbye():
                alert('See you!')
        </script>
        <script lang="py" context="server">
            def backend():
                alert("server only")
        </script>
    "#,
    )
    .unwrap();
    assert!(mixed.scripts[0].code.contains("function hello(name)"));
    assert!(mixed.scripts[0].code.contains("function goodbye()"));
    assert_eq!(mixed.scripts[1].context, ScriptContext::Server);
    assert!(mixed.scripts[1].code.starts_with("def backend"));
}

#[test]
fn test_python_browser_handlers_do_not_forward_server_expressions() {
    for body in [
        "import os\ndef show():\n    alert('Hello')",
        "def show():\n    alert('Hello')\n    return secret",
        "def show():\n    alert(os.getenv('SECRET'))",
        "def show():\n    alert('x'); run('payload')",
        "def show():\n    alert('x')\ndef api():\n    return 42",
        "def show():\n    alert('unclosed)",
        "def switch():\n    alert('x')",
    ] {
        let source = format!("<script lang='py'>{body}</script>");
        let component = parse_component(&source).unwrap();
        assert_eq!(component.scripts[0].context, ScriptContext::Server);
        assert_eq!(component.scripts[0].code, body);
        let explicit = format!("<script lang='py' context='client'>{body}</script>");
        if body.contains("def api()") {
            // Explicit client functions may now return a value.
            let parsed = parse_component(&explicit).unwrap();
            assert!(parsed.scripts[0].code.contains("return 42;"));
        } else {
            assert!(
                matches!(parse_component(&explicit), Err(ParseError::PythonClient(_))),
                "{body}"
            );
        }
    }
}

#[test]
fn test_parser_script_defaults_and_contexts() {
    let src = r#"
<script>
let x = 1;
</script>
<script lang="python">
y = 2
</script>
<script lang="rust">
pub extern "C" fn add(a: i32, b: i32) -> i32 { a + b }
</script>
<script context="server">
z = "hello"
</script>
"#;
    let comp = parse_component(src).expect("should parse all script variants");
    assert_eq!(comp.scripts.len(), 4);
    assert_eq!(comp.scripts[0].lang, ScriptLang::Js);
    assert_eq!(comp.scripts[0].context, ScriptContext::Client);
    assert_eq!(comp.scripts[1].lang, ScriptLang::Python);
    assert_eq!(comp.scripts[1].context, ScriptContext::Server);
    assert_eq!(comp.scripts[2].lang, ScriptLang::Rust);
    assert_eq!(comp.scripts[2].context, ScriptContext::Native);
    assert_eq!(comp.scripts[3].lang, ScriptLang::Python);
    assert_eq!(comp.scripts[3].context, ScriptContext::Server);

    assert_eq!(comp.states.len(), 3);
    assert_eq!(comp.states[0].name, "x");
    assert_eq!(comp.states[1].name, "y");
    assert_eq!(comp.states[2].name, "z");
}

#[test]
fn test_parser_if_else_each_bindings_and_void_elements() {
    let src = r#"
<state>
items: []string = ["a", "b"]
active: bool = true
name: string = ""
</state>

<main>
  <input type="text" bind:value={name}>
  <input type="checkbox" bind:checked={active} />
  <br>
  {#if active}
    <p class="ok">Yes: {name}</p>
  {:else}
    <p>No</p>
  {/if}
  {#each items as item (item)}
    <span>{item}</span>
  {/each}
</main>
<style>
main { color: red; }
</style>
"#;
    let comp = parse_component(src).expect("should parse template blocks");
    assert_eq!(comp.states.len(), 3);
    assert_eq!(comp.styles, "main { color: red; }");
    assert_eq!(comp.root_nodes.len(), 1);
    let main_el = &comp.root_nodes[0];
    assert_eq!(main_el.tag, "main");

    let elements: Vec<_> = main_el
        .children
        .iter()
        .filter(|n| n.node_type != NodeType::Text || !n.content.trim().is_empty())
        .collect();
    assert_eq!(elements.len(), 5);
    assert_eq!(elements[0].bindings[0].property, "value");
    assert_eq!(elements[0].bindings[0].variable, "name");
    assert_eq!(elements[1].bindings[0].property, "checked");
    assert_eq!(elements[1].bindings[0].variable, "active");
    assert_eq!(elements[2].tag, "br");
    assert_eq!(elements[3].node_type, NodeType::IfBlock);
    assert_eq!(elements[3].condition.as_deref(), Some("active"));
    assert!(!elements[3].alternate.is_empty());
    assert_eq!(elements[4].node_type, NodeType::EachBlock);
    assert_eq!(elements[4].collection.as_deref(), Some("items"));
    assert_eq!(elements[4].item_name.as_deref(), Some("item"));
    assert_eq!(elements[4].key_name.as_deref(), Some("item"));
}

#[test]
fn test_parser_error_cases() {
    assert_eq!(
        parse_component("<div><span></div>"),
        Err(ParseError::MismatchedTag {
            expected: "span".to_string(),
            found: "div".to_string()
        })
    );
    assert_eq!(
        parse_component("<script lang=\"python\">x = 1"),
        Err(ParseError::UnterminatedScript)
    );
    assert_eq!(
        parse_component("<state>count: i32 = 0"),
        Err(ParseError::UnterminatedState)
    );
    assert_eq!(
        parse_component("<style>body {}"),
        Err(ParseError::UnterminatedStyle)
    );
    assert_eq!(
        parse_component("<state>\ncount = 0\n</state>"),
        Err(ParseError::InvalidStateDeclaration("count = 0".to_string()))
    );
    assert_eq!(
        parse_component("{#if true}<p>hi</p>"),
        Err(ParseError::UnterminatedIfBlock)
    );
    assert_eq!(
        parse_component("{#each items as item}<p>{item}</p>"),
        Err(ParseError::UnterminatedEachBlock)
    );
    assert!(matches!(
        parse_component("{#each items}<p>x</p>{/each}"),
        Err(ParseError::InvalidEachSyntax(_))
    ));
}

#[test]
fn test_parser_html_comments_claim_in_readme_and_docs() {
    // README.md line 28 and docs/COMPONENT_FORMAT.md line 12 & 204 show HTML comments in .zvelte files
    let src = r#"
<!-- app.zvelte -->
<main>
  <!-- Increment state -->
  <p>Hello</p>
</main>
"#;
    let comp = parse_component(src).expect("HTML comments <!-- ... --> documented in README/docs should parse cleanly");
    assert!(!comp.root_nodes.is_empty());
}

#[test]
fn test_python_server_non_literal_vars_must_not_leak_to_client_js() {
    // README.md claim: "Zero API Key Leakage: GEMINI_API_KEY stays strictly in the isolated
    // CPython worker process. It is never bundled or exposed in browser JavaScript assets."
    let src = r#"
<script lang="python">
import os
GEMINI_KEY = os.getenv("GEMINI_API_KEY", "")
OPENAI_KEY = os.getenv("OPENAI_API_KEY", "")
public_greeting = "Hello"
</script>
<main><p>{public_greeting}</p></main>
"#;
    let comp = parse_component(src).expect("parse python server script");
    let mut codegen = JsCodegen::new(&comp, "ai-test");
    let js = codegen.generate_js();
    assert!(
        !js.contains("os.getenv"),
        "Server Python call os.getenv(...) leaked into client app.js state! Generated:\n{}",
        js
    );
    assert!(
        !js.contains("GEMINI_KEY"),
        "Server secret GEMINI_KEY leaked into client app.js state! Generated:\n{}",
        js
    );
}

// =========================================================================
// 3. Semantic Analyzer Tests
// =========================================================================

#[test]
fn test_semantic_mode_enforcement() {
    let py_cfg = parse_app_toml("[app]\nmode = \"python\"\n").unwrap();
    let rust_comp = parse_component("<script lang=\"rust\">pub extern \"C\" fn f() {}</script>").unwrap();
    assert_eq!(
        analyze(rust_comp, &py_cfg).unwrap_err(),
        SemanticError::RustBlockNotAllowedInPythonMode
    );

    let rs_cfg = parse_app_toml("[app]\nmode = \"rust\"\n").unwrap();
    let py_comp = parse_component("<script lang=\"python\">def f(): pass</script>").unwrap();
    assert_eq!(
        analyze(py_comp, &rs_cfg).unwrap_err(),
        SemanticError::PythonBlockNotAllowedInRustMode
    );
}

#[test]
fn test_semantic_state_and_expression_validation() {
    let cfg = parse_app_toml("[app]\nmode = \"hybrid\"\n").unwrap();

    // Duplicate state
    let dup = parse_component("<state>\na: i32 = 1\na: i32 = 2\n</state>").unwrap();
    assert_eq!(
        analyze(dup, &cfg).unwrap_err(),
        SemanticError::DuplicateStateVariable("a".to_string())
    );

    // Unsupported type
    let bad_type = parse_component("<state>\na: hashmap = {}\n</state>").unwrap();
    assert_eq!(
        analyze(bad_type, &cfg).unwrap_err(),
        SemanticError::UnsupportedStateType("hashmap".to_string())
    );

    // Unknown state in event
    let bad_evt = parse_component("<button click={missing++}>+</button>").unwrap();
    assert_eq!(
        analyze(bad_evt, &cfg).unwrap_err(),
        SemanticError::UnknownStateInEvent("missing".to_string())
    );

    // Unknown state in bind
    let bad_bind = parse_component("<input bind:value={missing} />").unwrap();
    assert_eq!(
        analyze(bad_bind, &cfg).unwrap_err(),
        SemanticError::UnknownStateInBinding("missing".to_string())
    );

    // Unknown collection in each
    let bad_each = parse_component("{#each missing as x}<p>{x}</p>{/each}").unwrap();
    assert_eq!(
        analyze(bad_each, &cfg).unwrap_err(),
        SemanticError::UnknownCollectionInEach("missing".to_string())
    );

    // Complex event with JS keywords, arrow callback, string literals, and state + python fn
    let ok_src = r#"
<script lang="python">
def ask(q, m): return q
</script>
<state>
prompt: string = ""
reply: string = ""
model: string = "gemini"
loading: bool = false
</state>
<button click={
    loading = true;
    model = "openai";
    const q = prompt;
    ask(q, model).then(res => { reply = res; loading = false; update(); });
}>Go</button>
"#;
    let ok_comp = parse_component(ok_src).unwrap();
    assert!(analyze(ok_comp, &cfg).is_ok());
}

// =========================================================================
// 4. JavaScript & Python Worker Codegen Tests
// =========================================================================

#[test]
fn test_js_codegen_string_literal_preservation() {
    // If a state variable is named 'gemini', setting model = "gemini" should NOT rewrite the string literal!
    let src = r#"
<state>
gemini: i32 = 1
selected: string = "none"
</state>
<button click={selected = "gemini"}>{gemini}</button>
"#;
    let comp = parse_component(src).unwrap();
    let mut codegen = JsCodegen::new(&comp, "str-test");
    let out = codegen.generate();
    assert!(
        out.js.contains("state.selected = \"gemini\""),
        "String literal \"gemini\" was wrongly rewritten! Generated JS:\n{}",
        out.js
    );
}

#[test]
fn test_js_codegen_windows_crlf_newlines() {
    // Docs explicitly support Windows 10/11 users whose files commonly have CRLF (\r\n)
    let src = "<state>\r\ncount: i32 = 0\r\n</state>\r\n<main>\r\n  <p>{count}</p>\r\n</main>";
    let comp = parse_component(src).expect("CRLF file should parse");
    let mut codegen = JsCodegen::new(&comp, "crlf-test");
    let out = codegen.generate();
    assert!(
        !out.js.contains('\r'),
        "Unescaped raw \\r in JS string literal causes JS SyntaxError! Generated JS:\n{}",
        out.js
    );
}

#[test]
fn test_native_compiler_signature_parser_and_ctypes() {
    let rust_code = r#"
#[no_mangle]
pub extern "C" fn rust_multiply(a: i32, b: i32) -> i32 {
    a * b
}

pub extern "C" fn rust_noop(flag: bool) {
}
"#;
    let funcs = parse_exported_functions(rust_code);
    assert_eq!(funcs.len(), 2);
    assert_eq!(funcs[0].name, "rust_multiply");
    assert_eq!(funcs[0].params.len(), 2);
    assert_eq!(funcs[0].params[0].type_name, "i32");
    assert_eq!(funcs[0].return_type, "i32");
    assert_eq!(funcs[1].name, "rust_noop");
    assert_eq!(funcs[1].return_type, "void");

    let py = generate_ctypes_bindings(&funcs);
    assert!(py.contains("ctypes.CDLL"));
    assert!(py.contains("def rust_multiply(*args):"));
    assert!(py.contains("_func_rust_multiply.restype = _get_ctypes_type(\"i32\")"));
}

#[test]
fn test_native_cdylib_compile_if_rustc_available() {
    let tmp = TempDir::new("native_cdylib");
    let code = r#"
#[no_mangle]
pub extern "C" fn test_add(a: i32, b: i32) -> i32 {
    a + b
}
"#;
    let res = compile_native_library(tmp.path(), code);
    assert!(res.is_ok(), "rustc cdylib compile failed: {:?}", res.err());
    assert!(res.unwrap() > 0);
}

#[test]
fn test_python_worker_rpc_live_execution() {
    let tmp = TempDir::new("worker_rpc");
    let worker = generate_python_worker("def greet(name):\n    return f'Hi {name}!'\n", "");
    let worker_path = tmp.path().join("worker.py");
    fs::write(&worker_path, worker).unwrap();

    let mut child = Command::new("python3")
        .arg("-u")
        .arg(&worker_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn python3 worker");

    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(br#"{"jsonrpc":"2.0","id":7,"method":"greet","params":["Zvelte"]}"#)
            .unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }

    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut stdout, &mut line).unwrap();
    let _ = child.kill();
    let _ = child.wait();

    assert!(line.contains(r#""result": "Hi Zvelte!""#), "got: {}", line);
    assert!(line.contains(r#""id": 7"#), "got: {}", line);
}

// =========================================================================
// 5. CLI & Two-File Scaffold Tests
// =========================================================================

#[test]
fn test_project_name_validation_and_two_file_contract() {
    assert!(validate_project_name("my-app_01"));
    assert!(!validate_project_name(""));
    assert!(!validate_project_name("."));
    assert!(!validate_project_name(".."));
    assert!(!validate_project_name("../escape"));
    assert!(!validate_project_name("foo/bar"));
    assert!(!validate_project_name("my app"));

    let tmp = TempDir::new("scaffold");
    create_project("two-file-app", tmp.path()).expect("scaffold must succeed");

    let proj_dir = tmp.path().join("two-file-app");
    let entries: Vec<_> = fs::read_dir(&proj_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(entries.len(), 2);
    assert!(entries.contains(&"app.toml".to_string()));
    assert!(entries.contains(&"app.zvelte".to_string()));

    let python = if cfg!(windows) { "python" } else { "python3" };
    let starter = fs::read_to_string(proj_dir.join("app.toml")).unwrap();
    assert_eq!(parse_app_toml(&starter).unwrap().python.executable, python);
    let minimal = "[project]\nname = \"demo\"\n";
    assert_eq!(parse_app_toml(minimal).unwrap().python.executable, python);

    // Refuses overwrite
    assert!(create_project("two-file-app", tmp.path()).is_err());

    // CLI build + check + clean workflow preserves two-file contract
    let proj_str = proj_dir.to_string_lossy().to_string();
    assert!(run(&["zvelte".into(), "check".into(), proj_str.clone()]).is_ok());
    assert!(run(&["zvelte".into(), "build".into(), proj_str.clone()]).is_ok());
    assert!(proj_dir.join("dist/index.html").exists());
    assert!(proj_dir.join("dist/app.js").exists());
    assert!(proj_dir.join("dist/worker.py").exists());

    assert!(run(&["zvelte".into(), "clean".into(), proj_str]).is_ok());
    let entries_after_clean: Vec<_> = fs::read_dir(&proj_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(entries_after_clean.len(), 2);
}

#[test]
fn test_cli_version_help_and_unknown_command() {
    assert!(!VERSION.is_empty());
    assert!(run(&["zvelte".into(), "--version".into()]).is_ok());
    assert!(run(&["zvelte".into(), "--help".into()]).is_ok());
    assert!(run(&["zvelte".into(), "nonexistent-cmd".into()]).is_err());
}

#[test]
fn test_all_repo_examples_check_and_build() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let examples = [
        "01-counter",
        "02-todo-app",
        "03-python-api",
        "04-ai-chatbot",
        "05-tailwind-dashboard",
        "06-unocss-showcase",
        "07-components-slots",
        "08-v020-showcase",
        "09-v030-router-ssr-ws",
        "10-v040-wasm-memory",
        "11-orders-api",
        "12-python-alert",
        "python-frontend",
    ];

    for ex in examples {
        let ex_dir = manifest_dir.join("examples").join(ex);
        let tmp = TempDir::new(&format!("ex_{}", ex));
        fs::copy(ex_dir.join("app.toml"), tmp.path().join("app.toml")).unwrap();
        fs::copy(ex_dir.join("app.zvelte"), tmp.path().join("app.zvelte")).unwrap();
        if ex_dir.join("components").exists() {
            let dst_comp = tmp.path().join("components");
            fs::create_dir_all(&dst_comp).unwrap();
            for entry in fs::read_dir(ex_dir.join("components")).unwrap() {
                let entry = entry.unwrap();
                let path = entry.path();
                if path.is_file() {
                    fs::copy(&path, dst_comp.join(path.file_name().unwrap())).unwrap();
                }
            }
        }

        let dir_str = tmp.path().to_string_lossy().to_string();
        run(&["zvelte".into(), "check".into(), dir_str.clone()])
            .unwrap_or_else(|e| panic!("{} failed check: {}", ex, e));
        let res = build_project(tmp.path(), "dist")
            .unwrap_or_else(|e| panic!("{} failed build: {}", ex, e));
        assert!(res.html_bytes > 0);
        assert!(res.js_bytes > 0);
        if matches!(ex, "12-python-alert" | "python-frontend") {
            assert_eq!(res.worker_bytes, 0);
            assert!(!tmp.path().join("dist/worker.py").exists());
        }
        if ex == "11-orders-api" {
            let bundle = fs::read_dir(tmp.path().join("dist")).unwrap()
                .map(|entry| entry.unwrap().path())
                .find(|p| p.extension().is_some_and(|ext| ext == "js"))
                .unwrap();
            let js = fs::read_to_string(bundle).unwrap();
            for name in ["create_order", "get_order", "update_order", "delete_order", "list_orders"] {
                assert!(js.contains(&format!("async function {name}(")));
            }
            for nested in ["insert", "update", "delete"] {
                assert!(!js.contains(&format!("async function {nested}(")));
            }
        }
        if ex == "05-tailwind-dashboard" {
            assert!(
                res.tailwind_utilities > 30,
                "expected 30+ compiled Tailwind utilities in 05-tailwind-dashboard, got {}",
                res.tailwind_utilities
            );
        }
        if ex == "06-unocss-showcase" {
            assert!(
                res.unocss_rules >= 20,
                "expected 20+ compiled UnoCSS rules in 06-unocss-showcase, got {}",
                res.unocss_rules
            );
            let html = fs::read_to_string(tmp.path().join("dist/index.html")).unwrap();
            assert!(html.contains("@layer base"));
            assert!(html.contains("[flex]"));
            assert!(html.contains("[bg~=\"slate-950/60\"]"));
            assert!(html.contains(".uno-card"));
        }
        if ex == "07-components-slots" {
            assert_eq!(res.component_count, 4, "expected 4 resolved components");
            assert!(res.source_map_bytes > 0, "expected generated dist/app.js.map");
            let html = fs::read_to_string(tmp.path().join("dist/index.html")).unwrap();
            let js = fs::read_to_string(tmp.path().join("dist/app.js")).unwrap();
            let map = fs::read_to_string(tmp.path().join("dist/app.js.map")).unwrap();
            assert!(html.contains("[data-zv-"));
            assert!(html.contains(".panel-host-highlight {"));
            assert!(js.contains("function __comp_1("));
            assert!(js.contains("__slots"));
            assert!(js.contains("//# sourceMappingURL=app.js.map"));
            assert!(map.contains("\"version\": 3"));
            assert!(map.contains("components/CounterCard.zvelte"));
        }
        if ex == "08-v020-showcase" {
            assert!(res.wasm_bytes > 0, "expected generated app.wasm");
            assert!(res.worker_bytes > 0, "expected generated worker.py");
            assert!(res.source_map_bytes > 0, "expected hashed source map");
            assert!(
                res.js_filename.starts_with("app.") && res.js_filename != "app.js",
                "expected content-hashed js filename, got {}",
                res.js_filename
            );
            let html = fs::read_to_string(tmp.path().join("dist/index.html")).unwrap();
            let wasm = fs::read(tmp.path().join("dist/app.wasm")).unwrap();
            assert!(html.contains(&format!("src=\"{}\"", res.js_filename)));
            assert!(wasm.starts_with(b"\0asm\x01\0\0\0"));
            assert!(!tmp.path().join("dist/app.js").exists());
        }
        if ex == "09-v030-router-ssr-ws" {
            assert!(res.uses_routing, "expected 09-v030-router-ssr-ws to detect routing");
            assert_eq!(res.ssr_pages, 4, "expected 4 pre-rendered SSG routes");
            assert!(res.worker_bytes > 0, "expected generated worker.py");
            assert!(res.source_map_bytes > 0, "expected minified source map");
            assert!(
                res.js_filename.starts_with("app.") && res.js_filename != "app.js",
                "expected content-hashed js filename, got {}",
                res.js_filename
            );
            let root_html = fs::read_to_string(tmp.path().join("dist/index.html")).unwrap();
            assert!(root_html.contains("data-zvelte-ssr=\"true\""));
            assert!(root_html.contains("Welcome to Zvelte v0.3.0"));
            assert!(root_html.contains("calc(100% - 0.5rem)"));
            assert!(!root_html.contains("/* Scoped layout container"));
            let about_html = fs::read_to_string(tmp.path().join("dist/about/index.html")).unwrap();
            assert!(about_html.contains("About Zvelte v0.3.0"));
            assert!(about_html.contains(&format!("src=\"/{}\"", res.js_filename)));
            let post_html =
                fs::read_to_string(tmp.path().join("dist/posts/rust-core/index.html")).unwrap();
            assert!(post_html.contains("Article: rust-core"));
            assert!(post_html.contains("Full URL path: /posts/rust-core"));
            let ws_post_html =
                fs::read_to_string(tmp.path().join("dist/posts/websockets/index.html")).unwrap();
            assert!(ws_post_html.contains("Article: websockets"));
            let js = fs::read_to_string(tmp.path().join("dist").join(&res.js_filename)).unwrap();
            assert!(js.contains("__zvelte_ws_rpc"));
            assert!(js.contains("__matchRoute"));
            assert!(!js.contains("function __sanitizeHtml("), "unused __sanitizeHtml should be DCE-pruned");
        }
        if ex == "10-v040-wasm-memory" {
            assert!(res.wasm_bytes > 0, "expected generated app.wasm");
            assert!(res.worker_bytes > 0, "expected generated worker.py");
            assert!(res.source_map_bytes > 0, "expected minified source map");
            let wasm = fs::read(tmp.path().join("dist/app.wasm")).unwrap();
            assert!(wasm.starts_with(b"\0asm\x01\0\0\0"));
            let js = fs::read_to_string(tmp.path().join("dist").join(&res.js_filename)).unwrap();
            assert!(js.contains("__wasm_write_str"));
            assert!(js.contains("__wasm_unpack_str"));
            assert!(js.contains("__wasm_unpack_json"));
            assert!(js.contains("wasi_snapshot_preview1"));
        }
    }
}

// =========================================================================
// 6. DevServer Port Fallback & Live HTTP/RPC Serving Tests
// =========================================================================

#[test]
fn test_devserver_port_fallback_and_http_rpc() {
    let tmp = TempDir::new("devserver");
    create_project("srvapp", tmp.path()).expect("create project");
    let proj_dir = tmp.path().join("srvapp");

    // Occupy a free ephemeral port to force fallback
    let blocker = TcpListener::bind("127.0.0.1:0").unwrap();
    let occupied_port = blocker.local_addr().unwrap().port();

    let server = DevServer::new(&proj_dir, "127.0.0.1", occupied_port)
        .expect("DevServer should fall back to next port");
    assert_ne!(server.port(), occupied_port);
    assert!(server.port() > occupied_port && server.port() < occupied_port + 10);

    drop(server);
    drop(blocker);

    // Find a free port and start server handling 5 requests:
    // 1. GET /  2. GET /app.js  3. GET /__zvelte_version  4. POST /api/rpc  5. GET /nonexistent
    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let proj_clone = proj_dir.clone();
    let handle = thread::spawn(move || {
        let mut srv = DevServer::new(&proj_clone, "127.0.0.1", port).expect("bind server");
        srv.serve(Some(5)).expect("serve 5 requests");
    });

    // Retry connect until server is listening
    let mut connected = None;
    for _ in 0..50 {
        if let Ok(s) = TcpStream::connect(format!("127.0.0.1:{}", port)) {
            connected = Some(s);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    // Request 1: GET / (also checks hot reload polling script injected in dev mode)
    {
        let mut s = connected.expect("should connect to DevServer");
        s.write_all(b"GET / HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "GET / failed: {}", resp);
        assert!(resp.contains("text/html"));
        assert!(resp.contains("<div id=\"app\"></div>"));
        assert!(resp.contains("/__zvelte_version"));
    }

    // Request 2: GET /app.js
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /app.js HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"));
        assert!(resp.contains("application/javascript"));
        assert!(resp.contains("calculate_square"));
    }

    // Request 3: GET /__zvelte_version
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /__zvelte_version HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"));
        assert!(resp.trim_end().ends_with("1"));
    }

    // Request 4: POST /api/rpc with lowercase content-length header
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        let body = r#"{"method":"calculate_square","params":[9]}"#;
        let req = format!(
            "POST /api/rpc HTTP/1.1\r\nHost: localhost\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "RPC failed: {}", resp);
        assert!(resp.contains(r#""result": 81"#), "RPC body unexpected: {}", resp);
    }

    // Request 5: GET /nonexistent -> 404
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /nonexistent HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 404 Not Found"));
    }

    handle.join().expect("server thread finishes after 5 requests");
}

#[test]
fn test_devserver_live_hot_reload_on_file_change() {
    let tmp = TempDir::new("hot_reload");
    create_project("hrapp", tmp.path()).expect("create project");
    let proj_dir = tmp.path().join("hrapp");

    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let proj_clone = proj_dir.clone();
    let handle = thread::spawn(move || {
        let mut srv = DevServer::new(&proj_clone, "127.0.0.1", port).expect("bind server");
        srv.serve(Some(3)).expect("serve 3 requests");
    });

    // Request 1: initial version == 1
    let mut connected = None;
    for _ in 0..50 {
        if let Ok(s) = TcpStream::connect(format!("127.0.0.1:{}", port)) {
            connected = Some(s);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    {
        let mut s = connected.expect("connect to server");
        s.write_all(b"GET /__zvelte_version HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.trim_end().ends_with("1"), "expected v1, got: {}", resp);
    }

    // Sleep briefly to ensure filesystem mtime advances reliably
    thread::sleep(Duration::from_millis(50));

    // Modify app.zvelte with a new Python function & updated markup
    let updated_zvelte = r#"<script lang="python">
msg = "HotReloaded"
def get_v2():
    return "v2-active"
</script>
<main><h1>{msg}</h1><p>{get_v2()}</p></main>
"#;
    fs::write(proj_dir.join("app.zvelte"), updated_zvelte).unwrap();
    // Wait past the 200ms watcher poll window
    thread::sleep(Duration::from_millis(300));

    // Request 2: version incremented to 2
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /__zvelte_version HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.trim_end().ends_with("2"), "expected v2 after edit, got: {}", resp);
    }

    // Request 3: new Python RPC function works live on restarted worker
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        let body = r#"{"method":"get_v2","params":[]}"#;
        let req = format!(
            "POST /api/rpc HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.contains(r#""result": "v2-active""#), "reloaded worker RPC failed: {}", resp);
    }

    handle.join().expect("hot reload server finishes");
}

#[test]
fn test_custom_build_output_dir_and_brace_quotes() {
    let tmp = TempDir::new("custom_out");
    let toml = r#"[project]
name = "custom-out"
version = "0.1.0"
entry = "app.zvelte"

[app]
mode = "python"

[build]
output = "public_out"
cache = ".mycache"
"#;
    let zvelte = r#"
<state>
msg: string = "init"
</state>
<button click={msg = "a } b"}>{msg}</button>
"#;
    fs::write(tmp.path().join("app.toml"), toml).unwrap();
    fs::write(tmp.path().join("app.zvelte"), zvelte).unwrap();

    let dir_str = tmp.path().to_string_lossy().to_string();
    run(&["zvelte".into(), "build".into(), dir_str.clone()]).expect("custom build succeeds");
    assert!(tmp.path().join("public_out/index.html").exists());
    assert!(tmp.path().join("public_out/app.js").exists());
    let js = fs::read_to_string(tmp.path().join("public_out/app.js")).unwrap();
    assert!(js.contains("state.msg = \"a } b\""));
    assert!(js.contains("__clear_scope"));

    run(&["zvelte".into(), "clean".into(), dir_str]).expect("custom clean succeeds");
    assert!(!tmp.path().join("public_out").exists());
    assert!(tmp.path().join("app.toml").exists());
    assert!(tmp.path().join("app.zvelte").exists());
}

// =========================================================================
// 7. Full Tailwind CSS Engine & Integration Tests (v0.0.7)
// =========================================================================

#[test]
fn test_tailwind_config_parsing() {
    let toml = r#"
[project]
name = "tw-app"

[tailwind]
enabled = true
preflight = false
dark_mode = "class"
mode = "builtin"
"#;
    let cfg = parse_app_toml(toml).expect("tailwind toml should parse");
    assert!(cfg.tailwind.enabled);
    assert!(!cfg.tailwind.preflight);
    assert_eq!(cfg.tailwind.dark_mode, "class");
    assert_eq!(cfg.tailwind.mode, "builtin");
    assert!(cfg.tailwind.explicit);

    let bad = "[tailwind]\ndark_mode = \"neon\"\n";
    assert_eq!(
        parse_app_toml(bad),
        Err(TomlError::InvalidValue("neon".to_string()))
    );
}

#[test]
fn test_tailwind_utilities_variants_opacity_arbitrary_and_apply() {
    let src = r#"
<state>
active: bool = true
</state>
<style>
.custom-btn {
    @apply px-4 py-2 rounded-lg font-semibold bg-sky-600 text-white;
}
</style>
<div class="group min-h-screen w-1/2 -mt-2 flex md:grid md:grid-cols-3 gap-4 bg-[#1e293b]/80 dark:md:hover:bg-indigo-600/90 !p-6 animate-pulse [mask-type:alpha]">
  <span class={active ? "bg-emerald-500 text-white" : "bg-rose-500/50 text-slate-200"}>Hi</span>
  <p class={`text-sm ${active ? 'font-bold' : 'opacity-50'}`}>Template</p>
  <i class="before:content-['*'] group-hover:opacity-100 bg-gradient-to-r from-sky-400 via-purple-500 to-indigo-600">x</i>
</div>
"#;
    let comp = parse_component(src).expect("parse tailwind component");
    let tw_cfg = TailwindConfig {
        enabled: true,
        preflight: true,
        dark_mode: "class".to_string(),
        mode: "auto".to_string(),
        explicit: true,
    };
    let out = compile_tailwind(&comp, &tw_cfg, None).expect("compile tailwind");

    // Preflight present
    assert!(out.tailwind_base.contains("@layer base"));
    // @apply expanded in custom CSS
    assert!(out.processed_custom_style.contains("padding-left: 1rem;"));
    assert!(out.processed_custom_style.contains("border-radius: 0.5rem;"));
    // Spacing, negative margin, fraction width
    assert!(out.tailwind_utilities.contains(".min-h-screen { min-height: 100vh; }"));
    assert!(out.tailwind_utilities.contains(".w-1\\/2 { width: 50%; }"));
    assert!(out.tailwind_utilities.contains(".-mt-2 { margin-top: -0.5rem; }"));
    // Important modifier
    assert!(out.tailwind_utilities.contains(".\\!p-6 { padding: 1.5rem !important; }"));
    // Arbitrary color with opacity + arbitrary property
    assert!(out.tailwind_utilities.contains("background-color: rgb(30 41 59 / 0.8);"));
    assert!(out.tailwind_utilities.contains("mask-type: alpha;"));
    // Stacked dark + md + hover + opacity
    assert!(out.tailwind_utilities.contains("@media (min-width: 768px)"));
    assert!(out.tailwind_utilities.contains(".dark .dark\\:md\\:hover\\:bg-indigo-600\\/90:hover { background-color: rgb(79 70 229 / 0.9); }"));
    // Group hover & before::
    assert!(out.tailwind_utilities.contains(".group:hover .group-hover\\:opacity-100"));
    // Dynamic expression + backtick template classes extracted
    assert!(out.tailwind_utilities.contains(".bg-emerald-500"));
    assert!(out.tailwind_utilities.contains(".bg-rose-500\\/50"));
    assert!(out.tailwind_utilities.contains(".font-bold"));
    assert!(out.tailwind_utilities.contains(".opacity-50 { opacity: 0.5; }"));
    // Gradients preserving via- and to-
    assert!(out.tailwind_utilities.contains("--tw-gradient-from: rgb(56 189 248);"));
    assert!(out.tailwind_utilities.contains("--tw-gradient-stops: var(--tw-gradient-from), rgb(168 85 247), var(--tw-gradient-to"));
    assert!(out.tailwind_utilities.contains(".to-indigo-600 { --tw-gradient-to: rgb(79 70 229); }"));
    // Keyframes emitted for animate-pulse
    assert!(out.tailwind_utilities.contains("@keyframes pulse"));
}

#[test]
fn test_tailwind_zero_overhead_when_unused_and_backtick_template_expr() {
    let src = r#"
<state>
flag: bool = true
</state>
<button class={`custom ${flag ? 'bg-sky-500' : 'bg-slate-800'}`}>Go</button>
"#;
    let comp = parse_component(src).unwrap();
    let mut codegen = JsCodegen::new(&comp, "tw-dyn");
    let out = codegen.generate();
    assert!(
        out.js.contains("${state.flag ? 'bg-sky-500' : 'bg-slate-800'}"),
        "backtick template expr inside class={{...}} should format state.flag, got:\n{}",
        out.js
    );
    assert!(out.html.contains(".bg-sky-500"));
    assert!(out.html.contains(".bg-slate-800"));

    // Non-tailwind component without explicit [tailwind] must NOT inject preflight overhead
    let plain_src = r#"<div class="my-custom-box">Hello</div>"#;
    let plain_comp = parse_component(plain_src).unwrap();
    let tw_out = compile_tailwind(&plain_comp, &TailwindConfig::default(), None).unwrap();
    assert_eq!(tw_out.utility_count, 0);
    assert!(tw_out.tailwind_base.is_empty());
    assert!(tw_out.tailwind_utilities.is_empty());

    let unified_plain = compile_all_styles(
        &plain_comp,
        &TailwindConfig::default(),
        &UnoCssConfig::default(),
        None,
    )
    .unwrap();
    assert_eq!(unified_plain.tailwind_utilities, 0);
    assert_eq!(unified_plain.unocss_rules, 0);
    assert!(unified_plain.base_css.is_empty());
    assert!(unified_plain.utilities_css.is_empty());
}

// =========================================================================
// 8. Full UnoCSS Engine & Integration Tests (v0.0.8)
// =========================================================================

#[test]
fn test_unocss_config_and_shortcuts_parsing() {
    let toml = r#"
[project]
name = "uno-app"

[unocss]
enabled = true
preflight = false
attributify = true
variant_group = true
dark_mode = "class"
preset = "wind3"
mode = "builtin"

[unocss.shortcuts]
btn = "px-4 py-2 rounded-lg font-semibold"
btn-primary = "btn bg-sky-500 text-white hover:(bg-sky-400 scale-105)"
"#;
    let cfg = parse_app_toml(toml).expect("unocss toml should parse");
    assert!(cfg.unocss.enabled);
    assert!(!cfg.unocss.preflight);
    assert!(cfg.unocss.attributify);
    assert!(cfg.unocss.variant_group);
    assert_eq!(cfg.unocss.dark_mode, "class");
    assert_eq!(cfg.unocss.preset, "wind3");
    assert_eq!(cfg.unocss.mode, "builtin");
    assert!(cfg.unocss.explicit);
    assert_eq!(cfg.unocss.shortcuts.len(), 2);
    assert_eq!(cfg.unocss.shortcuts[0].0, "btn");

    let bad = "[unocss]\npreset = \"unknown-preset\"\n";
    assert_eq!(
        parse_app_toml(bad),
        Err(TomlError::InvalidValue("unknown-preset".to_string()))
    );
}

#[test]
fn test_unocss_variant_group_expansion_and_arbitrary_safety() {
    assert_eq!(
        expand_variant_groups("hover:(bg-sky-500 text-white)"),
        "hover:bg-sky-500 hover:text-white"
    );
    assert_eq!(
        expand_variant_groups("dark:(bg-slate-900 hover:(text-sky-400 font-bold))"),
        "dark:bg-slate-900 dark:hover:text-sky-400 dark:hover:font-bold"
    );
    // Arbitrary CSS values containing parentheses must stay untouched
    assert_eq!(
        expand_variant_groups("bg-[rgb(1,2,3)] w-[calc(100%-2rem)] [color:var(--accent)]"),
        "bg-[rgb(1,2,3)] w-[calc(100%-2rem)] [color:var(--accent)]"
    );
}

#[test]
fn test_unocss_attributify_shortcuts_shorthands_directives_and_dom_codegen() {
    let src = r#"
<state>
active: bool = true
</state>
<style>
@unocss preflights;
.uno-title {
    --at-apply: c-sky-400 fw-bold op-90;
    border-color: theme('colors.sky.400');
}
@screen md {
    .uno-grid { gap: theme('spacing.6'); }
}
</style>
<div flex items-center bg-slate-900/80 bg="slate-900 hover:slate-800" p="x-4 y-2" border="~ slate-700 rounded-xl">
  <button class={active ? "uno-btn hover:(bg-sky-500 text-white)" : "pa-4 c-slate-300 op-70 fw-medium rd-lg lt-md:hidden hocus:text-sky-300 un-flex p-6!"}>Action</button>
  <input type="text" size="20" placeholder="Safe HTML attrs" />
</div>
"#;
    let comp = parse_component(src).expect("parse unocss component");
    let mut uno_cfg = UnoCssConfig::default();
    uno_cfg.dark_mode = "class".to_string();
    uno_cfg.explicit = true;
    uno_cfg.shortcuts = vec![
        ("pill".to_string(), "px-3 py-1 rounded-full".to_string()),
        ("uno-btn".to_string(), "pill bg-slate-800 text-white".to_string()),
    ];

    let mut codegen = JsCodegen::new(&comp, "uno-test");
    let out = codegen
        .generate_with_styles(&TailwindConfig::default(), &uno_cfg, None)
        .expect("generate unocss output");

    // JS runtime class attributes have expanded variant groups so browser selectors match
    assert!(
        out.js.contains("hover:bg-sky-500 hover:text-white"),
        "dynamic class expr variant groups must expand in JS, got:\n{}",
        out.js
    );

    // Directives: @unocss preflights + --at-apply + theme() + @screen md
    assert!(out.html.contains("@layer base"));
    assert!(out.html.contains("color: rgb(56 189 248);"));
    assert!(out.html.contains("font-weight: 700;"));
    assert!(out.html.contains("opacity: 0.9;"));
    assert!(out.html.contains("border-color: rgb(56 189 248);"));
    assert!(out.html.contains("@media (min-width: 768px)"));
    assert!(out.html.contains("gap: 1.5rem;"));

    // Attributify boolean + valueless with slash + grouped selectors
    assert!(out.html.contains("[flex] { display: flex; }"));
    assert!(out.html.contains("[items-center] { align-items: center; }"));
    assert!(out.html.contains("[bg-slate-900\\/80] { background-color: rgb(15 23 42 / 0.8); }"));
    assert!(out.html.contains("[bg~=\"slate-900\"] { background-color: rgb(15 23 42); }"));
    assert!(out.html.contains("[bg~=\"hover:slate-800\"]:hover { background-color: rgb(30 41 59); }"));
    assert!(out.html.contains("[p~=\"x-4\"] { padding-left: 1rem; padding-right: 1rem; }"));
    assert!(out.html.contains("[border~=\"~\"]"));
    assert!(out.html.contains("[border~=\"rounded-xl\"] { border-radius: 0.75rem; }"));

    // Nested shortcut rule ordering (emitted BEFORE utilities so utility override wins)
    let shortcut_pos = out.html.find(".uno-btn { padding-left: 0.75rem;").expect("shortcut padding");
    let util_pos = out.html.find(".hover\\:bg-sky-500:hover").expect("expanded utility");
    assert!(shortcut_pos < util_pos, "shortcuts must precede utility rules");

    // Shorthands, lt-md, hocus, un- prefix, trailing ! important
    assert!(out.html.contains(".pa-4 { padding: 1rem; }"));
    assert!(out.html.contains(".c-slate-300 { color: rgb(203 213 225); }"));
    assert!(out.html.contains(".op-70 { opacity: 0.7; }"));
    assert!(out.html.contains(".fw-medium { font-weight: 500; }"));
    assert!(out.html.contains(".rd-lg { border-radius: 0.5rem; }"));
    assert!(out.html.contains("@media (max-width: 767.9px)"));
    assert!(out.html.contains(".lt-md\\:hidden { display: none; }"));
    assert!(out.html.contains(".hocus\\:text-sky-300:is(:hover,:focus)"));
    assert!(out.html.contains(".un-flex { display: flex; }"));
    assert!(out.html.contains(".p-6\\! { padding: 1.5rem !important; }"));

    // Standard <input type="text" size="20" placeholder="..."> must NOT trigger attributify rules
    assert!(!out.html.contains("[size~=\"20\"]"));
    assert!(!out.html.contains("[type~=\"text\"]"));
    assert!(!out.html.contains("[placeholder~="));
}

// =========================================================================
// 9. Svelte-Parity Reactivity, Directives & Python Async RPC Tests
// =========================================================================

#[test]
fn test_svelte_reactivity_derived_events_else_if_and_each_index() {
    let src = r#"
<script>
let count = 1;
let items = ["alpha", "beta"];
$: doubled = count * 2;
$: label = doubled > 4 ? "high" : "low";
function increment(step = 1) {
    count += step;
}
const resetCount = () => {
    count = 0;
};
function logEvent(e) {
    count += e ? 1 : 0;
}
</script>

<style lang="css">
.title { color: #38bdf8; }
</style>
<style>
.sub { color: #94a3b8; }
</style>

<main>
  <h1 class="title">{label}: {doubled}</h1>
  <button on:click={increment}>+1</button>
  <button on:click={logEvent}>Event</button>
  <button onclick={() => increment(3)}>+3</button>
  <button on:click|once={resetCount}>Reset</button>
  <form on:submit|preventDefault={increment(2)}>
    <button type="submit">Go</button>
  </form>
  {#if count > 5}
    <p>gt5</p>
  {:else if count > 2}
    <p>gt2</p>
  {:else}
    <p>le2</p>
  {/if}
  {#each items as item, idx (item)}
    <span>{idx}:{item}</span>
  {/each}
</main>
"#;
    let comp = parse_component(src).expect("parse svelte component");
    assert_eq!(comp.derived.len(), 2);
    assert_eq!(comp.derived[0].name, "doubled");
    assert!(comp.styles.contains(".title") && comp.styles.contains(".sub"));

    let cfg = parse_app_toml("[app]\nmode = \"python\"\n").unwrap();
    let sem = analyze(comp.clone(), &cfg).expect("semantic validation passes");
    assert!(sem.state_names.contains_key("doubled"));
    assert!(sem.func_names.contains("increment"));
    assert!(sem.func_names.contains("resetCount"));

    let mut codegen = JsCodegen::new(&comp, "svelte-parity");
    let out = codegen.generate();

    // Derived recalculation emitted inside __recompute_derived + update()
    assert!(out.js.contains("state.doubled = state.count * 2;"));
    assert!(out.js.contains("state.label = state.doubled > 4 ? \"high\" : \"low\";"));
    assert!(out.js.contains("__recompute_derived();"));

    // Client <script> state rewrites + update call inside increment/resetCount
    assert!(out.js.contains("state.count += step;"));
    assert!(out.js.contains("if (typeof update === \"function\") update();"));

    // Event bindings: bare fn (with default vs explicit param), arrow fn, modifiers, and once option
    assert!(out.js.contains("addEventListener(\"click\", function(event) { increment(); update(); })"));
    assert!(out.js.contains("addEventListener(\"click\", function(event) { logEvent(event); update(); })"));
    assert!(out.js.contains("(() => increment(3))(event); update();"));
    assert!(out.js.contains("{ once: true }"));
    assert!(out.js.contains("event.preventDefault();"));

    // {:else if} + {#each items as item, idx} loop vars must NOT be prefixed with state.
    assert!(out.js.contains("const item = __list[__idx];"));
    assert!(out.js.contains("const idx = __idx;"));
    assert!(out.js.contains("__setNodeText(") && out.js.contains(", idx);"));
    assert!(out.js.contains(", item);"));
    assert!(!out.js.contains("state.item)") && !out.js.contains("state.item."));
    assert!(!out.js.contains("state.idx"));

    // Semantic check catches unknown template expression `{unknown_var}`
    let bad = parse_component("<state>\nx: i32 = 1\n</state>\n<p>{unknown_var}</p>").unwrap();
    assert_eq!(
        analyze(bad, &cfg).unwrap_err(),
        SemanticError::UnknownStateInExpression("unknown_var".to_string())
    );
}

#[test]
fn test_python_async_def_worker_and_event_await_and_minify() {
    // 1. Live Python `async def` coroutine worker execution
    let worker = generate_python_worker(
        "async def async_echo(name):\n    return f'Async {name}'\n",
        "",
    );
    let tmp = TempDir::new("async_py");
    let worker_path = tmp.path().join("worker.py");
    fs::write(&worker_path, &worker).unwrap();

    let mut child = Command::new("python3")
        .arg("-u")
        .arg(&worker_path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn python3");
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(br#"{"jsonrpc":"2.0","id":11,"method":"async_echo","params":["Svelte"]}"#)
            .unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }
    let mut stdout = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    std::io::BufRead::read_line(&mut stdout, &mut line).unwrap();
    let _ = child.kill();
    let _ = child.wait();
    assert!(line.contains(r#""result": "Async Svelte""#), "got: {}", line);

    // 2. JS event assignment automatically awaits direct RPC call while keeping .then() intact
    let src = r#"
<script lang="python">
def fetch_msg(q): return q
def chain_msg(q): return q
</script>
<state>
res: string = ""
</state>
<button click={res = fetch_msg("hi")}>Direct</button>
<button click={chain_msg("hi").then(r => { res = r; update(); })}>Chained</button>
"#;
    let comp = parse_component(src).unwrap();
    let mut codegen = JsCodegen::new(&comp, "rpc-await");
    let out = codegen.generate();
    assert!(
        out.js.contains("async function(event) { state.res = await fetch_msg(\"hi\"); update(); }"),
        "expected awaited RPC handler, got:\n{}",
        out.js
    );
    assert!(
        out.js.contains("chain_msg(\"hi\").then("),
        "expected chained .then() preserved without await, got:\n{}",
        out.js
    );

    // 3. Minify flag shrinks built output cleanly
    let min = JsCodegen::minify_output(out.clone());
    assert!(min.html.len() < out.html.len());
    assert!(min.js.len() < out.js.len());
    assert!(min.js.contains("await fetch_msg(\"hi\")"));
}


// =========================================================================
// 10. Multi-File Components, Props, Slots, Scoped CSS & Source Maps (v0.1.0)
// =========================================================================

#[test]
fn test_component_imports_props_and_slots_parsing() {
    let src = r#"
<script>
import Panel from './Panel.zvelte';
import Badge from "./components/Badge.zvelte";
export let title = "Dashboard";
export let requiredVal;
let { count = 0, tone = "sky" } = $props();
</script>

<Panel title={title}>
  <span slot="header">Header Slot</span>
  <Badge text={tone} />
  <p>{requiredVal} - {count}</p>
  <slot />
  <slot name="footer"><span>Default Footer</span></slot>
</Panel>
"#;
    let comp = parse_component(src).expect("parse component with imports/props/slots");
    assert_eq!(comp.imports.len(), 2);
    assert_eq!(comp.imports[0].name, "Panel");
    assert_eq!(comp.imports[0].path, "./Panel.zvelte");
    assert_eq!(comp.imports[1].name, "Badge");
    assert_eq!(comp.imports[1].path, "./components/Badge.zvelte");

    assert_eq!(comp.props.len(), 4);
    assert_eq!(comp.props[0].name, "title");
    assert_eq!(comp.props[0].default_value.as_deref(), Some("\"Dashboard\""));
    assert_eq!(comp.props[1].name, "requiredVal");
    assert_eq!(comp.props[1].default_value, None);
    assert_eq!(comp.props[2].name, "count");
    assert_eq!(comp.props[2].default_value.as_deref(), Some("0"));
    assert_eq!(comp.props[3].name, "tone");
    assert_eq!(comp.props[3].default_value.as_deref(), Some("\"sky\""));

    let panel_node = &comp.root_nodes[0];
    let slots: Vec<_> = panel_node
        .children
        .iter()
        .filter(|n| n.node_type == NodeType::Slot)
        .collect();
    assert_eq!(slots.len(), 2);
    assert_eq!(slots[0].content, "");
    assert_eq!(slots[1].content, "footer");
    assert_eq!(slots[1].children.len(), 1);

    // Semantic analysis rejects unknown PascalCase tag without an import
    let bad_src = "<UnknownWidget title=\"x\" />";
    let bad_comp = parse_component(bad_src).unwrap();
    let cfg = parse_app_toml("[app]\nmode = \"python\"\n").unwrap();
    assert_eq!(
        analyze(bad_comp, &cfg).unwrap_err(),
        SemanticError::UnknownComponent("UnknownWidget".to_string())
    );
}

#[test]
fn test_component_graph_loading_transitive_and_cycle_detection() {
    // 1. Transitive graph deduplication (Root -> Panel -> Badge, and Root -> Badge)
    let tmp = TempDir::new("comp_graph");
    fs::create_dir_all(tmp.path().join("components")).unwrap();
    fs::write(
        tmp.path().join("components/Badge.zvelte"),
        "<script>export let label = 'ok';</script><span>{label}</span>",
    )
    .unwrap();
    fs::write(
        tmp.path().join("components/Panel.zvelte"),
        "<script>import Badge from './Badge.zvelte';</script><div><Badge label=\"inner\" /><slot /></div>",
    )
    .unwrap();
    fs::write(
        tmp.path().join("app.zvelte"),
        "<script>import Panel from './components/Panel.zvelte';\nimport Badge from './components/Badge.zvelte';</script><Panel><Badge label=\"outer\" /></Panel>",
    )
    .unwrap();

    let graph = load_component_graph(tmp.path(), "app.zvelte").expect("transitive graph loads");
    assert_eq!(graph.components.len(), 3, "Badge should be deduplicated once");
    assert_eq!(graph.watch_paths().len(), 3);
    assert_eq!(graph.components[0].child_imports.len(), 2);

    // 2. Circular import cycle detection (A -> B -> A)
    let cyc = TempDir::new("comp_cycle");
    fs::write(cyc.path().join("app.zvelte"), "<script>import B from './B.zvelte';</script><B />").unwrap();
    fs::write(cyc.path().join("B.zvelte"), "<script>import A from './app.zvelte';</script><A />").unwrap();
    let err = load_component_graph(cyc.path(), "app.zvelte").unwrap_err();
    assert!(err.contains("circular component import detected"), "got: {}", err);

    // 3. Missing imported file returns clear error
    let miss = TempDir::new("comp_missing");
    fs::write(miss.path().join("app.zvelte"), "<script>import Ghost from './Ghost.zvelte';</script><Ghost />").unwrap();
    let miss_err = load_component_graph(miss.path(), "app.zvelte").unwrap_err();
    assert!(miss_err.contains("imported component not found"), "got: {}", miss_err);
}

#[test]
fn test_component_scoped_css_isolation_and_global_opt_out() {
    let scope_a = compute_scope_attr("components/CardA.zvelte");
    let scope_b = compute_scope_attr("components/CardB.zvelte");
    assert_ne!(scope_a, scope_b);
    assert!(scope_a.starts_with("data-zv-") && scope_a.len() == 14);

    let css = r#"
:root { --bg: #000; }
body { margin: 0; }
* { box-sizing: border-box; }
.card { border: 1px solid #38bdf8; }
.btn:hover, .link::before { opacity: 0.85; }
:global(.dark) .item { color: #fff; }
@keyframes pulseOpacity { from { opacity: 0.4; } to { opacity: 1; } }
@media (min-width: 768px) {
  .card { padding: 1.5rem; }
}
"#;
    let scoped = scope_component_css(css, &scope_a);
    let attr_sel = format!("[{}]", scope_a);

    // Local classes scoped cleanly (preserving pseudo-elements & pseudo-classes after attribute)
    assert!(scoped.contains(&format!(".card{} {{", attr_sel)), "scoped:\n{}", scoped);
    assert!(scoped.contains(&format!(".btn{}:hover", attr_sel)), "scoped:\n{}", scoped);
    assert!(scoped.contains(&format!(".link{}::before", attr_sel)), "scoped:\n{}", scoped);

    // Global roots and keyframes untouched
    assert!(scoped.contains(":root {"));
    assert!(scoped.contains("body {"));
    assert!(scoped.contains("* {"));
    assert!(scoped.contains("@keyframes pulseOpacity"));
    assert!(!scoped.contains(&format!("from{}", attr_sel)));

    // :global(.dark) unwrapped without scope attribute, while trailing .item gets scoped
    assert!(scoped.contains(&format!(".dark .item{} {{", attr_sel)), "scoped:\n{}", scoped);

    // @media recursively scopes inner rule
    assert!(scoped.contains("@media (min-width: 768px)"));
    assert!(scoped.matches(&format!(".card{}", attr_sel)).count() == 2);
}

#[test]
fn test_two_way_prop_binding_slots_and_ecmascript_source_map_v3() {
    let tmp = TempDir::new("sm_bind");
    fs::create_dir_all(tmp.path().join("components")).unwrap();
    fs::write(
        tmp.path().join("app.toml"),
        "[project]\nname = \"sm-app\"\n\n[app]\nmode = \"python\"\n\n[build]\noutput = \"dist\"\ncache = \".zvelte\"\nsource_maps = true\n",
    )
    .unwrap();
    fs::write(
        tmp.path().join("components/Stepper.zvelte"),
        "<script>\nexport let value = 0;\n</script>\n<style>\n.step { color: #38bdf8; }\n</style>\n<div class=\"step\"><button click={value += 1}>{value}</button><slot /></div>\n",
    )
    .unwrap();
    fs::write(
        tmp.path().join("app.zvelte"),
        "<script>\nimport Stepper from './components/Stepper.zvelte';\nlet parentVal = 5;\n</script>\n<style>\n.step { color: #f43f5e; }\n</style>\n<Stepper bind:value={parentVal}><span>Slotted Content</span></Stepper>\n<p>{parentVal}</p>\n",
    )
    .unwrap();

    let res = build_project(tmp.path(), "dist").expect("build with source maps");
    assert_eq!(res.component_count, 2);
    assert!(res.source_map_bytes > 0);

    let js = fs::read_to_string(tmp.path().join("dist/app.js")).unwrap();
    let html = fs::read_to_string(tmp.path().join("dist/index.html")).unwrap();
    let map = fs::read_to_string(tmp.path().join("dist/app.js.map")).unwrap();

    // Two-way bindings, child factory, slot helper, cleanup hook, and sourceMappingURL
    assert!(js.contains("function __comp_1("));
    assert!(js.contains("__syncing_props"));
    assert!(js.contains("__bindings"));
    assert!(js.contains("__slots"));
    assert!(js.contains("__clear_scope"));
    assert!(js.contains("//# sourceMappingURL=app.js.map"));

    // Both parent and child .step rules get distinct scope attributes in HTML
    let root_scope = compute_scope_attr("app.zvelte");
    let child_scope = compute_scope_attr("components/Stepper.zvelte");
    assert_ne!(root_scope, child_scope);
    assert!(html.contains(&format!(".step[{}]", root_scope)));
    assert!(html.contains(&format!(".step[{}]", child_scope)));

    // Source Map v3 JSON fields & multi-file source list
    assert!(map.contains("\"version\": 3"));
    assert!(map.contains("\"file\": \"app.js\""));
    assert!(map.contains("\"sources\": [\"app.zvelte\", \"components/Stepper.zvelte\"]"));
    assert!(map.contains("\"sourcesContent\": ["));
    assert!(map.contains("\"mappings\": \""));

    // source_maps = false suppresses dist/app.js.map and sourceMappingURL
    fs::write(
        tmp.path().join("app.toml"),
        "[project]\nname = \"sm-app\"\n\n[app]\nmode = \"python\"\n\n[build]\noutput = \"dist\"\ncache = \".zvelte\"\nsource_maps = false\n",
    )
    .unwrap();
    let res_no_map = build_project(tmp.path(), "dist").expect("build without source maps");
    assert_eq!(res_no_map.source_map_bytes, 0);
    assert!(!tmp.path().join("dist/app.js.map").exists());
    let js_no_map = fs::read_to_string(tmp.path().join("dist/app.js")).unwrap();
    assert!(!js_no_map.contains("sourceMappingURL"));
}

#[test]
fn test_devserver_serves_source_map_and_watches_child_component() {
    let tmp = TempDir::new("dev_comp_watch");
    fs::create_dir_all(tmp.path().join("components")).unwrap();
    fs::write(
        tmp.path().join("app.toml"),
        "[project]\nname = \"watch-comp\"\n\n[app]\nmode = \"python\"\n\n[build]\noutput = \"dist\"\ncache = \".zvelte\"\nsource_maps = true\n",
    )
    .unwrap();
    fs::write(
        tmp.path().join("components/Tile.zvelte"),
        "<script>export let label = 'TileV1';</script><div>{label}:TileBodyV1</div>",
    )
    .unwrap();
    fs::write(
        tmp.path().join("app.zvelte"),
        "<script>import Tile from './components/Tile.zvelte';</script><Tile label=\"Demo\" />",
    )
    .unwrap();

    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let proj_clone = tmp.path().to_path_buf();
    let handle = thread::spawn(move || {
        let mut srv = DevServer::new(&proj_clone, "127.0.0.1", port).expect("bind server");
        srv.serve(Some(5)).expect("serve 5 requests");
    });

    let mut connected = None;
    for _ in 0..50 {
        if let Ok(s) = TcpStream::connect(format!("127.0.0.1:{}", port)) {
            connected = Some(s);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    // 1. Initial version == 1
    {
        let mut s = connected.expect("connect to dev server");
        s.write_all(b"GET /__zvelte_version HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.trim_end().ends_with("1"), "got: {}", resp);
    }

    // 2. GET /app.js.map serves valid v3 source map JSON
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /app.js.map HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "got: {}", resp);
        assert!(resp.contains("\"version\": 3"));
        assert!(resp.contains("components/Tile.zvelte"));
    }

    // 3. Edit imported child Tile.zvelte -> triggers multi-file hot rebuild
    thread::sleep(Duration::from_millis(50));
    fs::write(
        tmp.path().join("components/Tile.zvelte"),
        "<script>export let label = 'TileV2';</script><div>{label}:TileBodyV2</div>",
    )
    .unwrap();
    thread::sleep(Duration::from_millis(300));

    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /__zvelte_version HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.trim_end().ends_with("2"), "expected version 2 after child edit, got: {}", resp);
    }

    // Dev boot data carries static text independently of the cached JS.
    for (path, needle) in [("/", "TileBodyV2"), ("/app.js", "TileV2")] {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        write!(s, "GET {path} HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.contains(needle), "expected {needle} in {path}");
    }

    handle.join().expect("server thread finishes after 5 requests");
}


// =========================================================================
// 11. v0.2.0 — {@html}, {#await}, Lifecycle Hooks, Actions, Transitions, SSE & WASM
// =========================================================================

#[test]
fn test_v020_raw_html_xss_and_url_sanitization() {
    let src = r#"
<script>
let htmlBody = "<b>Safe</b>";
let dynamicUrl = "javascript:alert(1)";
</script>
<div>
  {@html htmlBody}
  <a href="javascript:evil()">StaticBad</a>
  <a href={dynamicUrl}>DynBad</a>
  <a href="https://zvelte.dev">SafeLink</a>
</div>
"#;
    let comp = parse_component(src).expect("parse @html and url links");
    let cfg = parse_app_toml("[app]\nmode = \"python\"\n").unwrap();
    assert!(analyze(comp.clone(), &cfg).is_ok());

    let mut codegen = JsCodegen::new(&comp, "xss-test");
    let out = codegen.generate();
    assert!(out.js.contains("__sanitizeHtml(state.htmlBody)"));
    assert!(out.js.contains("__safeUrl(state.dynamicUrl)"));
    assert!(out.js.contains("\"#blocked\""));
    assert!(!out.js.contains("setAttribute(\"href\", \"javascript:evil()\")"));
    assert!(out.js.contains("setAttribute(\"href\", \"https://zvelte.dev\")"));

    // Undeclared identifier inside `{@html ...}` fails semantic validation
    let bad = parse_component("<div>{@html missing_html}</div>").unwrap();
    assert_eq!(
        analyze(bad, &cfg).unwrap_err(),
        SemanticError::UnknownStateInExpression("missing_html".to_string())
    );
}

#[test]
fn test_v020_await_blocks_and_semantic_scoping() {
    let src = r#"
<script>
let task = Promise.resolve(42);
</script>
<div>
  {#await task}
    <span>Loading...</span>
  {:then value}
    <span>Done:{value}</span>
  {:catch err}
    <span>Err:{err}</span>
  {/await}
  {#await task then quick}
    <b>{quick}</b>
  {/await}
</div>
"#;
    let comp = parse_component(src).expect("parse full and shorthand #await");
    let awaits: Vec<_> = comp.root_nodes[0]
        .children
        .iter()
        .filter(|n| n.node_type == NodeType::AwaitBlock)
        .collect();
    assert_eq!(awaits.len(), 2);
    assert_eq!(awaits[0].then_binding.as_deref(), Some("value"));
    assert_eq!(awaits[0].catch_binding.as_deref(), Some("err"));
    assert_eq!(awaits[1].then_binding.as_deref(), Some("quick"));

    let cfg = parse_app_toml("[app]\nmode = \"python\"\n").unwrap();
    assert!(analyze(comp.clone(), &cfg).is_ok());

    let mut codegen = JsCodegen::new(&comp, "await-test");
    let out = codegen.generate();
    assert!(out.js.contains("const value = __resolved_val;"));
    assert!(out.js.contains("const err = __rejected_err;"));
    assert!(out.js.contains("_render_pending()"));
    assert!(out.js.contains("__my_tok ==="));

    // `{value}` must NOT leak outside `{/await}` scope
    let leak = parse_component("<script>let p = Promise.resolve(1);</script>{#await p then value}{value}{/await}<p>{value}</p>").unwrap();
    assert_eq!(
        analyze(leak, &cfg).unwrap_err(),
        SemanticError::UnknownStateInExpression("value".to_string())
    );

    // Invalid empty/unterminated await fails cleanly
    assert_eq!(
        parse_component("{#await p}<span>x</span>").unwrap_err(),
        ParseError::UnterminatedAwaitBlock
    );
    assert!(matches!(
        parse_component("{#await}x{/await}").unwrap_err(),
        ParseError::InvalidAwaitSyntax(_)
    ));
}

#[test]
fn test_v020_lifecycle_effects_actions_and_transitions() {
    let src = r#"
<script>
import { onMount, onDestroy } from 'zvelte';
let count = 1;
let hits = 0;
function myTooltip(node, text) {
  return { update(next) {}, destroy() {} };
}
$: {
  hits += count;
}
onMount(() => {
  count += 1;
  return () => { hits = 0; };
});
onDestroy(() => {
  hits = -1;
});
</script>
<div use:myTooltip={count} transition:fade={{ duration: 180 }} in:fly={{ y: 12 }} out:scale>
  <p>{count}:{hits}</p>
</div>
"#;
    let comp = parse_component(src).expect("parse lifecycle, effects, actions, transitions");
    assert_eq!(comp.effects.len(), 1);
    assert_eq!(comp.root_nodes[0].actions.len(), 1);
    assert_eq!(comp.root_nodes[0].actions[0].name, "myTooltip");
    assert_eq!(comp.root_nodes[0].transitions.len(), 3);

    let cfg = parse_app_toml("[app]\nmode = \"python\"\n").unwrap();
    assert!(analyze(comp.clone(), &cfg).is_ok());

    // Undeclared action fails check cleanly
    let bad_act = parse_component("<div use:missingAction>x</div>").unwrap();
    assert_eq!(
        analyze(bad_act, &cfg).unwrap_err(),
        SemanticError::UnknownStateInEvent("missingAction".to_string())
    );

    let mut codegen = JsCodegen::new(&comp, "life-test");
    let out = codegen.generate();
    assert!(out.js.contains("function onMount(fn)"));
    assert!(out.js.contains("function onDestroy(fn)"));
    assert!(out.js.contains("function $effect(fn)"));
    assert!(out.js.contains("__flush_post_mounts();"));
    assert!(out.js.contains("myTooltip("));
    assert!(out.js.contains("__zvelte_transition("));
    assert!(out.js.contains("data-zvelte-transition"));
}

#[test]
fn test_v020_python_sse_streaming_worker_and_devserver() {
    // 1. Live Python sync + async generator worker output over stdio protocol
    let py_code = r#"
def gen_sync(n):
    for i in range(n):
        yield f"s{i}"

async def gen_async(tag):
    for part in ("a", "b"):
        yield f"{tag}:{part}"
"#;
    let worker = generate_python_worker(py_code, "");
    let tmp = TempDir::new("sse_py");
    let wpath = tmp.path().join("worker.py");
    fs::write(&wpath, &worker).unwrap();

    let mut child = Command::new("python3")
        .arg("-u")
        .arg(&wpath)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("spawn python3 sse worker");
    {
        let stdin = child.stdin.as_mut().unwrap();
        stdin
            .write_all(br#"{"id":1,"method":"gen_sync","params":[3],"stream":true}"#)
            .unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin
            .write_all(br#"{"id":2,"method":"gen_async","params":["k"],"stream":true}"#)
            .unwrap();
        stdin.write_all(b"\n").unwrap();
        stdin.flush().unwrap();
    }
    let mut reader = std::io::BufReader::new(child.stdout.take().unwrap());
    let mut collected = Vec::new();
    for _ in 0..7 {
        let mut l = String::new();
        std::io::BufRead::read_line(&mut reader, &mut l).unwrap();
        collected.push(l);
    }
    let _ = child.kill();
    let _ = child.wait();
    let joined = collected.join("");
    assert!(joined.contains(r#""chunk": "s0""#));
    assert!(joined.contains(r#""chunk": "s2""#));
    assert!(joined.contains(r#""done": true"#));
    assert!(joined.contains(r#""chunk": "k:a""#));
    assert!(joined.contains(r#""chunk": "k:b""#));

    // 2. End-to-end DevServer SSE (`POST /api/rpc/stream`) + WebAssembly (`GET /app.wasm`)
    let proj = TempDir::new("dev_sse_wasm");
    fs::write(
        proj.path().join("app.toml"),
        "[project]\nname = \"sse-wasm\"\n\n[app]\nmode = \"hybrid\"\n",
    )
    .unwrap();
    fs::write(
        proj.path().join("app.zvelte"),
        r#"<script lang="python" context="server">
def stream_words(word):
    for p in ["hi-", word]:
        yield p
</script>
<script lang="rust" context="wasm">
pub extern "C" fn add_wasm(a: i32, b: i32) -> i32 {
    a + b
}
</script>
<p>{add_wasm(2, 3)}</p>
"#,
    )
    .unwrap();

    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let proj_clone = proj.path().to_path_buf();
    let handle = thread::spawn(move || {
        let mut srv = DevServer::new(&proj_clone, "127.0.0.1", port).expect("bind server");
        srv.serve(Some(2)).expect("serve 2 requests");
    });

    let mut conn = None;
    for _ in 0..50 {
        if let Ok(s) = TcpStream::connect(format!("127.0.0.1:{}", port)) {
            conn = Some(s);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    // Request 1: SSE stream endpoint
    {
        let mut s = conn.expect("connect to DevServer");
        let body = r#"{"method":"stream_words","params":["zvelte"]}"#;
        let req = format!(
            "POST /api/rpc/stream HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
            body.len(),
            body
        );
        s.write_all(req.as_bytes()).unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "got: {}", resp);
        assert!(resp.contains("text/event-stream"), "got: {}", resp);
        assert!(resp.contains(r#"data: {"chunk": "hi-"}"#), "got: {}", resp);
        assert!(resp.contains(r#"data: {"chunk": "zvelte"}"#), "got: {}", resp);
        assert!(resp.contains(r#"data: {"done": true}"#), "got: {}", resp);
    }

    // Request 2: GET /app.wasm serves binary wasm module
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /app.wasm HTTP/1.1\r\nHost: localhost\r\n\r\n").unwrap();
        let mut raw = Vec::new();
        s.read_to_end(&mut raw).unwrap();
        let hdr_end = raw.windows(4).position(|w| w == b"\r\n\r\n").unwrap();
        let hdr = String::from_utf8_lossy(&raw[..hdr_end]);
        let body = &raw[hdr_end + 4..];
        assert!(hdr.contains("application/wasm"));
        assert!(body.starts_with(b"\0asm\x01\0\0\0"));
    }

    handle.join().expect("server thread finishes");
}

#[test]
fn test_v020_wasm_compiler_ops_and_asset_hashing() {
    let rust_wasm = r#"
#[no_mangle]
pub extern "C" fn fib(n: i32) -> i32 {
    if n <= 1 { n } else { fib(n - 1) + fib(n - 2) }
}
pub extern "C" fn loop_sum(n: i32) -> i32 {
    let mut s: i32 = 0;
    let mut i: i32 = 1;
    while i <= n {
        s += i;
        i += 1;
    }
    s
}
pub extern "C" fn scale_f64(a: i32, f: f64) -> f64 {
    (a as f64) * f
}
"#;
    let wasm_out = compile_wasm_module(rust_wasm, None).expect("compile wasm module");
    assert_eq!(wasm_out.exported_functions.len(), 3);
    assert!(wasm_out.wasm_bytes.starts_with(b"\0asm\x01\0\0\0"));

    // Verify content-hashed build and cleanup when disabled
    let tmp = TempDir::new("asset_hash");
    fs::write(
        tmp.path().join("app.toml"),
        "[project]\nname = \"hash-app\"\n\n[app]\nmode = \"rust\"\nrenderer = \"wasm\"\n\n[build]\noutput = \"dist\"\nsource_maps = true\nasset_hashing = true\n",
    )
    .unwrap();
    fs::write(
        tmp.path().join("app.zvelte"),
        &format!("<script lang=\"rust\" context=\"wasm\">\n{}\n</script>\n<p>{{fib(7)}}</p>\n", rust_wasm),
    )
    .unwrap();

    let res1 = build_project(tmp.path(), "dist").expect("hashed wasm build");
    assert!(res1.wasm_bytes > 0);
    assert!(res1.js_filename.starts_with("app.") && res1.js_filename != "app.js");
    assert!(tmp.path().join("dist").join(&res1.js_filename).exists());
    assert!(tmp.path().join("dist").join(format!("{}.map", res1.js_filename)).exists());
    assert!(!tmp.path().join("dist/app.js").exists());

    // Toggle asset_hashing = false -> removes stale hashed asset cleanly
    fs::write(
        tmp.path().join("app.toml"),
        "[project]\nname = \"hash-app\"\n\n[app]\nmode = \"rust\"\nrenderer = \"wasm\"\n\n[build]\noutput = \"dist\"\nsource_maps = true\nasset_hashing = false\n",
    )
    .unwrap();
    let res2 = build_project(tmp.path(), "dist").expect("unhashed wasm build");
    assert_eq!(res2.js_filename, "app.js");
    assert!(!tmp.path().join("dist").join(&res1.js_filename).exists());
    assert!(tmp.path().join("dist/app.js").exists());
}


// =========================================================================
// 12. v0.3.0 — Client Router, SSR/SSG Multi-Page Build, WebSocket RPC & Minifier
// =========================================================================

#[test]
fn test_v030_routing_toml_parser_and_route_matching() {
    let cfg = parse_app_toml(
        r#"
[project]
name = "routed-app"

[routing]
enabled = true
mode = "hash"
base = "/app"
prerender = ["/", "/about", "/posts/hello-world"]

[build]
output = "dist"
ssr = true
minify = true
"#,
    )
    .expect("parse routing & ssr config");

    assert!(cfg.routing.enabled);
    assert_eq!(cfg.routing.mode, "hash");
    assert_eq!(cfg.routing.base, "/app");
    assert_eq!(
        cfg.routing.prerender,
        vec!["/", "/about", "/posts/hello-world"]
    );
    assert!(cfg.build.ssr);
    assert!(cfg.build.minify);

    // `[ssr]` convenience section alias
    let cfg_alias = parse_app_toml(
        r#"
[ssr]
enabled = true
routes = ["/", "/docs/intro"]
"#,
    )
    .expect("parse [ssr] alias");
    assert!(cfg_alias.build.ssr);
    assert_eq!(cfg_alias.routing.prerender, vec!["/", "/docs/intro"]);

    // Invalid routing mode fails cleanly
    let bad = parse_app_toml("[routing]\nmode = \"invalid_mode\"\n");
    assert!(matches!(bad, Err(TomlError::InvalidValue(_))));

    // Route pattern matcher checks
    assert_eq!(match_route_pattern("/", "/").unwrap().len(), 0);
    assert!(match_route_pattern("/", "/about").is_none());
    assert_eq!(match_route_pattern("/about", "/about/").unwrap().len(), 0);

    let slug_params = match_route_pattern("/posts/[slug]", "/posts/rust%20core").unwrap();
    assert_eq!(slug_params.get("slug").map(String::as_str), Some("rust core"));

    let colon_params = match_route_pattern("/users/:id/settings", "/users/42/settings").unwrap();
    assert_eq!(colon_params.get("id").map(String::as_str), Some("42"));
    assert!(match_route_pattern("/users/:id/settings", "/users/42").is_none());

    let rest_params = match_route_pattern("/docs/[...path]", "/docs/api/v3/router").unwrap();
    assert_eq!(rest_params.get("path").map(String::as_str), Some("api/v3/router"));

    assert!(match_route_pattern("*", "/anything/at/all").is_some());
}

#[test]
fn test_v030_client_router_link_route_switch_and_codegen() {
    let src = r#"
<script>
let greeting = "Hello Router";
function goPost() {
  navigate("/posts/hello");
}
</script>
<nav>
  <Link to="/" class="lnk">Home</Link>
  <Link to="/posts/hello">Post</Link>
  <button on:click={goPost}>Go</button>
</nav>
<Router>
  <Route path="/"><h1>{greeting}</h1></Route>
  <Route path="/posts/[slug]"><h2>Post: {$params.slug} ({$route.path})</h2></Route>
  <Route path="*"><p>Not found: {$route.path}</p></Route>
</Router>
"#;
    let comp = parse_component(src).expect("parse router component");
    let cfg = parse_app_toml("[app]\nmode = \"python\"\n").unwrap();
    assert!(analyze(comp.clone(), &cfg).is_ok());

    assert!(JsCodegen::component_uses_routing(&comp));

    let mut codegen = JsCodegen::new(&comp, "router-test");
    let out = codegen.generate();
    assert!(out.js.contains("function __matchRoute("));
    assert!(out.js.contains("function navigate("));
    assert!(out.js.contains("window.addEventListener(\"popstate\""));
    assert!(out.js.contains("event.preventDefault(); navigate("));
    assert!(out.js.contains("__rtkey"));
    assert!(out.js.contains("$params.slug"));
    assert!(out.js.contains("$route.path"));

    // Non-built-in capitalized tag still fails semantic validation
    let bad = parse_component("<div><MissingWidget /></div>").unwrap();
    assert_eq!(
        analyze(bad, &cfg).unwrap_err(),
        SemanticError::UnknownComponent("MissingWidget".to_string())
    );
}

#[test]
fn test_v030_ssr_and_multi_page_ssg_prerendering() {
    let tmp = TempDir::new("ssr_ssg");
    fs::create_dir_all(tmp.path().join("components")).unwrap();
    fs::write(
        tmp.path().join("app.toml"),
        r#"
[project]
name = "ssr-site"

[routing]
enabled = true
mode = "history"
prerender = ["/", "/about", "/posts/hello-world"]

[build]
output = "dist"
ssr = true
minify = false
"#,
    )
    .unwrap();
    fs::write(
        tmp.path().join("components/Banner.zvelte"),
        r#"<script>
export let label = "Default";
</script>
<div class="banner"><b>{label}</b>: <slot>FallbackSlot</slot></div>
<style>
.banner { padding: 8px; }
</style>
"#,
    )
    .unwrap();
    fs::write(
        tmp.path().join("app.zvelte"),
        r#"<script>
import Banner from './components/Banner.zvelte';
let items = ["Alpha", "Beta"];
let showExtra = true;
let rawMarkup = "<em>Trusted</em><scr" + "ipt>alert(1)</scr" + "ipt><img src=x onerror=evil()>";
</script>
<Banner label="Site"><span>Slotted Body</span></Banner>
<Router>
  <Route path="/">
    <h1>Home Page</h1>
    {#if showExtra}
      <ul>
        {#each items as item}
          <li>{item}</li>
        {/each}
      </ul>
    {/if}
    <div>{@html rawMarkup}</div>
  </Route>
  <Route path="/about">
    <h1>About Us</h1>
  </Route>
  <Route path="/posts/[slug]">
    <h1>Post: {$params.slug}</h1>
    <p>Path is {$route.path}</p>
  </Route>
</Router>
<style>
h1 { font-weight: 700; }
</style>
"#,
    )
    .unwrap();

    // Direct SSR graph test
    let graph = load_component_graph(tmp.path(), "app.zvelte").expect("load graph");
    let post_ssr = render_graph_ssr(&graph, "/posts/hello-world", false);
    assert!(post_ssr.contains("Post: hello-world"));
    assert!(post_ssr.contains("Path is /posts/hello-world"));
    assert!(post_ssr.contains("Slotted Body"));
    assert!(post_ssr.contains("data-zv-"));
    assert!(!post_ssr.contains("Home Page"));

    // Full multi-page build
    let res = build_project(tmp.path(), "dist").expect("build ssr/ssg");
    assert!(res.uses_routing);
    assert_eq!(res.ssr_pages, 3);

    let root_html = fs::read_to_string(tmp.path().join("dist/index.html")).unwrap();
    assert!(root_html.contains("data-zvelte-ssr=\"true\""));
    assert!(root_html.contains("<h1>Home Page</h1>") || root_html.contains("Home Page"));
    assert!(root_html.contains("Alpha"));
    assert!(root_html.contains("Beta"));
    assert!(root_html.contains("<em>Trusted</em>"));
    assert!(!root_html.contains("<script>alert(1)</script>"));
    assert!(!root_html.contains("onerror="));

    let about_html = fs::read_to_string(tmp.path().join("dist/about/index.html")).unwrap();
    assert!(about_html.contains("About Us"));
    assert!(!about_html.contains("Home Page"));
    assert!(about_html.contains("src=\"/app.js\""));

    let post_html =
        fs::read_to_string(tmp.path().join("dist/posts/hello-world/index.html")).unwrap();
    assert!(post_html.contains("Post: hello-world"));
    assert!(post_html.contains("Path is /posts/hello-world"));
    assert!(post_html.contains("src=\"/app.js\""));
}

#[test]
fn test_v030_rfc6455_websocket_handshake_and_live_devserver_ws_rpc() {
    // 1. Exact RFC 6455 Section 1.3 handshake test vector
    assert_eq!(
        compute_ws_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    );

    // Helper: write a masked RFC 6455 client-to-server frame
    fn write_masked_client_frame(stream: &mut TcpStream, opcode: u8, payload: &[u8]) {
        let mask: [u8; 4] = [0x37, 0xfa, 0x21, 0x3d];
        let mut frame = Vec::with_capacity(14 + payload.len());
        frame.push(0x80 | (opcode & 0x0f));
        let len = payload.len();
        if len < 126 {
            frame.push(0x80 | (len as u8));
        } else if len <= 65535 {
            frame.push(0x80 | 126);
            frame.extend_from_slice(&(len as u16).to_be_bytes());
        } else {
            frame.push(0x80 | 127);
            frame.extend_from_slice(&(len as u64).to_be_bytes());
        }
        frame.extend_from_slice(&mask);
        for (i, &b) in payload.iter().enumerate() {
            frame.push(b ^ mask[i & 3]);
        }
        stream.write_all(&frame).unwrap();
        stream.flush().unwrap();
    }

    // 2. Boot live DevServer with Python server functions + router + SSG prerender
    let proj = TempDir::new("dev_ws_router");
    fs::write(
        proj.path().join("app.toml"),
        r#"
[project]
name = "ws-router"

[app]
mode = "hybrid"

[routing]
enabled = true
mode = "history"
prerender = ["/", "/posts/hello-world"]

[build]
ssr = true
"#,
    )
    .unwrap();
    fs::write(
        proj.path().join("app.zvelte"),
        r#"<script lang="python" context="server">
def ws_double(n):
    return n * 2

def ws_stream(prefix, count):
    for i in range(count):
        yield f"{prefix}:{i}"
</script>
<Router>
  <Route path="/"><h1>WS Home</h1></Route>
  <Route path="/posts/[slug]"><h1>WS Post: {$params.slug}</h1></Route>
</Router>
"#,
    )
    .unwrap();

    let probe = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = probe.local_addr().unwrap().port();
    drop(probe);

    let proj_clone = proj.path().to_path_buf();
    let handle = thread::spawn(move || {
        let mut srv = DevServer::new(&proj_clone, "127.0.0.1", port).expect("bind ws server");
        srv.serve(Some(3)).expect("serve 3 requests");
    });

    let mut conn = None;
    for _ in 0..50 {
        if let Ok(s) = TcpStream::connect(format!("127.0.0.1:{}", port)) {
            conn = Some(s);
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }

    // Request 1: RFC 6455 WebSocket upgrade on GET /api/ws + full bidirectional exchange
    {
        let mut s = conn.expect("connect to DevServer");
        s.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let req = concat!(
            "GET /api/ws HTTP/1.1\r\n",
            "Host: 127.0.0.1\r\n",
            "Upgrade: websocket\r\n",
            "Connection: Upgrade\r\n",
            "Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n",
            "Sec-WebSocket-Version: 13\r\n\r\n"
        );
        s.write_all(req.as_bytes()).unwrap();

        // Read HTTP 101 headers byte-by-byte to avoid consuming any WS frame bytes
        let mut hdr_bytes = Vec::new();
        let mut b = [0u8; 1];
        while !hdr_bytes.ends_with(b"\r\n\r\n") {
            s.read_exact(&mut b).unwrap();
            hdr_bytes.push(b[0]);
        }
        let hdr = String::from_utf8_lossy(&hdr_bytes);
        assert!(hdr.starts_with("HTTP/1.1 101 Switching Protocols"), "got: {}", hdr);
        assert!(
            hdr.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
            "got: {}",
            hdr
        );

        // 1a. JSON heartbeat ping -> pong
        write_masked_client_frame(&mut s, 0x1, br#"{"type":"ping"}"#);
        let f_pong = read_ws_frame(&mut s).unwrap().expect("json pong frame");
        assert_eq!(f_pong.opcode, WsOpcode::Text);
        assert_eq!(String::from_utf8_lossy(&f_pong.payload), r#"{"type":"pong"}"#);

        // 1b. RFC 6455 binary Ping (0x9) -> Pong (0xA) echoing payload
        write_masked_client_frame(&mut s, 0x9, b"hb-42");
        let f_ws_pong = read_ws_frame(&mut s).unwrap().expect("ws pong frame");
        assert_eq!(f_ws_pong.opcode, WsOpcode::Pong);
        assert_eq!(f_ws_pong.payload, b"hb-42");

        // 1c. Multiplexed JSON-RPC over WS -> Python ws_double(21) == 42
        write_masked_client_frame(
            &mut s,
            0x1,
            br#"{"id":7,"method":"ws_double","params":[21]}"#,
        );
        let f_rpc = read_ws_frame(&mut s).unwrap().expect("rpc result frame");
        assert_eq!(f_rpc.opcode, WsOpcode::Text);
        let rpc_txt = String::from_utf8_lossy(&f_rpc.payload);
        assert!(rpc_txt.contains("\"result\": 42"), "got: {}", rpc_txt);
        assert!(rpc_txt.contains("\"id\": 7"), "got: {}", rpc_txt);

        // 1d. Live generator streaming over WS -> 3 chunks + done: true
        write_masked_client_frame(
            &mut s,
            0x1,
            br#"{"id":9,"method":"ws_stream","params":["rust",3],"stream":true}"#,
        );
        let mut stream_frames = Vec::new();
        for _ in 0..4 {
            let f = read_ws_frame(&mut s).unwrap().expect("stream frame");
            assert_eq!(f.opcode, WsOpcode::Text);
            stream_frames.push(String::from_utf8_lossy(&f.payload).into_owned());
        }
        let joined = stream_frames.join("\n");
        assert!(joined.contains("\"chunk\": \"rust:0\""), "got: {}", joined);
        assert!(joined.contains("\"chunk\": \"rust:1\""), "got: {}", joined);
        assert!(joined.contains("\"chunk\": \"rust:2\""), "got: {}", joined);
        assert!(joined.contains("\"done\": true"), "got: {}", joined);
        assert!(joined.contains("\"id\": 9"), "got: {}", joined);

        // 1e. Graceful Close handshake (0x8)
        write_masked_client_frame(&mut s, 0x8, &[]);
        let f_close = read_ws_frame(&mut s).unwrap().expect("close ack frame");
        assert_eq!(f_close.opcode, WsOpcode::Close);
    }

    // Request 2: Pre-rendered SSG route served directly at GET /posts/hello-world
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /posts/hello-world HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "got: {}", resp);
        assert!(resp.contains("WS Post: hello-world"), "got: {}", resp);
    }

    // Request 3: Non-prerendered dynamic route served via SPA history fallback
    {
        let mut s = TcpStream::connect(format!("127.0.0.1:{}", port)).unwrap();
        s.write_all(b"GET /posts/dynamic-live HTTP/1.1\r\nHost: localhost\r\n\r\n")
            .unwrap();
        let mut resp = String::new();
        s.read_to_string(&mut resp).unwrap();
        assert!(resp.starts_with("HTTP/1.1 200 OK"), "got: {}", resp);
        assert!(resp.contains("data-zvelte-ssr=\"true\""), "got: {}", resp);
    }

    handle.join().expect("server thread finishes after 3 requests");
}

#[test]
fn test_v030_full_js_css_html_minifier_dce_and_mangling() {
    // 1. CSS minification preserves strings & calc() while stripping comments & trailing semicolons
    let raw_css = r#"
/* Banner header styles */
.card > .title {
  width: calc(100% - 2rem);
  content: "hello   /* not a comment */  world";
  padding: 12px 16px;
}
"#;
    let min_css = minify_css(raw_css);
    assert!(!min_css.contains("Banner header"));
    assert!(min_css.contains("calc(100% - 2rem)"));
    assert!(min_css.contains("\"hello   /* not a comment */  world\""));
    assert!(min_css.contains("padding:12px 16px}"));
    assert!(min_css.len() < raw_css.len());

    // 2. HTML minification preserves <style> and <script> content cleanly
    let raw_html = "<!DOCTYPE html>\n<!-- dev comment -->\n<html>\n  <head>\n    <style>\n      /* c */\n      .a { color: red; }\n    </style>\n  </head>\n  <body>\n    <div id=\"app\">Hello</div>\n  </body>\n</html>";
    let min_html = minify_html(raw_html);
    assert!(!min_html.contains("dev comment"));
    assert!(min_html.contains(".a{color:red}"));
    assert!(min_html.len() < raw_html.len());

    // 3. JS minifier DCE prunes unused runtime helpers, keeps used ones, mangles internals,
    //    preserves strings/regexes/state.* and exact 1:1 source map line alignment
    let simple_src = "<script>\nlet count = 0;\nconst pat = /hello\\s+world/gi;\nfunction inc() { count = count + 1; }\n</script>\n<div class=\"box\">\n  <p>Count: {count}</p>\n  <button on:click={inc}>Add</button>\n</div>\n";
    let comp = parse_component(simple_src).unwrap();
    let mut cg = JsCodegen::new(&comp, "min-test");
    let unmin = cg.generate();
    let fake_maps: Vec<Option<(usize, usize)>> = unmin
        .js
        .lines()
        .enumerate()
        .map(|(i, _)| Some((0, i + 1)))
        .collect();
    let (min_js, min_maps) = minify_js_with_mappings(&unmin.js, &fake_maps);

    // Exact 1:1 mapping alignment
    assert_eq!(min_js.lines().count(), min_maps.len());
    // Substantial compression ratio
    assert!(
        min_js.len() * 100 < unmin.js.len() * 75,
        "expected >=25% JS reduction: unmin={}, min={}",
        unmin.js.len(),
        min_js.len()
    );
    // Unused helpers pruned via DCE
    assert!(!min_js.contains("function __safeUrl("));
    assert!(!min_js.contains("function __sanitizeHtml("));
    assert!(!min_js.contains("function __zvelte_transition("));
    // Compiler internals mangled (`el_0` -> `_a` etc.), user `state.count` & regex preserved
    assert!(!min_js.contains("const el_0"));
    assert!(min_js.contains("state.count"));
    assert!(min_js.contains("/hello\\s+world/gi"));

    // When `@html` and `href={url}` ARE used, DCE preserves `__sanitizeHtml` and `__safeUrl`
    let used_src = "<script>\nlet h = \"<b>ok</b>\";\nlet u = \"https://zvelte.dev\";\n</script>\n<div>{@html h}<a href={u}>link</a></div>\n";
    let used_comp = parse_component(used_src).unwrap();
    let mut used_cg = JsCodegen::new(&used_comp, "min-used");
    let used_unmin = used_cg.generate();
    let used_min = minify_js(&used_unmin.js);
    assert!(used_min.contains("function __safeUrl("));
    assert!(used_min.contains("function __sanitizeHtml("));
    assert!(!used_min.contains("function __zvelte_transition("));

    // Directive comments (`//# sourceMappingURL=...`) are preserved intact
    let with_map = "const x = 1; // drop me\n//# sourceMappingURL=app.js.map\n";
    let min_with_map = minify_js(with_map);
    assert!(!min_with_map.contains("drop me"));
    assert!(min_with_map.contains("//# sourceMappingURL=app.js.map"));
}


// =========================================================================
// 13. v0.4.0 — WASM Linear Memory, Strings/JSON, WASI, C-ABI & PEP 427 Packaging
// =========================================================================

#[test]
fn test_v040_wasm_linear_memory_allocator_and_bytecode_execution() {
    // Minimal spec-compliant WebAssembly 1.0 binary decoder & stack-machine executor
    // so we prove the emitted `.wasm` bytecode runs cleanly end-to-end on real 64 KiB pages.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum WVal {
        I32(i32),
        I64(i64),
        F32(f32),
        F64(f64),
    }
    impl WVal {
        fn as_i32(self) -> i32 {
            match self {
                WVal::I32(v) => v,
                other => panic!("expected i32, got {:?}", other),
            }
        }
        fn as_i64(self) -> i64 {
            match self {
                WVal::I64(v) => v,
                other => panic!("expected i64, got {:?}", other),
            }
        }
    }

    fn read_uleb(b: &[u8], p: &mut usize) -> u64 {
        let mut res = 0u64;
        let mut shift = 0u32;
        loop {
            let byte = b[*p];
            *p += 1;
            res |= ((byte & 0x7f) as u64) << shift;
            if (byte & 0x80) == 0 {
                return res;
            }
            shift += 7;
        }
    }
    fn read_sleb(b: &[u8], p: &mut usize) -> i64 {
        let mut res = 0i64;
        let mut shift = 0u32;
        let mut byte;
        loop {
            byte = b[*p];
            *p += 1;
            res |= ((byte & 0x7f) as i64) << shift;
            shift += 7;
            if (byte & 0x80) == 0 {
                break;
            }
        }
        if shift < 64 && (byte & 0x40) != 0 {
            res |= !0i64 << shift;
        }
        res
    }

    struct WasmVm {
        types: Vec<(Vec<u8>, Vec<u8>)>,
        imports: Vec<(String, String, u32)>,
        fn_types: Vec<u32>,
        bodies: Vec<(Vec<u8>, Vec<u8>)>, // (extra_local_types, code)
        exports: std::collections::HashMap<String, (u8, u32)>,
        memory: Vec<u8>,
        max_pages: u32,
        globals: Vec<WVal>,
        wasi_stdout: Vec<String>,
        mock_clock_ns: u64,
    }

    impl WasmVm {
        fn load(wasm: &[u8]) -> Self {
            assert_eq!(&wasm[..8], b"\0asm\x01\0\0\0");
            let mut vm = Self {
                types: Vec::new(),
                imports: Vec::new(),
                fn_types: Vec::new(),
                bodies: Vec::new(),
                exports: std::collections::HashMap::new(),
                memory: Vec::new(),
                max_pages: 256,
                globals: Vec::new(),
                wasi_stdout: Vec::new(),
                mock_clock_ns: 1_700_000_123_000_000, // 1_700_000_123 ms
            };
            let mut p = 8usize;
            while p < wasm.len() {
                let sec_id = wasm[p];
                p += 1;
                let sec_len = read_uleb(wasm, &mut p) as usize;
                let sec_end = p + sec_len;
                match sec_id {
                    1 => {
                        let cnt = read_uleb(wasm, &mut p);
                        for _ in 0..cnt {
                            assert_eq!(wasm[p], 0x60);
                            p += 1;
                            let np = read_uleb(wasm, &mut p) as usize;
                            let params = wasm[p..p + np].to_vec();
                            p += np;
                            let nr = read_uleb(wasm, &mut p) as usize;
                            let rets = wasm[p..p + nr].to_vec();
                            p += nr;
                            vm.types.push((params, rets));
                        }
                    }
                    2 => {
                        let cnt = read_uleb(wasm, &mut p);
                        for _ in 0..cnt {
                            let ml = read_uleb(wasm, &mut p) as usize;
                            let m = String::from_utf8(wasm[p..p + ml].to_vec()).unwrap();
                            p += ml;
                            let nl = read_uleb(wasm, &mut p) as usize;
                            let n = String::from_utf8(wasm[p..p + nl].to_vec()).unwrap();
                            p += nl;
                            let kind = wasm[p];
                            p += 1;
                            assert_eq!(kind, 0x00);
                            let tid = read_uleb(wasm, &mut p) as u32;
                            vm.imports.push((m, n, tid));
                        }
                    }
                    3 => {
                        let cnt = read_uleb(wasm, &mut p);
                        for _ in 0..cnt {
                            vm.fn_types.push(read_uleb(wasm, &mut p) as u32);
                        }
                    }
                    5 => {
                        let cnt = read_uleb(wasm, &mut p);
                        assert_eq!(cnt, 1);
                        let flags = wasm[p];
                        p += 1;
                        let min_pages = read_uleb(wasm, &mut p) as usize;
                        if flags == 1 {
                            vm.max_pages = read_uleb(wasm, &mut p) as u32;
                        }
                        vm.memory = vec![0u8; min_pages * 65536];
                    }
                    6 => {
                        let cnt = read_uleb(wasm, &mut p);
                        for _ in 0..cnt {
                            let val_ty = wasm[p];
                            p += 1;
                            let _mut = wasm[p];
                            p += 1;
                            let op = wasm[p];
                            p += 1;
                            let init = match (val_ty, op) {
                                (0x7F, 0x41) => WVal::I32(read_sleb(wasm, &mut p) as i32),
                                _ => panic!("unsupported global init"),
                            };
                            assert_eq!(wasm[p], 0x0B);
                            p += 1;
                            vm.globals.push(init);
                        }
                    }
                    7 => {
                        let cnt = read_uleb(wasm, &mut p);
                        for _ in 0..cnt {
                            let nl = read_uleb(wasm, &mut p) as usize;
                            let name = String::from_utf8(wasm[p..p + nl].to_vec()).unwrap();
                            p += nl;
                            let kind = wasm[p];
                            p += 1;
                            let idx = read_uleb(wasm, &mut p) as u32;
                            vm.exports.insert(name, (kind, idx));
                        }
                    }
                    10 => {
                        let cnt = read_uleb(wasm, &mut p);
                        for _ in 0..cnt {
                            let blen = read_uleb(wasm, &mut p) as usize;
                            let bend = p + blen;
                            let lgroups = read_uleb(wasm, &mut p);
                            let mut extra_locals = Vec::new();
                            for _ in 0..lgroups {
                                let lcnt = read_uleb(wasm, &mut p);
                                let lty = wasm[p];
                                p += 1;
                                for _ in 0..lcnt {
                                    extra_locals.push(lty);
                                }
                            }
                            let code = wasm[p..bend].to_vec();
                            p = bend;
                            vm.bodies.push((extra_locals, code));
                        }
                    }
                    11 => {
                        let cnt = read_uleb(wasm, &mut p);
                        for _ in 0..cnt {
                            assert_eq!(wasm[p], 0x00);
                            p += 1;
                            assert_eq!(wasm[p], 0x41);
                            p += 1;
                            let off = read_sleb(wasm, &mut p) as usize;
                            assert_eq!(wasm[p], 0x0B);
                            p += 1;
                            let dlen = read_uleb(wasm, &mut p) as usize;
                            vm.memory[off..off + dlen].copy_from_slice(&wasm[p..p + dlen]);
                            p += dlen;
                        }
                    }
                    other => panic!("unexpected wasm section id {}", other),
                }
                assert_eq!(p, sec_end, "section {} length mismatch", sec_id);
            }
            vm
        }

        fn find_matching_else_or_end(code: &[u8], start_pc: usize) -> (Option<usize>, usize) {
            let mut pc = start_pc;
            let mut depth = 0usize;
            let mut else_pc = None;
            while pc < code.len() {
                let op = code[pc];
                pc += 1;
                match op {
                    0x02 | 0x03 | 0x04 => {
                        pc += 1; // blocktype
                        depth += 1;
                    }
                    0x05 => {
                        if depth == 0 && else_pc.is_none() {
                            else_pc = Some(pc);
                        }
                    }
                    0x0B => {
                        if depth == 0 {
                            return (else_pc, pc);
                        }
                        depth -= 1;
                    }
                    0x0C | 0x0D | 0x10 | 0x20 | 0x21 | 0x22 | 0x23 | 0x24 => {
                        let _ = read_uleb(code, &mut pc);
                    }
                    0xFC => { assert_eq!(&code[pc..pc+3], &[10, 0, 0]); pc += 3; }
                    0x3F | 0x40 => {
                        pc += 1;
                    }
                    0x28 | 0x29 | 0x2B | 0x2D | 0x36 | 0x39 | 0x3A => {
                        let _ = read_uleb(code, &mut pc);
                        let _ = read_uleb(code, &mut pc);
                    }
                    0x41 | 0x42 => {
                        let _ = read_sleb(code, &mut pc);
                    }
                    0x43 => pc += 4,
                    0x44 => pc += 8,
                    _ => {}
                }
            }
            panic!("unterminated structured block");
        }

        fn call_export(&mut self, name: &str, args: &[WVal]) -> Option<WVal> {
            let &(kind, idx) = self.exports.get(name).unwrap_or_else(|| panic!("missing export {}", name));
            assert_eq!(kind, 0x00);
            self.call_fn(idx, args)
        }

        fn call_fn(&mut self, fn_idx: u32, args: &[WVal]) -> Option<WVal> {
            let n_imp = self.imports.len() as u32;
            if fn_idx < n_imp {
                let (ref m, ref n, _) = self.imports[fn_idx as usize];
                assert_eq!(m, "wasi_snapshot_preview1");
                if n == "fd_write" {
                    let _fd = args[0].as_i32();
                    let iovs = args[1].as_i32() as usize;
                    let iovs_len = args[2].as_i32() as usize;
                    let nwritten = args[3].as_i32() as usize;
                    let mut total = 0u32;
                    let mut out = String::new();
                    for i in 0..iovs_len {
                        let base = iovs + i * 8;
                        let ptr = u32::from_le_bytes(self.memory[base..base + 4].try_into().unwrap()) as usize;
                        let len = u32::from_le_bytes(self.memory[base + 4..base + 8].try_into().unwrap()) as usize;
                        out.push_str(&String::from_utf8_lossy(&self.memory[ptr..ptr + len]));
                        total += len as u32;
                    }
                    self.memory[nwritten..nwritten + 4].copy_from_slice(&total.to_le_bytes());
                    self.wasi_stdout.push(out);
                    return Some(WVal::I32(0));
                } else if n == "clock_time_get" {
                    let out_ptr = args[2].as_i32() as usize;
                    self.memory[out_ptr..out_ptr + 8].copy_from_slice(&self.mock_clock_ns.to_le_bytes());
                    return Some(WVal::I32(0));
                }
                panic!("unsupported import {}", n);
            }

            let def_idx = (fn_idx - n_imp) as usize;
            let tid = self.fn_types[def_idx] as usize;
            let (_, ref rets) = self.types[tid];
            let has_ret = !rets.is_empty();
            let (extra_locals, code) = self.bodies[def_idx].clone();
            let mut locals = args.to_vec();
            for lty in extra_locals {
                locals.push(match lty {
                    0x7F => WVal::I32(0),
                    0x7E => WVal::I64(0),
                    0x7D => WVal::F32(0.0),
                    0x7C => WVal::F64(0.0),
                    _ => WVal::I32(0),
                });
            }

            // Control frames: (is_loop, start_pc, end_pc, stack_height, has_result)
            let mut frames: Vec<(bool, usize, usize, usize, bool)> =
                vec![(false, 0, code.len(), 0, has_ret)];
            let mut stack: Vec<WVal> = Vec::new();
            let mut pc = 0usize;

            while pc < code.len() {
                let op = code[pc];
                pc += 1;
                match op {
                    0x02 => {
                        let bt = code[pc];
                        pc += 1;
                        let (_, end_pc) = Self::find_matching_else_or_end(&code, pc);
                        frames.push((false, pc, end_pc, stack.len(), bt != 0x40));
                    }
                    0x03 => {
                        let bt = code[pc];
                        pc += 1;
                        let (_, end_pc) = Self::find_matching_else_or_end(&code, pc);
                        frames.push((true, pc, end_pc, stack.len(), bt != 0x40));
                    }
                    0x04 => {
                        let bt = code[pc];
                        pc += 1;
                        let cond = stack.pop().unwrap().as_i32();
                        let (else_pc, end_pc) = Self::find_matching_else_or_end(&code, pc);
                        if cond != 0 {
                            frames.push((false, pc, end_pc, stack.len(), bt != 0x40));
                        } else if let Some(epc) = else_pc {
                            frames.push((false, epc, end_pc, stack.len(), bt != 0x40));
                            pc = epc;
                        } else {
                            pc = end_pc;
                        }
                    }
                    0x05 => {
                        let f = frames.pop().unwrap();
                        pc = f.2;
                    }
                    0x0B => {
                        frames.pop();
                        if frames.is_empty() {
                            break;
                        }
                    }
                    0x0C => {
                        let depth = read_uleb(&code, &mut pc) as usize;
                        let target_idx = frames.len() - 1 - depth;
                        let target = frames[target_idx];
                        if target.0 {
                            frames.truncate(target_idx + 1);
                            stack.truncate(target.3);
                            pc = target.1;
                        } else {
                            let val = if target.4 { stack.pop() } else { None };
                            frames.truncate(target_idx);
                            stack.truncate(target.3);
                            if let Some(v) = val {
                                stack.push(v);
                            }
                            pc = target.2;
                        }
                    }
                    0x0D => {
                        let depth = read_uleb(&code, &mut pc) as usize;
                        let cond = stack.pop().unwrap().as_i32();
                        if cond != 0 {
                            let target_idx = frames.len() - 1 - depth;
                            let target = frames[target_idx];
                            if target.0 {
                                frames.truncate(target_idx + 1);
                                stack.truncate(target.3);
                                pc = target.1;
                            } else {
                                let val = if target.4 { stack.pop() } else { None };
                                frames.truncate(target_idx);
                                stack.truncate(target.3);
                                if let Some(v) = val {
                                    stack.push(v);
                                }
                                pc = target.2;
                            }
                        }
                    }
                    0x0F => break,
                    0x10 => {
                        let callee = read_uleb(&code, &mut pc) as u32;
                        let ctid = if callee < n_imp {
                            self.imports[callee as usize].2 as usize
                        } else {
                            self.fn_types[(callee - n_imp) as usize] as usize
                        };
                        let nparams = self.types[ctid].0.len();
                        let mut cargs = vec![WVal::I32(0); nparams];
                        for k in (0..nparams).rev() {
                            cargs[k] = stack.pop().unwrap();
                        }
                        if let Some(rv) = self.call_fn(callee, &cargs) {
                            stack.push(rv);
                        }
                    }
                    0x1A => {
                        stack.pop().unwrap();
                    }
                    0x20 => {
                        let idx = read_uleb(&code, &mut pc) as usize;
                        stack.push(locals[idx]);
                    }
                    0x21 => {
                        let idx = read_uleb(&code, &mut pc) as usize;
                        locals[idx] = stack.pop().unwrap();
                    }
                    0x22 => {
                        let idx = read_uleb(&code, &mut pc) as usize;
                        let v = *stack.last().unwrap();
                        locals[idx] = v;
                    }
                    0x23 => {
                        let idx = read_uleb(&code, &mut pc) as usize;
                        stack.push(self.globals[idx]);
                    }
                    0x24 => {
                        let idx = read_uleb(&code, &mut pc) as usize;
                        self.globals[idx] = stack.pop().unwrap();
                    }
                    0x28 => {
                        let _align = read_uleb(&code, &mut pc);
                        let off = read_uleb(&code, &mut pc) as usize;
                        let addr = (stack.pop().unwrap().as_i32() as u32 as usize) + off;
                        let v = i32::from_le_bytes(self.memory[addr..addr + 4].try_into().unwrap());
                        stack.push(WVal::I32(v));
                    }
                    0x29 => {
                        let _align = read_uleb(&code, &mut pc);
                        let off = read_uleb(&code, &mut pc) as usize;
                        let addr = (stack.pop().unwrap().as_i32() as u32 as usize) + off;
                        let v = i64::from_le_bytes(self.memory[addr..addr + 8].try_into().unwrap());
                        stack.push(WVal::I64(v));
                    }
                    0x2D => {
                        let _align = read_uleb(&code, &mut pc);
                        let off = read_uleb(&code, &mut pc) as usize;
                        let addr = (stack.pop().unwrap().as_i32() as u32 as usize) + off;
                        stack.push(WVal::I32(self.memory[addr] as i32));
                    }
                    0x36 => {
                        let _align = read_uleb(&code, &mut pc);
                        let off = read_uleb(&code, &mut pc) as usize;
                        let val = stack.pop().unwrap().as_i32();
                        let addr = (stack.pop().unwrap().as_i32() as u32 as usize) + off;
                        self.memory[addr..addr + 4].copy_from_slice(&val.to_le_bytes());
                    }
                    0x3A => {
                        let _align = read_uleb(&code, &mut pc);
                        let off = read_uleb(&code, &mut pc) as usize;
                        let val = stack.pop().unwrap().as_i32() as u8;
                        let addr = (stack.pop().unwrap().as_i32() as u32 as usize) + off;
                        self.memory[addr] = val;
                    }
                    0x3F => {
                        assert_eq!(code[pc], 0x00);
                        pc += 1;
                        stack.push(WVal::I32((self.memory.len() / 65536) as i32));
                    }
                    0xFC => {
                        assert_eq!(&code[pc..pc+3], &[10, 0, 0]);
                        pc += 3;
                        let len = stack.pop().unwrap().as_i32() as usize;
                        let src = stack.pop().unwrap().as_i32() as usize;
                        let dst = stack.pop().unwrap().as_i32() as usize;
                        self.memory.copy_within(src..src + len, dst);
                    }
                    0x40 => {
                        assert_eq!(code[pc], 0x00);
                        pc += 1;
                        let delta = stack.pop().unwrap().as_i32() as u32;
                        let cur = (self.memory.len() / 65536) as u32;
                        if cur + delta <= self.max_pages {
                            self.memory.resize(((cur + delta) as usize) * 65536, 0);
                            stack.push(WVal::I32(cur as i32));
                        } else {
                            stack.push(WVal::I32(-1));
                        }
                    }
                    0x41 => stack.push(WVal::I32(read_sleb(&code, &mut pc) as i32)),
                    0x42 => stack.push(WVal::I64(read_sleb(&code, &mut pc))),
                    0x45 => {
                        let a = stack.pop().unwrap().as_i32();
                        stack.push(WVal::I32(if a == 0 { 1 } else { 0 }));
                    }
                    0x46 => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32((a == b) as i32)); }
                    0x47 => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32((a != b) as i32)); }
                    0x48 => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32((a < b) as i32)); }
                    0x4A => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32((a > b) as i32)); }
                    0x4B => { let b = stack.pop().unwrap().as_i32() as u32; let a = stack.pop().unwrap().as_i32() as u32; stack.push(WVal::I32((a > b) as i32)); }
                    0x4C => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32((a <= b) as i32)); }
                    0x4E => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32((a >= b) as i32)); }
                    0x4F => { let b = stack.pop().unwrap().as_i32() as u32; let a = stack.pop().unwrap().as_i32() as u32; stack.push(WVal::I32((a >= b) as i32)); }
                    0x6A => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32(a.wrapping_add(b))); }
                    0x6B => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32(a.wrapping_sub(b))); }
                    0x6C => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32(a.wrapping_mul(b))); }
                    0x71 => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32(a & b)); }
                    0x72 => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32(a | b)); }
                    0x74 => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32(); stack.push(WVal::I32(a.wrapping_shl(b as u32))); }
                    0x76 => { let b = stack.pop().unwrap().as_i32(); let a = stack.pop().unwrap().as_i32() as u32; stack.push(WVal::I32(a.wrapping_shr(b as u32) as i32)); }
                    0x80 => { let b = stack.pop().unwrap().as_i64() as u64; let a = stack.pop().unwrap().as_i64() as u64; stack.push(WVal::I64((a / b) as i64)); }
                    0x84 => { let b = stack.pop().unwrap().as_i64(); let a = stack.pop().unwrap().as_i64(); stack.push(WVal::I64(a | b)); }
                    0x86 => { let b = stack.pop().unwrap().as_i64(); let a = stack.pop().unwrap().as_i64(); stack.push(WVal::I64(a.wrapping_shl(b as u32))); }
                    0x88 => { let b = stack.pop().unwrap().as_i64(); let a = stack.pop().unwrap().as_i64() as u64; stack.push(WVal::I64(a.wrapping_shr(b as u32) as i64)); }
                    0xA7 => { let a = stack.pop().unwrap().as_i64(); stack.push(WVal::I32(a as i32)); }
                    0xAD => { let a = stack.pop().unwrap().as_i32() as u32; stack.push(WVal::I64(a as i64)); }
                    other => panic!("unhandled wasm opcode 0x{:02X} at pc {}", other, pc - 1),
                }
            }

            if has_ret {
                Some(stack.pop().expect("expected return value on stack"))
            } else {
                None
            }
        }

        fn write_str(&mut self, s: &str) -> (i32, i32) {
            let bytes = s.as_bytes();
            let ptr = self.call_export("__zvelte_alloc", &[WVal::I32(bytes.len() as i32)]).unwrap().as_i32();
            self.memory[ptr as usize..ptr as usize + bytes.len()].copy_from_slice(bytes);
            (ptr, bytes.len() as i32)
        }

        fn unpack_str(&self, packed: i64) -> String {
            let u = packed as u64;
            let ptr = ((u >> 32) & 0xffff_ffff) as usize;
            let len = (u & 0xffff_ffff) as usize;
            String::from_utf8(self.memory[ptr..ptr + len].to_vec()).unwrap()
        }
    }

    let rust_wasm = r#"
#[no_mangle]
pub extern "C" fn fib_wasm(n: i32) -> i32 {
    if n <= 1 { n } else { fib_wasm(n - 1) + fib_wasm(n - 2) }
}

#[no_mangle]
pub extern "C" fn count_vowels(s: &str) -> i32 {
    let mut i: i32 = 0;
    let mut total: i32 = 0;
    while i < s.len() {
        let ch: i32 = s.byte_at(i);
        if ch == b'a' || ch == b'e' || ch == b'i' || ch == b'o' || ch == b'u'
            || ch == b'A' || ch == b'E' || ch == b'I' || ch == b'O' || ch == b'U'
        {
            total += 1;
        }
        i += 1;
    }
    total
}

#[no_mangle]
pub extern "C" fn to_uppercase_wasm(s: &str) -> String {
    let out: i32 = mem_alloc(s.len());
    let mut i: i32 = 0;
    while i < s.len() {
        let mut ch: i32 = s.byte_at(i);
        if ch >= b'a' && ch <= b'z' {
            ch = ch - 32;
        }
        mem_store_u8(out + i, ch);
        i += 1;
    }
    str_pack(out, s.len())
}

#[no_mangle]
pub extern "C" fn wrap_json_wasm(payload: Json) -> Json {
    let prefix_len: i32 = str_lit_len("{\"engine\":\"zvelte-wasm\",\"data\":");
    let suffix_len: i32 = str_lit_len("}");
    let total: i32 = prefix_len + payload.len() + suffix_len;
    let out: i32 = mem_alloc(total);
    mem_copy_str(out, "{\"engine\":\"zvelte-wasm\",\"data\":");
    mem_copy(out + prefix_len, payload.as_ptr(), payload.len());
    mem_copy_str(out + prefix_len + payload.len(), "}");
    wasi_log(out, total);
    str_pack(out, total)
}

#[no_mangle]
pub extern "C" fn static_greeting() -> String {
    "Hello from WASM Data!"
}

#[no_mangle]
pub extern "C" fn now_ms() -> i64 {
    wasi_clock_ms()
}
"#;

    let out = compile_wasm_module(rust_wasm, None).expect("compile rich wasm module");
    assert!(out.used_builtin);
    assert_eq!(out.exported_functions.len(), 6);

    let mut vm = WasmVm::load(&out.wasm_bytes);
    // 1. Numeric recursion still works identically
    assert_eq!(vm.call_export("fib_wasm", &[WVal::I32(10)]).unwrap().as_i32(), 55);

    // 2. Static Section 11 data literal returned as packed i64 fat-pointer
    let static_packed = vm.call_export("static_greeting", &[]).unwrap().as_i64();
    assert_eq!(vm.unpack_str(static_packed), "Hello from WASM Data!");

    // 3. Linear memory UTF-8 read (`count_vowels`) and write/transform (`to_uppercase_wasm`)
    let (p1, l1) = vm.write_str("Hello Zvelte v0.4.0!");
    assert_eq!(
        vm.call_export("count_vowels", &[WVal::I32(p1), WVal::I32(l1)]).unwrap().as_i32(),
        4
    );
    let upper_packed = vm
        .call_export("to_uppercase_wasm", &[WVal::I32(p1), WVal::I32(l1)])
        .unwrap()
        .as_i64();
    assert_eq!(vm.unpack_str(upper_packed), "HELLO ZVELTE V0.4.0!");

    // 4. Linear memory JSON wrap + WASI Preview 1 fd_write capture
    let (pj, lj) = vm.write_str(r#"{"ok":true,"n":7}"#);
    let json_packed = vm
        .call_export("wrap_json_wasm", &[WVal::I32(pj), WVal::I32(lj)])
        .unwrap()
        .as_i64();
    let expected_json = r#"{"engine":"zvelte-wasm","data":{"ok":true,"n":7}}"#;
    assert_eq!(vm.unpack_str(json_packed), expected_json);
    assert_eq!(vm.wasi_stdout, vec![expected_json.to_string()]);

    // 5. WASI Preview 1 clock_time_get
    assert_eq!(vm.call_export("now_ms", &[]).unwrap().as_i64(), 1_700_000_123);

    // 6. Allocator auto-grows linear memory beyond 1 page (64 KiB) & reset restores heap pointer
    assert_eq!(vm.memory.len(), 65536);
    let big_ptr = vm.call_export("__zvelte_alloc", &[WVal::I32(70_000)]).unwrap().as_i32();
    assert!(big_ptr >= 1024);
    assert!(vm.memory.len() >= 131_072, "expected memory.grow to 2+ pages, got {}", vm.memory.len());
    vm.call_export("__zvelte_reset_heap", &[]);
    let after_reset = vm.call_export("__zvelte_alloc", &[WVal::I32(8)]).unwrap().as_i32();
    assert_eq!(after_reset, 1024);
}

#[test]
fn test_v040_wasm_wasi_imports_and_js_bridge_marshaling() {
    // Pure numeric module must NOT emit Section 2 (Import)
    let pure_src = "pub extern \"C\" fn add(a: i32, b: i32) -> i32 { a + b }";
    let pure_out = compile_wasm_module(pure_src, None).expect("compile pure wasm");
    assert!(
        !pure_out.wasm_bytes.windows(b"wasi_snapshot_preview1".len()).any(|w| w == b"wasi_snapshot_preview1"),
        "pure wasm module should not import WASI"
    );

    // Module with string, JSON, and WASI exports emits full JS marshaling + WASI shim
    let rich_src = r#"
pub extern "C" fn add(a: i32, b: i32) -> i32 { a + b }
pub extern "C" fn upper(s: &str) -> String { str_pack(s.as_ptr(), s.len()) }
pub extern "C" fn echo_json(data: Json) -> Json { wasi_log(data.as_ptr(), data.len()); str_pack(data.as_ptr(), data.len()) }
"#;
    let rich_out = compile_wasm_module(rich_src, None).expect("compile rich wasm");
    assert!(
        rich_out.wasm_bytes.windows(b"wasi_snapshot_preview1".len()).any(|w| w == b"wasi_snapshot_preview1"),
        "expected WASI import section when wasi_log is called"
    );

    let js = generate_wasm_js_bridge(&rich_out.exported_functions, &rich_out.wasm_bytes, "/app.wasm");
    assert!(js.contains("wasi_snapshot_preview1"));
    assert!(js.contains("fd_write:"));
    assert!(js.contains("clock_time_get:"));
    assert!(js.contains("function __wasm_write_str("));
    assert!(js.contains("function __wasm_unpack_str("));
    assert!(js.contains("function __wasm_write_json("));
    assert!(js.contains("function __wasm_unpack_json("));
    // Numeric export uses direct fast path
    assert!(js.contains("return __wasm_exports.add(...args);"));
    // String & JSON exports auto-marshal across linear memory
    assert!(js.contains("const __s0 = __wasm_write_str(args[0]); __wargs.push(__s0[0], __s0[1]);"));
    assert!(js.contains("return __wasm_unpack_str(__wres);"));
    assert!(js.contains("const __j0 = __wasm_write_json(args[0]); __wargs.push(__j0[0], __j0[1]);"));
    assert!(js.contains("return __wasm_unpack_json(__wres);"));
}

#[test]
fn test_v040_native_ctypes_string_marshaling_support() {
    let rust_code = r#"
// pub extern "C" fn commented_out(x: i32) -> i32 { x }
#[no_mangle]
pub extern "C" fn greet_c(name: *const c_char, repeat: i32) -> *const c_char { name }
"#;
    let funcs = parse_exported_functions(rust_code);
    assert_eq!(funcs.len(), 1);
    assert_eq!(funcs[0].name, "greet_c");
    assert_eq!(funcs[0].params[0].type_name, "*const c_char");
    assert_eq!(funcs[0].return_type, "*const c_char");

    let py = generate_ctypes_bindings(&funcs);
    assert!(py.contains("\"*const c_char\": ctypes.c_char_p"));
    assert!(py.contains("a.encode(\"utf-8\") if isinstance(a, str) else a"));
    assert!(py.contains("_res.decode(\"utf-8\", errors=\"replace\")"));
}

#[test]
fn test_v040_python_package_and_pep427_wheel_builder() {
    let manifest_dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wheel_script = manifest_dir.join("scripts/build_wheel.py");
    assert!(wheel_script.is_file(), "missing scripts/build_wheel.py");
    assert!(manifest_dir.join("pyproject.toml").is_file(), "missing pyproject.toml");
    assert!(manifest_dir.join(".cargo/config.toml").is_file(), "missing .cargo/config.toml");
    assert!(manifest_dir.join(".github/workflows/ci.yml").is_file(), "missing ci.yml");
    assert!(manifest_dir.join(".github/workflows/release.yml").is_file(), "missing release.yml");

    let bin_path = Path::new(env!("CARGO_BIN_EXE_zvelte"));
    assert!(bin_path.is_file(), "expected compiled zvelte binary at {:?}", bin_path);

    let tmp = TempDir::new("pep427_wheel");
    let wheel_dir = tmp.path().join("wheels");

    let build_out = Command::new("python3")
        .arg(&wheel_script)
        .arg("--binary")
        .arg(bin_path)
        .arg("--out-dir")
        .arg(&wheel_dir)
        .output()
        .expect("run scripts/build_wheel.py");
    assert!(
        build_out.status.success(),
        "build_wheel.py failed: {}",
        String::from_utf8_lossy(&build_out.stderr)
    );

    // Exercise the host's real packaging path, including Windows .exe wheels.
    let wheels: Vec<_> = fs::read_dir(&wheel_dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "whl"))
        .collect();
    assert_eq!(wheels.len(), 1, "expected exactly one platform wheel");
    let whl_path = &wheels[0];

    // Verify PEP 427 contents, every SHA-256 RECORD digest, and live `python3 -m zvelte --version` execution
    let extract_dir = tmp.path().join("site_packages");
    let verify_script = r#"
import base64, hashlib, os, subprocess, sys, zipfile

whl, extract_dir, expected_ver = sys.argv[1:4]
binary_name = "zvelte.exe" if os.name == "nt" else "zvelte"
dist_info = f"zvelte-{expected_ver}.dist-info"
with zipfile.ZipFile(whl, "r") as zf:
    names = set(zf.namelist())
    for req in [
        "zvelte/__init__.py",
        "zvelte/__main__.py",
        "zvelte/cli.py",
        f"zvelte/bin/{binary_name}",
        f"{dist_info}/METADATA",
        f"{dist_info}/WHEEL",
        f"{dist_info}/entry_points.txt",
        f"{dist_info}/RECORD",
    ]:
        assert req in names, f"missing {req} in wheel"

    metadata = zf.read(f"{dist_info}/WHEEL").decode("utf-8").splitlines()
    tag, = [line.removeprefix("Tag: ") for line in metadata if line.startswith("Tag: ")]
    assert tag.startswith("py3-none-")
    assert os.path.basename(whl) == f"zvelte-{expected_ver}-{tag}.whl"
    if os.name == "nt":
        assert tag.startswith("py3-none-win"), tag

    # Verify every SHA-256 entry in PEP 427 RECORD
    record_lines = zf.read(f"{dist_info}/RECORD").decode("utf-8").strip().splitlines()
    for line in record_lines:
        arc, digest_field, size_field = line.split(",")
        if arc.endswith("/RECORD"):
            assert digest_field == "" and size_field == ""
            continue
        data = zf.read(arc)
        expected_b64 = base64.urlsafe_b64encode(hashlib.sha256(data).digest()).rstrip(b"=").decode("ascii")
        assert digest_field == f"sha256={expected_b64}", f"hash mismatch for {arc}"
        assert int(size_field) == len(data), f"size mismatch for {arc}"

    zf.extractall(extract_dir)

env = os.environ.copy()
env["PYTHONPATH"] = extract_dir
env.pop("ZVELTE_BIN", None)
res_cli = subprocess.run([sys.executable, "-m", "zvelte", "--version"], env=env, capture_output=True, text=True, check=True)
assert res_cli.stdout.strip() == f"zvelte version {expected_ver}", f"got: {res_cli.stdout}"

res_api = subprocess.run([sys.executable, "-c", "import zvelte; print(zvelte.version())"], env=env, capture_output=True, text=True, check=True)
assert res_api.stdout.strip() == f"zvelte version {expected_ver}", f"got: {res_api.stdout}"
print("PEP427_OK")
"#;

    let verify_out = Command::new("python3")
        .arg("-c")
        .arg(verify_script)
        .arg(whl_path)
        .arg(&extract_dir)
        .arg(VERSION)
        .output()
        .expect("verify PEP 427 wheel");
    assert!(
        verify_out.status.success(),
        "wheel verification failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&verify_out.stdout),
        String::from_utf8_lossy(&verify_out.stderr)
    );
    assert!(String::from_utf8_lossy(&verify_out.stdout).contains("PEP427_OK"));
}
