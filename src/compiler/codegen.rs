use std::path::{Path, PathBuf};
use crate::config::toml_parser::parse_app_toml;
use crate::config::types::{AppConfig, Renderer};
use crate::semantic::analyzer::validate_component;
use crate::source::ast::*;
use super::components::{compile_graph_styles, load_component_graph};
use super::js_codegen::JsCodegen;
use super::native_compiler::{
    compile_native_library, generate_ctypes_bindings, parse_exported_functions,
};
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
    let mut out = String::with_capacity(3800 + ctypes_code.len() + user_code.len());
    out.push_str(
        r#"#!/usr/bin/env python3
import sys
import json
import traceback
import asyncio
import inspect

"#,
    );
    out.push_str(ctypes_code);
    out.push_str("\n\n# === Zvelte User Python Server Logic ===\n");
    out.push_str(user_code);
    out.push_str(
        r#"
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
        return {"error": "Missing 'method' in RPC request"}
    func = globals().get(method)
    if not func or not callable(func):
        return {"error": f"Function '{method}' not found on Python server"}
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
        return {"result": res}
    except Exception as e:
        return {"error": str(e), "traceback": traceback.format_exc()}

def _emit_line(obj):
    sys.stdout.write(json.dumps(obj) + "\n")
    sys.stdout.flush()

def handle_rpc_stream(payload):
    method = payload.get("method")
    params = payload.get("params", [])
    req_id = payload.get("id")
    if not method:
        err = {"error": "Missing 'method' in RPC stream request"}
        if req_id is not None:
            err["id"] = req_id
        _emit_line(err)
        return
    func = globals().get(method)
    if not func or not callable(func):
        err = {"error": f"Function '{method}' not found on Python server"}
        if req_id is not None:
            err["id"] = req_id
        _emit_line(err)
        return
    try:
        res = _invoke_callable(func, params)
        if inspect.isgenerator(res):
            for chunk in res:
                msg = {"chunk": chunk}
                if req_id is not None:
                    msg["id"] = req_id
                _emit_line(msg)
        elif inspect.isasyncgen(res):
            async def _drain():
                async for chunk in res:
                    msg = {"chunk": chunk}
                    if req_id is not None:
                        msg["id"] = req_id
                    _emit_line(msg)
            asyncio.run(_drain())
        elif inspect.iscoroutine(res):
            val = asyncio.run(res)
            msg = {"chunk": val}
            if req_id is not None:
                msg["id"] = req_id
            _emit_line(msg)
        else:
            msg = {"chunk": res}
            if req_id is not None:
                msg["id"] = req_id
            _emit_line(msg)
        done = {"done": True}
        if req_id is not None:
            done["id"] = req_id
        _emit_line(done)
    except Exception as e:
        err = {"error": str(e), "traceback": traceback.format_exc()}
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
                _emit_line({"error": str(err)})
    except KeyboardInterrupt:
        sys.exit(0)

if __name__ == "__main__":
    main()
"#,
    );
    out
}

#[inline]
fn fnv1a_8hex(data: &[u8]) -> [u8; 8] {
    let mut hash: u32 = 0x811c_9dc5;
    for &b in data {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    [
        HEX[((hash >> 28) & 0xf) as usize],
        HEX[((hash >> 24) & 0xf) as usize],
        HEX[((hash >> 20) & 0xf) as usize],
        HEX[((hash >> 16) & 0xf) as usize],
        HEX[((hash >> 12) & 0xf) as usize],
        HEX[((hash >> 8) & 0xf) as usize],
        HEX[((hash >> 4) & 0xf) as usize],
        HEX[(hash & 0xf) as usize],
    ]
}

pub fn build_project(project_dir: &Path, output_dir_name: &str) -> Result<BuildResult, String> {
    let toml_path = project_dir.join("app.toml");
    let toml_content = std::fs::read_to_string(&toml_path)
        .map_err(|e| format!("failed to read app.toml: {}", e))?;
    let config = parse_app_toml(&toml_content).map_err(|e| format!("invalid app.toml: {}", e))?;
    build_project_with_config(project_dir, &config, output_dir_name)
}

pub fn build_project_with_config(
    project_dir: &Path,
    config: &AppConfig,
    output_dir_name: &str,
) -> Result<BuildResult, String> {
    let graph = load_component_graph(project_dir, &config.project.entry)?;
    let watch_paths = graph.watch_paths();

    for loaded in &graph.components {
        validate_component(&loaded.component, config, &loaded.child_imports)
            .map_err(|e| format!("semantic error in {}: {}", loaded.rel_path, e))?;
    }

    let out_dir = project_dir.join(output_dir_name);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create output dir {:?}: {}", out_dir, e))?;

    let mut wasm_code_parts: Vec<&str> = Vec::new();
    for loaded in &graph.components {
        for script in &loaded.component.scripts {
            if script.lang == ScriptLang::Rust
                && (script.context == ScriptContext::Wasm
                    || (config.app.renderer == Renderer::Wasm
                        && script.context == ScriptContext::Native))
            {
                wasm_code_parts.push(script.code.as_str());
            }
        }
    }

    let mut wasm_bytes = 0usize;
    let mut wasm_bridge_js = String::new();
    let wasm_path = out_dir.join("app.wasm");
    if !wasm_code_parts.is_empty() {
        let merged_wasm = if wasm_code_parts.len() == 1 {
            std::borrow::Cow::Borrowed(wasm_code_parts[0])
        } else {
            std::borrow::Cow::Owned(wasm_code_parts.join("\n\n"))
        };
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
        let h_bytes = fnv1a_8hex(codegen_out.js.as_bytes());
        let hash = unsafe { std::str::from_utf8_unchecked(&h_bytes) };
        let hashed_js = format!("app.{}.js", hash);
        let hashed_map = format!("app.{}.js.map", hash);
        let rewritten_html = codegen_out.html.replacen(
            "<script src=\"app.js\"></script>",
            &format!("<script src=\"{}\"></script>", hashed_js),
            1,
        );
        let rewritten_js = codegen_out.js.replacen(
            "//# sourceMappingURL=app.js.map",
            &format!("//# sourceMappingURL={}", hashed_map),
            1,
        );
        (rewritten_html, rewritten_js, hashed_js, hashed_map)
    } else {
        (
            codegen_out.html,
            codegen_out.js,
            "app.js".to_string(),
            "app.js.map".to_string(),
        )
    };

    if let Ok(entries) = std::fs::read_dir(&out_dir) {
        for entry in entries.flatten() {
            let fname = entry.file_name();
            if let Some(fstr) = fname.to_str() {
                if fstr.starts_with("app.")
                    && (fstr.ends_with(".js") || fstr.ends_with(".js.map"))
                    && fstr != js_name
                    && fstr != map_name
                {
                    let _ = std::fs::remove_file(entry.path());
                }
            }
        }
    }

    std::fs::write(out_dir.join("index.html"), &final_html)
        .map_err(|e| format!("failed to write index.html: {}", e))?;

    std::fs::write(out_dir.join(&js_name), &final_js)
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

    let mut native_code_parts: Vec<&str> = Vec::new();
    let mut python_code_parts: Vec<&str> = Vec::new();
    for loaded in &graph.components {
        for script in &loaded.component.scripts {
            if script.lang == ScriptLang::Rust
                && script.context == ScriptContext::Native
                && config.app.renderer != Renderer::Wasm
            {
                native_code_parts.push(script.code.as_str());
            } else if script.lang == ScriptLang::Python && script.context == ScriptContext::Server {
                python_code_parts.push(script.code.as_str());
            }
        }
    }

    let mut native_bytes = 0;
    let mut ctypes_code = String::new();
    let has_native = !native_code_parts.is_empty();
    if has_native {
        let merged_rust = if native_code_parts.len() == 1 {
            std::borrow::Cow::Borrowed(native_code_parts[0])
        } else {
            std::borrow::Cow::Owned(native_code_parts.join("\n\n"))
        };
        match compile_native_library(&out_dir, &merged_rust) {
            Ok(bytes) => native_bytes = bytes,
            Err(e) => eprintln!("  ! Warning: could not run 'rustc' ({})", e),
        }
        let native_funcs = parse_exported_functions(&merged_rust);
        ctypes_code = generate_ctypes_bindings(&native_funcs);
    }

    let mut worker_bytes = 0;
    if !python_code_parts.is_empty() || has_native {
        let merged_py = if python_code_parts.len() == 1 {
            std::borrow::Cow::Borrowed(python_code_parts[0])
        } else {
            std::borrow::Cow::Owned(python_code_parts.join("\n\n"))
        };
        let worker_code = generate_python_worker(&merged_py, &ctypes_code);
        std::fs::write(out_dir.join("worker.py"), &worker_code)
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
