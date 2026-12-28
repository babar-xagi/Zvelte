use std::path::{Path, PathBuf};
use crate::config::toml_parser::parse_app_toml;
use crate::config::types::{AppConfig, Renderer};
use crate::semantic::analyzer::validate_component;
use crate::source::ast::*;
use super::components::{compile_graph_styles, load_cached};
use super::js_codegen::JsCodegen;
use super::minify::minify_html;
use super::native_compiler::{
    compile_native_library, generate_ctypes_bindings, parse_exported_functions,
};
use super::ssr::render_graph_ssr;
use super::wasm_compiler::{compile_wasm_module, generate_wasm_js_bridge};

#[derive(Clone)]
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
    pub ssr_pages: usize,
    pub uses_routing: bool,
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

_zv_production = sys.argv[1:2] == ["--zvelte-serve"]
_zv_output = sys.stdout
_zv_principal = None
def zvelte_user():
    return _zv_principal

if _zv_production:
    sys.stdout = sys.stderr  # Keep user print() calls off the RPC channel.

"#,
    );
    out.push_str(ctypes_code);
    out.push_str("\n\n# === Zvelte User Python Server Logic ===\n");
    out.push_str(user_code);
    out.push_str(
        r#"
# =======================================

if _zv_production:
    _zv_allowed = {}
    for _zv_name in sys.argv[2:]:
        _zv_func = globals().get(_zv_name)
        if (_zv_name.startswith("_") or not inspect.isfunction(_zv_func)
                or _zv_func.__module__ != __name__):
            raise RuntimeError("Invalid RPC export: " + _zv_name)
        _zv_allowed[_zv_name] = _zv_func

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
    func = (_zv_allowed if _zv_production else globals()).get(method)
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
    if _zv_production:
        if "error" in obj:
            print(obj.get("traceback", "RPC failed"), file=sys.stderr)
            obj = {"error": "RPC failed"}
        line = json.dumps(obj, allow_nan=False, separators=(",", ":"))
    else:
        line = json.dumps(obj)
    _zv_output.write(line + "\n")
    _zv_output.flush()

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
    func = (_zv_allowed if _zv_production else globals()).get(method)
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
    global _zv_principal
    if _zv_production:
        if "_native_lib" in globals() and _native_lib is None:
            raise RuntimeError("Cannot load native library")
        _emit_line({"ready": True})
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
                _zv_principal = (req.get("principal") or None) if _zv_production else None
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
    build_cached(project_dir, config, output_dir_name, None)
}

pub(crate) fn build_cached(
    project_dir: &Path,
    config: &AppConfig,
    output_dir_name: &str,
    mut cache: Option<&mut super::incremental::DevCache>,
) -> Result<BuildResult, String> {
    let mut graph = load_cached(project_dir, &config.project.entry, cache.as_mut().map(|c| &mut c.parsed))?;
    let watch_paths = graph.watch_paths();

    for loaded in &graph.components {
        validate_component(&loaded.component, config, &loaded.child_imports)
            .map_err(|e| format!("semantic error in {}: {}", loaded.rel_path, e))?;
    }

    let out_dir = project_dir.join(output_dir_name);
    std::fs::create_dir_all(&out_dir)
        .map_err(|e| format!("failed to create output dir {:?}: {}", out_dir, e))?;

    let hot = cache.is_some() && config.dev.hot_reload && !config.build.ssr
        && config.routing.prerender.is_empty()
        && graph.components.iter().all(|c| c.component.scripts.iter()
            .all(|s| (s.context == ScriptContext::Client && s.lang == ScriptLang::Js)
                || (s.context == ScriptContext::Server && s.lang == ScriptLang::Python)));
    let mut factories = Vec::new();
    let mut texts = Vec::new();
    if let Some(c) = cache.as_mut() {
        c.patch = None;
        if hot {
            super::incremental::extract(&mut graph, &mut texts);
            factories = super::incremental::split_handlers(&mut graph);
            if c.reusable(config, &graph, &out_dir) {
                let result = c.update_text(texts);
                c.set_handlers(factories);
                return Ok(result);
            }
        }
        c.invalidate_artifacts();
    }

    // Never let a failed rebuild or a stale worker turn into a new deployment.
    let manifest = out_dir.join(".zvelte-build");
    if manifest.exists() {
        std::fs::remove_file(&manifest).map_err(|e| e.to_string())?;
    }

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
    let expand_groups =
        config.unocss.enabled && config.unocss.mode != "off" && config.unocss.variant_group;
    let ssr_enabled = config.build.ssr || !config.routing.prerender.is_empty();
    let root_ssr = if ssr_enabled {
        Some(render_graph_ssr(&graph, "/", expand_groups))
    } else {
        None
    };

    let codegen_out = JsCodegen::generate_graph_bundle_full(
        &config.project.name,
        &graph,
        &styles,
        &config.unocss,
        &config.routing,
        config.build.minify,
        config.build.source_maps,
        &wasm_bridge_js,
        root_ssr.as_deref(),
    );

    let (final_html, final_js, js_name, map_name) = if config.build.asset_hashing {
        let h_bytes = fnv1a_8hex(codegen_out.js.as_bytes());
        let hash = unsafe { std::str::from_utf8_unchecked(&h_bytes) };
        let hashed_js = format!("app.{}.js", hash);
        let hashed_map = format!("app.{}.js.map", hash);
        let mut rewritten_html = codegen_out.html;
        if let Some(i) = rewritten_html.rfind("app.js\"></script>") {
            rewritten_html.replace_range(i..i + 6, &hashed_js);
        }
        let mut rewritten_js = codegen_out.js;
        if config.build.source_maps {
            if let Some(i) = rewritten_js.rfind("app.js.map") {
                rewritten_js.replace_range(i..i + 10, &hashed_map);
            }
        }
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

    // Pre-render additional SSG routes configured under `[routing] prerender = [...]`
    let mut ssr_pages = if ssr_enabled { 1usize } else { 0usize };
    if !config.routing.prerender.is_empty() {
        let root_gen = JsCodegen::new(&graph.components[0].component, &config.project.name);
        let root_script_src = format!("/{}", js_name);
        let mut page_ssr = root_ssr.unwrap_or_default();
        for raw_route in &config.routing.prerender {
            let route = raw_route.trim();
            let rel = route.trim_matches('/');
            if rel.is_empty() || rel.contains("..") {
                continue;
            }
            super::ssr::render_into(&graph, route, expand_groups, &mut page_ssr);
            let mut page_html = root_gen.generate_html_with_ssr(
                Some(&styles.base_css),
                &styles.processed_custom_style,
                Some(&styles.utilities_css),
                Some(&page_ssr),
                &root_script_src,
            );
            if config.build.minify {
                page_html = minify_html(&page_html);
            }
            let route_dir = out_dir.join(rel);
            std::fs::create_dir_all(&route_dir)
                .map_err(|e| format!("failed to create SSG route dir {:?}: {}", route_dir, e))?;
            std::fs::write(route_dir.join("index.html"), &page_html)
                .map_err(|e| format!("failed to write SSG route {}/index.html: {}", rel, e))?;
            ssr_pages += 1;
        }
    }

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

    let uses_routing = config.routing.enabled
        && (!config.routing.prerender.is_empty()
            || config.routing.mode == "hash"
            || !config.routing.base.is_empty()
            || graph
                .components
                .iter()
                .any(|c| JsCodegen::component_uses_routing(&c.component)));

    // Only the artifacts of this build are eligible for production serving.
    let native_ok = !has_native || native_bytes > 0;
    let metadata = format!(
        "zvelte-v1\n{js_name}\n{}\n{}\n{uses_routing}\n{native_ok}\n",
        worker_bytes > 0, wasm_bytes > 0
    );
    std::fs::write(manifest, metadata)
        .map_err(|e| format!("failed to write build manifest: {e}"))?;

    let result = BuildResult {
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
        ssr_pages,
        uses_routing,
        watch_paths,
    };
    if let Some(c) = cache {
        if hot {
            c.commit(config, graph, texts, final_js, &final_html, &result);
            c.set_handlers(factories);
        } else {
            c.reset();
        }
    }
    Ok(result)
}
