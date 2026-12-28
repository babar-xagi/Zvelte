//! Per-server cache. Keep failed candidate builds out of the live patch state.
use super::codegen::BuildResult;
use super::components::{ParseCache, ResolvedComponentGraph};
use crate::config::types::AppConfig;
use crate::source::ast::{Node, NodeType, ScriptContext};
use std::path::Path;

#[derive(Default)]
pub(crate) struct DevCache {
    pub parsed: ParseCache,
    pub handlers: Vec<String>,
    pub texts: Vec<String>,
    pub patch: Option<serde_json::Value>,
    config: Option<AppConfig>,
    graph: Option<ResolvedComponentGraph>,
    js: String,
    result: Option<BuildResult>,
}

pub(super) fn extract(graph: &mut ResolvedComponentGraph, values: &mut Vec<String>) {
    fn visit(nodes: &mut [Node], values: &mut Vec<String>) {
        for node in nodes {
            if node.node_type == NodeType::Text {
                node.hot_text_id = Some(values.len());
                values.push(std::mem::take(&mut node.content));
            }
            visit(&mut node.children, values);
            visit(&mut node.consequent, values);
            visit(&mut node.alternate, values);
        }
    }
    for entry in &mut graph.components {
        visit(&mut entry.component.root_nodes, values);
    }
}

impl DevCache {
    pub fn reset(&mut self) {
        self.invalidate_artifacts();
        self.graph = None;
        self.config = None;
        self.texts.clear();
        self.handlers.clear();
        self.js.clear();
    }

    pub fn invalidate_artifacts(&mut self) {
        self.result = None;
    }

    pub fn reusable(&self, cfg: &AppConfig, graph: &ResolvedComponentGraph, dir: &Path) -> bool {
        // Maps embed source contents. External CSS tools may read other inputs.
        if cfg.build.source_maps
            || cfg.unocss.mode == "cli"
            || cfg.tailwind.mode == "cli"
            || self.config.as_ref() != Some(cfg)
        {
            return false;
        }
        let (Some(prev), Some(result)) = (&self.graph, &self.result) else {
            return false;
        };
        prev.components.len() == graph.components.len()
            && prev.components.iter().zip(&graph.components).all(|(a, b)| {
                a.abs_path == b.abs_path
                    && a.rel_path == b.rel_path
                    && a.child_imports == b.child_imports
                    && a.component == b.component
            })
            && dir.join("index.html").is_file()
            && dir.join(&result.js_filename).is_file()
            && dir.join(".zvelte-build").is_file()
    }

    fn changes(&self, texts: &[String]) -> Vec<(usize, String)> {
        texts
            .iter()
            .enumerate()
            .filter(|(i, v)| self.texts.get(*i) != Some(*v))
            .map(|(i, v)| (i, v.clone()))
            .collect()
    }

    pub fn set_handlers(&mut self, factories: Vec<String>) {
        if let Some(patch) = &mut self.patch {
            let changed: Vec<_> = factories
                .iter()
                .enumerate()
                .filter_map(|(i, code)| (self.handlers.get(i) != Some(code)).then_some(i))
                .collect();
            if !changed.is_empty() {
                patch["modules"] = changed.into();
            }
        }
        self.handlers = factories;
    }

    pub fn update_text(&mut self, texts: Vec<String>) -> BuildResult {
        self.patch = Some(serde_json::json!({"text": self.changes(&texts)}));
        self.texts = texts;
        self.result.as_ref().unwrap().clone()
    }

    pub fn commit(
        &mut self,
        cfg: &AppConfig,
        graph: ResolvedComponentGraph,
        texts: Vec<String>,
        js: String,
        html: &str,
        result: &BuildResult,
    ) {
        // A server-only change can leave generated client code identical.
        // Compare the exact ordered Python blocks before reusing the worker.
        fn server_sources(graph: &ResolvedComponentGraph) -> impl Iterator<Item = &str> {
            graph
                .components
                .iter()
                .flat_map(|entry| &entry.component.scripts)
                .filter(|s| s.context == ScriptContext::Server)
                .map(|s| s.code.as_str())
        }
        if self.config.as_ref() == Some(cfg)
            && self.js == js
            && self.texts.len() == texts.len()
            && self
                .graph
                .as_ref()
                .is_some_and(|old| server_sources(old).eq(server_sources(&graph)))
        {
            let css = html
                .split_once("<style>")
                .and_then(|(_, s)| s.split_once("</style>"))
                .map_or("", |(s, _)| s);
            self.patch = Some(serde_json::json!({"text":self.changes(&texts), "css":css}));
        }
        self.js = js;
        self.texts = texts;
        self.config = Some(cfg.clone());
        self.graph = Some(graph);
        self.result = Some(result.clone());
    }
}
// Only move compiler-owned Python functions. Their generated module contains
// declarations, never arbitrary top-level JS. Keep the wrappers in the normal
// graph so changes to signatures, state, props and the template invalidate it.
pub(super) fn split_handlers(graph: &mut ResolvedComponentGraph) -> Vec<String> {
    use std::fmt::Write;
    let mut factories = Vec::new();
    for entry in &mut graph.components {
        let comp = &mut entry.component;
        let mut clients = comp
            .scripts
            .iter_mut()
            .filter(|s| s.context == ScriptContext::Client);
        let Some(script) = clients.next() else {
            continue;
        };
        if clients.next().is_some() {
            continue;
        }
        if !script.compiled_python
            || !comp.effects.is_empty()
            || script.code.contains("navigate(")
            || script.code.lines().any(|l| {
                ["onMount(", "onDestroy(", "$effect("]
                    .iter()
                    .any(|s| l.starts_with(s))
            })
        {
            continue;
        }
        let mut names = Vec::new();
        let mut wrappers = String::new();
        for line in script.code.lines() {
            let decl = line.strip_prefix("async ").unwrap_or(line);
            let Some((name, _)) = decl
                .strip_prefix("function ")
                .and_then(|s| s.split_once('('))
            else {
                continue;
            };
            if name.starts_with("__py_") {
                // Template expressions can also reference these hoisted helpers.
                writeln!(wrappers, "{line}").unwrap();
            } else {
                names.push(name);
                writeln!(
                    wrappers,
                    "{line}return __zvHandlers.{name}(...arguments);}}"
                )
                .unwrap();
            }
        }
        if names.is_empty()
            || comp.derived.iter().any(|d| {
                names
                    .iter()
                    .any(|n| d.expression.contains(&format!("{n}(")))
            })
        {
            continue;
        }
        let id = factories.len();
        writeln!(
            wrappers,
            "const __zvHandlers = window.__zvelteBind({id}, state, update, __on_scope_cleanup);"
        )
        .unwrap();
        factories.push(format!(
            "function(state,update){{\n{}\nreturn {{{}}};\n}}",
            script.code,
            names.join(",")
        ));
        script.code = wrappers;
    }
    factories
}
