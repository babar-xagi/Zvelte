use zvelte::compiler::js_codegen::JsCodegen;
use zvelte::compiler::minify::minify_html;
use zvelte::config::toml_parser::parse_app_toml;
use zvelte::semantic::analyzer::analyze;
use zvelte::source::parser::parse_component;

#[test]
fn each_key_can_use_row_members_and_nested_calls() {
    let source = r#"<script>
let items = [{id: 42, details: {name: "First"}}];
function getKey(entry) { return entry.id; }
</script>
{#each items as item, i (getKey(item))}<p>{i} {item.details.name}</p>{/each}"#;
    let comp = parse_component(source).unwrap();
    let cfg = parse_app_toml("").unwrap();
    analyze(comp.clone(), &cfg).unwrap();
    let js = JsCodegen::new(&comp, "keys").generate_js();
    assert!(js.contains("return (getKey(item));"));
    assert!(js.contains("function __keyed("));
    let invalid = source.replace("(getKey(item))", "(missing.id)");
    assert!(analyze(parse_component(&invalid).unwrap(), &cfg).is_err());
    assert!(parse_component(&source.replace("(getKey(item))", "()")).is_err());
}

#[test]
fn no_list_or_hydration_helpers_in_simple_client_app() {
    let comp = parse_component("<script>let n = 1;</script><p>{n}</p>").unwrap();
    let js = JsCodegen::new(&comp, "text").generate_js();
    assert!(!js.contains("function __keyed("));
    assert!(!js.contains("function __take("));
}

#[test]
fn html_minification_preserves_prerendered_whitespace() {
    let content = "<pre>one\n   two\n\n</pre>\n  <em>three</em>";
    let html = format!(r#"<div id="app" data-zvelte-ssr="true">{content}</div>"#);
    assert!(minify_html(&html).contains(content));
}
