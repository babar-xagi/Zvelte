//! Per-server cache. Keep failed candidate builds out of the live patch state.
use super::codegen::BuildResult;
use super::components::{ParseCache, ResolvedComponentGraph};
use crate::config::types::AppConfig;
use crate::source::ast::{Node, NodeType};
use std::path::Path;

#[derive(Default)]
pub(crate) struct DevCache {
    pub parsed: ParseCache,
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
        self.config = None;
        self.texts.clear();
        self.js.clear();
    }

    pub fn invalidate_artifacts(&mut self) {
        self.graph = None;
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
        if self.config.as_ref() == Some(cfg) && self.js == js && self.texts.len() == texts.len() {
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
