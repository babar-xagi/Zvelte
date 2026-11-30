use std::collections::HashSet;
use std::path::{Path, PathBuf};
use crate::source::ast::*;
use crate::config::toml_parser::parse_app_toml;
use crate::config::types::Renderer;
use crate::semantic::analyzer::analyze_with_imports;
use super::components::{compile_graph_styles, load_component_graph};
use super::js_codegen::JsCodegen;
use super::native_compiler::{compile_native_library, generate_ctypes_bindings, parse_exported_functions};
use super::wasm_compiler::{compile_wasm_module, generate_wasm_js_bridge};

pub struct BuildResult {
    pub output_dir: String,
    pub js_filename: String,
    pub html_bytes: usize,
    pub js_bytes: usize,
    pub source_map_bytes: usize,
    pub worker_bytes: usize,
    pub native_bytes: usize,
    pub wasm_bytes: usize,
    pub tailwind_utilities: usize,
    pub unocss_rules: usize,
    pub component_count: usize,
    pub watch_paths: Vec<PathBuf>,
}

pub fn generate_python_worker(user_code: &str, ctypes_code: &str) -> String {
    format!(
        r#"#!/usr/bin/env python3
import sys
import json
import traceback
import asyncio
import inspect

{}

# === Zvelte User Python Server Logic ===
{}
# =======================================

def _invoke_callable(func, params):
    if isinstance(params, list):
        return func(*params)
    elif isinstance(params, dict):
        return func(**params)
    return func(params)

def handle_rpc(payload):
    method = payload.get("method")
    params = payload.get("params", [])
    if not method:
        return {{"error": "Missing 'method' in RPC request"}}
    func = globals().get(method)
    if not func or not callable(func):
        return {{"error": f"Function '{{method}}' not found on Python server"}}
    try:
        res = _invoke_callable(func, params)
        if inspect.isgenerator(res):
            res = list(res)
        elif inspect.isasyncgen(res):
            async def _collect():
                items = []
                async for item in res:
                    items.append(item)
                return items
            res = asyncio.run(_collect())
        elif inspect.iscoroutine(res):
            res = asyncio.run(res)
        return {{"result": res}}
    except Exception as e:
        return {{"error": str(e), "traceback": traceback.format_exc()}}

def _emit_line(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

def handle_rpc_stream(payload):
    method = payload.get("method")
    params = payload.get("params", [])
    req_id = payload.get("id")
    if not method:
        err = {{"error": "Missing 'method' in RPC stream request"}}
        if req_id is not None:
            err["id"] = req_id
        _emit_line(err)
        return
    func = globals().get(method)
    if not func or not callable(func):
        err = {{"error": f"Function '{{method}}' not found on Python server"}}
        if req_id is not None:
            err["id"] = req_id
        _emit_line(err)
        return
    try:
        res = _invoke_callable(func, params)
        if inspect.isgenerator(res):
            for chunk in res:
                msg = {{"chunk": chunk}}
                if req_id is not None:
                    msg["id"] = req_id
                _emit_line(msg)
        elif inspect.isasyncgen(res):
            async def _drain():
                async for chunk in res:
                    msg = {{"chunk": chunk}}
                    if req_id is not None:
                        msg["id"] = req_id
                    _emit_line(msg)
            asyncio.run(_drain())
        elif inspect.iscoroutine(res):
            val = asyncio.run(res)
            msg = {{"chunk": val}}
            if req_id is not None:
                msg["id"] = req_id
            _emit_line(msg)
        else:
            msg = {{"chunk": res}}
            if req_id is not None:
                msg["id"] = req_id
            _emit_line(msg)
        done = {{"done": True}}
        if req_id is not None:
            done["id"] = req_id
        _emit_line(done)
    except Exception as e:
        err = {{"error": str(e), "traceback": traceback.format_exc()}}
        if req_id is not None:
            err["id"] = req_id
        _emit_line(err)

def main():
    try:
        while True:
            line = sys.stdin.readline()
            if not line:
                break
            line = line.strip()
            if not line:
                continue
            try:
                req = json.loads(line)
                if req.get("stream"):
                    handle_rpc_stream(req)
                else:
                    res = handle_rpc(req)
                    if "id" in req:
                        res["id"] = req["id"]
                    _emit_line(res)
            except Exception as err:
                _emit_line({{"error": str(err)}})
    except KeyboardInterrupt:
        sys.exit(0)

if __name__ == "__main__":
    main()
"#,
        ctypes_code, user_code
    )
}

fn fnv1a_8hex(data: &[u8]) -> String {
    let mut hash: u32 = 0x811c9dc5;
    for &b in data {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    format!("{:08x}", hash)
}

pub fn build_project(project_dir: &Path, output_dir_name: &str) -> Result<BuildResult, String> {
    // 1. Read app.toml
    let toml_path = project_dir.join("app.toml");
    let toml_content = std::fs::read_to_string(&toml_path)
        .map_err(|e| format!("failed to read app.toml: {}", e))?;
    let config = parse_app_toml(&toml_content)
        .map_err(|e| format!("invalid app.toml: {}", e))?;

    // 2. Load component graph (entry + all transitive imported `.zvelte` components)
    let graph = load_component_graph(project_dir, &config.project.entry)?;
    let watch_paths = graph.watch_paths();

    // 3. Semantic analysis across all components in graph
    for loaded in &graph.components {
        let import_set: HashSet<String> = loaded.child_imports.keys().cloned().collect();
        let _ = analyze_with_imports(loaded.component.clone(), &config, &import_set)
            .map_err(|e| format!("semantic error in {}: {}", loaded.rel_path, e))?;
    }

    // 4. Create output directory
    let out_dir = project_dir.join(output_dir_name);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create output dir {:?}: {}", out_dir, e))?;

    // 5. Compile optional WebAssembly (`wasm32`) blocks across the graph
    let mut wasm_code_parts = Vec::new();
    for loaded in &graph.components {
        for script in &loaded.component.scripts {
            if script.lang == ScriptLang::Rust
                && (script.context == ScriptContext::Wasm
                    || (config.app.renderer == Renderer::Wasm && script.context == ScriptContext::Native))
            {
                wasm_code_parts.push(script.code.clone());
            }
        }
    }

    let mut wasm_bytes = 0usize;
    let mut wasm_bridge_js = String::new();
    let wasm_path = out_dir.join("app.wasm");
    if !wasm_code_parts.is_empty() {
        let merged_wasm = wasm_code_parts.join("\n\n");
        let wasm_out = compile_wasm_module(&merged_wasm, Some(&out_dir))?;
        wasm_bytes = wasm_out.wasm_bytes.len();
        std::fs::write(&wasm_path, &wasm_out.wasm_bytes)
            .map_err(|e| format!("failed to write app.wasm: {}", e))?;
        wasm_bridge_js = generate_wasm_js_bridge(
            &wasm_out.exported_functions,
            &wasm_out.wasm_bytes,
            "app.wasm",
        );
    } else if wasm_path.exists() {
        let _ = std::fs::remove_file(&wasm_path);
    }

    // 6. Compile unified CSS (Tailwind CSS + UnoCSS + per-component scoped CSS) & generate JS + source map
    let styles = compile_graph_styles(&graph, &config.tailwind, &config.unocss, Some(project_dir))?;
    let codegen_out = JsCodegen::generate_graph_bundle_with_wasm(
        &config.project.name,
        &graph,
        &styles,
        &config.unocss,
        config.build.minify,
        config.build.source_maps,
        &wasm_bridge_js,
    );

    let (final_html, final_js, js_name, map_name) = if config.build.asset_hashing {
        let hash = fnv1a_8hex(codegen_out.js.as_bytes());
        let hashed_js = format!("app.{}.js", hash);
        let hashed_map = format!("app.{}.js.map", hash);
        let rewritten_html = codegen_out
            .html
            .replace("<script src=\"app.js\"></script>", &format!("<script src=\"{}\"></script>", hashed_js));
        let rewritten_js = codegen_out
            .js
            .replace("//# sourceMappingURL=app.js.map", &format!("//# sourceMappingURL={}", hashed_map));
        (rewritten_html, rewritten_js, hashed_js, hashed_map)
    } else {
        (codegen_out.html, codegen_out.js, "app.js".to_string(), "app.js.map".to_string())
    };

    // Clean stale `app*.js` / `app*.js.map` if hashing mode toggled
    if let Ok(entries) = std::fs::read_dir(&out_dir) {
        for entry in entries.flatten() {
            let fname = entry.file_name().to_string_lossy().to_string();
            if fname.starts_with("app.")
                && (fname.ends_with(".js") || fname.ends_with(".js.map"))
                && fname != js_name
                && fname != map_name
            {
                let _ = std::fs::remove_file(entry.path());
            }
        }
    }

    let html_path = out_dir.join("index.html");
    std::fs::write(&html_path, &final_html)
        .map_err(|e| format!("failed to write index.html: {}", e))?;

    let js_path = out_dir.join(&js_name);
    std::fs::write(&js_path, &final_js)
        .map_err(|e| format!("failed to write {}: {}", js_name, e))?;

    let mut source_map_bytes = 0usize;
    let map_path = out_dir.join(&map_name);
    if let Some(ref map_json) = codegen_out.source_map {
        std::fs::write(&map_path, map_json)
            .map_err(|e| format!("failed to write {}: {}", map_name, e))?;
        source_map_bytes = map_json.len();
    } else if map_path.exists() {
        let _ = std::fs::remove_file(&map_path);
    }

    // 7. Merge native Rust & Python server scripts across all components in the graph
    let mut native_code_parts = Vec::new();
    let mut python_code_parts = Vec::new();
    for loaded in &graph.components {
        for script in &loaded.component.scripts {
            if script.lang == ScriptLang::Rust && script.context == ScriptContext::Native && config.app.renderer != Renderer::Wasm {
                native_code_parts.push(script.code.clone());
            } else if script.lang == ScriptLang::Python && script.context == ScriptContext::Server {
                python_code_parts.push(script.code.clone());
            }
        }
    }

    let mut native_bytes = 0;
    let mut ctypes_code = String::new();
    let has_native = !native_code_parts.is_empty();
    if has_native {
        let merged_rust = native_code_parts.join("\n\n");
        match compile_native_library(&out_dir, &merged_rust) {
            Ok(bytes) => native_bytes = bytes,
            Err(e) => eprintln!("  ! Warning: could not run 'rustc' ({})", e),
        }
        let native_funcs = parse_exported_functions(&merged_rust);
        ctypes_code = generate_ctypes_bindings(&native_funcs);
    }

    // 8. Write worker.py if Python server scripts or native Rust scripts exist
    let mut worker_bytes = 0;
    if !python_code_parts.is_empty() || has_native {
        let merged_py = python_code_parts.join("\n\n");
        let worker_code = generate_python_worker(&merged_py, &ctypes_code);
        let worker_path = out_dir.join("worker.py");
        std::fs::write(&worker_path, &worker_code)
            .map_err(|e| format!("failed to write worker.py: {}", e))?;
        worker_bytes = worker_code.len();
    }

    Ok(BuildResult {
        output_dir: output_dir_name.to_string(),
        js_filename: js_name,
        html_bytes: final_html.len(),
        js_bytes: final_js.len(),
        source_map_bytes,
        worker_bytes,
        native_bytes,
        wasm_bytes,
        tailwind_utilities: styles.tailwind_utilities,
        unocss_rules: styles.unocss_rules,
        component_count: graph.components.len(),
        watch_paths,
    })
}
