use std::collections::HashSet;
use std::path::{Path, PathBuf};
use crate::source::ast::*;
use crate::config::toml_parser::parse_app_toml;
use crate::semantic::analyzer::analyze_with_imports;
use super::components::{compile_graph_styles, load_component_graph};
use super::js_codegen::JsCodegen;
use super::native_compiler::{compile_native_library, generate_ctypes_bindings, parse_exported_functions};

pub struct BuildResult {
    pub output_dir: String,
    pub html_bytes: usize,
    pub js_bytes: usize,
    pub source_map_bytes: usize,
    pub worker_bytes: usize,
    pub native_bytes: usize,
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

def handle_rpc(payload):
    method = payload.get("method")
    params = payload.get("params", [])
    if not method:
        return {{"error": "Missing 'method' in RPC request"}}
    func = globals().get(method)
    if not func or not callable(func):
        return {{"error": f"Function '{{method}}' not found on Python server"}}
    try:
        if isinstance(params, list):
            res = func(*params)
        elif isinstance(params, dict):
            res = func(**params)
        else:
            res = func(params)
        if inspect.iscoroutine(res):
            res = asyncio.run(res)
        return {{"result": res}}
    except Exception as e:
        return {{"error": str(e), "traceback": traceback.format_exc()}}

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
                res = handle_rpc(req)
                if "id" in req:
                    res["id"] = req["id"]
                sys.stdout.write(json.dumps(res) + "\n")
                sys.stdout.flush()
            except Exception as err:
                sys.stdout.write(json.dumps({{"error": str(err)}}) + "\n")
                sys.stdout.flush()
    except KeyboardInterrupt:
        sys.exit(0)

if __name__ == "__main__":
    main()
"#,
        ctypes_code, user_code
    )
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

    // 5. Compile unified CSS (Tailwind CSS + UnoCSS + per-component scoped CSS) & generate JS + source map
    let styles = compile_graph_styles(&graph, &config.tailwind, &config.unocss, Some(project_dir))?;
    let codegen_out = JsCodegen::generate_graph_bundle(
        &config.project.name,
        &graph,
        &styles,
        &config.unocss,
        config.build.minify,
        config.build.source_maps,
    );

    let html_path = out_dir.join("index.html");
    std::fs::write(&html_path, &codegen_out.html)
        .map_err(|e| format!("failed to write index.html: {}", e))?;

    let js_path = out_dir.join("app.js");
    std::fs::write(&js_path, &codegen_out.js)
        .map_err(|e| format!("failed to write app.js: {}", e))?;

    let mut source_map_bytes = 0usize;
    let map_path = out_dir.join("app.js.map");
    if let Some(ref map_json) = codegen_out.source_map {
        std::fs::write(&map_path, map_json)
            .map_err(|e| format!("failed to write app.js.map: {}", e))?;
        source_map_bytes = map_json.len();
    } else if map_path.exists() {
        let _ = std::fs::remove_file(&map_path);
    }

    // 6. Merge native Rust & Python server scripts across all components in the graph
    let mut native_code_parts = Vec::new();
    let mut python_code_parts = Vec::new();
    for loaded in &graph.components {
        for script in &loaded.component.scripts {
            if script.lang == ScriptLang::Rust && script.context == ScriptContext::Native {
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

    // 7. Write worker.py if Python server scripts or native Rust scripts exist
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
        html_bytes: codegen_out.html.len(),
        js_bytes: codegen_out.js.len(),
        source_map_bytes,
        worker_bytes,
        native_bytes,
        tailwind_utilities: styles.tailwind_utilities,
        unocss_rules: styles.unocss_rules,
        component_count: graph.components.len(),
        watch_paths,
    })
}
