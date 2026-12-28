use zvelte::compiler::js_codegen::JsCodegen;
use zvelte::config::toml_parser::parse_app_toml;
use zvelte::semantic::analyzer::analyze;
use zvelte::source::ast::ScriptContext;
use zvelte::source::parser::{ParseError, parse_component};

fn browser(source: &str) -> String {
    let comp = parse_component(source).unwrap();
    analyze(comp.clone(), &parse_app_toml("").unwrap()).unwrap();
    assert!(
        comp.scripts
            .iter()
            .all(|s| s.context == ScriptContext::Client)
    );
    let js = JsCodegen::new(&comp, "ui").generate_js();
    assert!(!js.contains("/api/rpc"));
    js
}

#[test]
fn simple_counter_needs_no_python_runtime_or_double_flush() {
    let js = browser(
        r#"<script lang="py">
        count = 0
        def increment():
            count += 1
        def reset():
            count = 0
    </script>
    <button onclick={increment}>{count}</button>
    <button onclick={reset}>Reset</button>"#,
    );
    assert!(js.contains("state.count += 1;"));
    assert!(js.contains("increment(); update();"));
    assert!(!js.contains("__py_"));
    assert!(!js.contains("typeof update"));
}

#[test]
fn lexical_scope_and_counted_loops() {
    let js = browser(
        r#"<script lang="python" context="client">
        count = 0
        def total(count):
            value = 0
            for i in range(1, count):
                value += i
            return value
        def compute():
            count = total(6)
    </script><button onclick={compute}>{count}</button>"#,
    );
    assert!(js.contains("state.count = total(6)"));
    assert!(js.contains("__end=count"));
    assert!(!js.contains("__py_range"));
    assert!(!js.contains("state.value"));
}

#[test]
fn eliminates_intermediate_filtered_list_and_unused_helpers() {
    let js = browser(include_str!("../examples/python-frontend/app.zvelte"));
    assert!(js.contains("__py_count(state.tasks,"));
    assert_eq!(js.matches("function __py_truth(").count(), 1);
    assert!(!js.contains("__py_mul"));
    assert!(!js.contains("state.remaining = __py_len"));
}

#[test]
fn server_calls_stay_separate_from_the_client() {
    let app = parse_component(
        r#"<script lang="py">
        value = None
        async def load():
            value = await get_value()
    </script>
    <script context="server">
        import os
        def get_value():
            return os.getenv("ONLY_ON_SERVER")
    </script>
    <button onclick={load}>{value}</button>"#,
    )
    .unwrap();
    let js = JsCodegen::new(&app, "rpc").generate_js();
    assert!(js.contains("await get_value()"));
    assert!(!js.contains("ONLY_ON_SERVER"));
    assert!(!js.contains("async function load_stream"));
    assert_eq!(app.scripts[1].context, ScriptContext::Server);
}

#[test]
fn unsupported_or_invalid_python_gives_a_compile_error() {
    for code in [
        "count = 0\ndef inc(:",
        "def read():\n    return missing",
        "import os",
        "class Widget: pass",
        "def update(): pass",
        "n = derived(1)\ndef modify():\n    n = 2",
    ] {
        let source = format!("<script lang='py' context='client'>{code}</script><p>Example</p>");
        let err = parse_component(&source).unwrap_err();
        assert!(
            matches!(err, ParseError::PythonClient(_)) && err.to_string().contains("script line"),
            "{err}"
        );
    }
}
