use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::compiler::unocss::{compile_all_styles, UnifiedCssOutput};
use crate::config::types::{TailwindConfig, UnoCssConfig};
use crate::source::ast::Component;
use crate::source::parser::parse_component;

#[derive(Debug, Clone)]
pub struct LoadedComponent {
    pub id: usize,
    pub name: String,
    pub rel_path: String,
    pub abs_path: PathBuf,
    pub scope_attr: String,
    pub component: Component,
    pub source_text: String,
    pub child_imports: HashMap<String, usize>,
}

#[derive(Debug, Clone)]
pub struct ResolvedComponentGraph {
    /// Topological / discovery-ordered list of components (`components[0]` is always the entry root component).
    pub components: Vec<LoadedComponent>,
}

impl ResolvedComponentGraph {
    pub fn from_single(component: Component, name: &str) -> Self {
        let scope_attr = compute_scope_attr(name);
        Self {
            components: vec![LoadedComponent {
                id: 0,
                name: name.to_string(),
                rel_path: format!("{}.zvelte", name),
                abs_path: PathBuf::from(format!("{}.zvelte", name)),
                scope_attr,
                component,
                source_text: String::new(),
                child_imports: HashMap::new(),
            }],
        }
    }

    pub fn watch_paths(&self) -> Vec<PathBuf> {
        self.components.iter().map(|c| c.abs_path.clone()).collect()
    }
}

/// Deterministic short attribute name (`data-zv-<6hex>`) using FNV-1a hashing.
pub fn compute_scope_attr(key: &str) -> String {
    let mut hash: u32 = 0x811c9dc5;
    for &b in key.as_bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x01000193);
    }
    format!("data-zv-{:06x}", hash & 0x00ff_ffff)
}

/// Recursively loads an entry `.zvelte` file and all transitively imported child `.zvelte` components.
pub fn load_component_graph(project_dir: &Path, entry_rel: &str) -> Result<ResolvedComponentGraph, String> {
    let entry_path = project_dir.join(entry_rel);
    let mut components: Vec<LoadedComponent> = Vec::new();
    let mut path_to_id: HashMap<PathBuf, usize> = HashMap::new();
    let mut visiting: Vec<PathBuf> = Vec::new();

    load_recursive(
        project_dir,
        &entry_path,
        "Root",
        entry_rel,
        &mut components,
        &mut path_to_id,
        &mut visiting,
    )?;

    Ok(ResolvedComponentGraph { components })
}

fn load_recursive(
    project_dir: &Path,
    file_path: &Path,
    comp_name: &str,
    rel_hint: &str,
    components: &mut Vec<LoadedComponent>,
    path_to_id: &mut HashMap<PathBuf, usize>,
    visiting: &mut Vec<PathBuf>,
) -> Result<usize, String> {
    let canon = std::fs::canonicalize(file_path).map_err(|e| {
        format!(
            "imported component not found '{}': {}",
            file_path.display(),
            e
        )
    })?;

    if visiting.contains(&canon) {
        let cycle: Vec<String> = visiting
            .iter()
            .map(|p| p.display().to_string())
            .chain(std::iter::once(canon.display().to_string()))
            .collect();
        return Err(format!("circular component import detected: {}", cycle.join(" -> ")));
    }

    if let Some(&existing_id) = path_to_id.get(&canon) {
        return Ok(existing_id);
    }

    visiting.push(canon.clone());
    let source_text = std::fs::read_to_string(&canon)
        .map_err(|e| format!("failed to read component {}: {}", rel_hint, e))?;
    let parsed = parse_component(&source_text)
        .map_err(|e| format!("parse error in {}: {}", rel_hint, e))?;

    let rel_path = canon
        .strip_prefix(std::fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf()))
        .map(|p| p.to_string_lossy().replace('\\', "/"))
        .unwrap_or_else(|_| rel_hint.to_string());

    let my_id = components.len();
    components.push(LoadedComponent {
        id: my_id,
        name: comp_name.to_string(),
        rel_path: rel_path.clone(),
        abs_path: canon.clone(),
        scope_attr: compute_scope_attr(&rel_path),
        component: parsed.clone(),
        source_text,
        child_imports: HashMap::new(),
    });
    path_to_id.insert(canon.clone(), my_id);

    let parent_dir = canon.parent().unwrap_or(project_dir);
    let mut child_map = HashMap::new();

    for imp in &parsed.imports {
        let child_file = parent_dir.join(&imp.path);
        let child_id = load_recursive(
            project_dir,
            &child_file,
            &imp.name,
            &imp.path,
            components,
            path_to_id,
            visiting,
        )?;
        child_map.insert(imp.name.clone(), child_id);
    }

    components[my_id].child_imports = child_map;
    visiting.pop();
    Ok(my_id)
}

/// Compiles unified Tailwind + UnoCSS rules across the whole component graph and scopes per-component `<style>` CSS.
pub fn compile_graph_styles(
    graph: &ResolvedComponentGraph,
    tw_cfg: &TailwindConfig,
    uno_cfg: &UnoCssConfig,
    project_dir: Option<&Path>,
) -> Result<UnifiedCssOutput, String> {
    if graph.components.is_empty() {
        return Ok(UnifiedCssOutput {
            processed_custom_style: String::new(),
            base_css: String::new(),
            utilities_css: String::new(),
            tailwind_utilities: 0,
            unocss_rules: 0,
        });
    }

    // 1. Collect utility classes / attributify selectors / directives across ALL components in the graph
    let mut combined_comp = Component::default();
    let mut scoped_custom_blocks = Vec::new();
    let mut dummy_cfg = uno_cfg.clone();
    dummy_cfg.preflight = uno_cfg.preflight;

    for loaded in &graph.components {
        combined_comp.root_nodes.extend(loaded.component.root_nodes.iter().cloned());
        if !loaded.component.styles.trim().is_empty() {
            if !combined_comp.styles.is_empty() {
                combined_comp.styles.push('\n');
            }
            // Only keep directive lines (`@tailwind`, `@unocss`, `@import`, `--at-apply`, `@apply`) in merged scan
            // so Preflight detection and keyframes stay unified without duplicating raw CSS rules.
            let mut directive_comp = loaded.component.clone();
            directive_comp.root_nodes.clear();
            let dir_out = compile_all_styles(&directive_comp, tw_cfg, uno_cfg, project_dir)?;
            if !dir_out.processed_custom_style.trim().is_empty() {
                let scoped = scope_component_css(&dir_out.processed_custom_style, &loaded.scope_attr);
                if !scoped.trim().is_empty() {
                    scoped_custom_blocks.push(scoped);
                }
            }
            for raw_line in loaded.component.styles.lines() {
                let t = raw_line.trim();
                if t.starts_with("@apply ")
                    || t.contains("--at-apply:")
                    || t.starts_with("@tailwind ")
                    || t.starts_with("@unocss")
                    || t.starts_with("@import ")
                {
                    combined_comp.styles.push_str(raw_line);
                    combined_comp.styles.push('\n');
                }
            }
        }
    }

    let unified = compile_all_styles(&combined_comp, tw_cfg, uno_cfg, project_dir)?;
    Ok(UnifiedCssOutput {
        processed_custom_style: scoped_custom_blocks.join("\n"),
        base_css: unified.base_css,
        utilities_css: unified.utilities_css,
        tailwind_utilities: unified.tailwind_utilities,
        unocss_rules: unified.unocss_rules,
    })
}

/// Scopes component `<style>` selectors with `[data-zv-xxxxxx]`, respecting `@keyframes`, `@media`, `:root`, and `:global(...)`.
pub fn scope_component_css(css: &str, scope_attr: &str) -> String {
    let chars: Vec<char> = css.chars().collect();
    let mut out = String::with_capacity(css.len() + 64);
    let mut i = 0;

    while i < chars.len() {
        // Skip whitespace
        while i < chars.len() && chars[i].is_whitespace() {
            out.push(chars[i]);
            i += 1;
        }
        if i >= chars.len() {
            break;
        }

        // Preserve CSS comments
        if i + 1 < chars.len() && chars[i] == '/' && chars[i + 1] == '*' {
            out.push_str("/*");
            i += 2;
            while i + 1 < chars.len() && !(chars[i] == '*' && chars[i + 1] == '/') {
                out.push(chars[i]);
                i += 1;
            }
            if i + 1 < chars.len() {
                out.push_str("*/");
                i += 2;
            }
            continue;
        }

        // Scan header until '{' or ';'
        let hdr_start = i;
        let mut in_q: Option<char> = None;
        while i < chars.len() {
            let c = chars[i];
            if let Some(q) = in_q {
                if c == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if c == q {
                    in_q = None;
                }
                i += 1;
            } else if c == '\'' || c == '"' {
                in_q = Some(c);
                i += 1;
            } else if c == '{' || c == ';' {
                break;
            } else {
                i += 1;
            }
        }

        let header: String = chars[hdr_start..i].iter().collect();
        let hdr_trim = header.trim();
        if i >= chars.len() {
            out.push_str(&header);
            break;
        }

        if chars[i] == ';' {
            out.push_str(&header);
            out.push(';');
            i += 1;
            continue;
        }

        // Extract balanced `{ body }`
        i += 1; // skip '{'
        let body_start = i;
        let mut depth = 1usize;
        let mut b_q: Option<char> = None;
        while i < chars.len() && depth > 0 {
            let c = chars[i];
            if let Some(q) = b_q {
                if c == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if c == q {
                    b_q = None;
                }
            } else if c == '\'' || c == '"' {
                b_q = Some(c);
            } else if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            i += 1;
        }
        let body_end = i;
        if i < chars.len() && chars[i] == '}' {
            i += 1;
        }
        let body: String = chars[body_start..body_end].iter().collect();
        let hdr_lower = hdr_trim.to_ascii_lowercase();

        if hdr_lower.starts_with("@keyframes")
            || hdr_lower.starts_with("@-webkit-keyframes")
            || hdr_lower.starts_with("@font-face")
            || hdr_lower.starts_with("@page")
        {
            out.push_str(hdr_trim);
            out.push_str(" {");
            out.push_str(&body);
            out.push('}');
        } else if hdr_lower.starts_with('@') {
            out.push_str(hdr_trim);
            out.push_str(" {\n");
            out.push_str(&scope_component_css(&body, scope_attr));
            out.push_str("\n}");
        } else {
            let scoped_sel = scope_selector_list(hdr_trim, scope_attr);
            out.push_str(&scoped_sel);
            out.push_str(" {");
            out.push_str(&body);
            out.push('}');
        }
    }

    out.trim().to_string()
}

fn split_top_level_char(input: &str, delim: char) -> Vec<String> {
    let mut parts = Vec::new();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut in_q: Option<char> = None;
    let mut esc = false;

    for (idx, c) in input.char_indices() {
        if let Some(q) = in_q {
            if esc {
                esc = false;
            } else if c == '\\' {
                esc = true;
            } else if c == q {
                in_q = None;
            }
        } else {
            match c {
                '\'' | '"' => in_q = Some(c),
                '(' => paren += 1,
                ')' => paren = paren.saturating_sub(1),
                '[' => bracket += 1,
                ']' => bracket = bracket.saturating_sub(1),
                ch if ch == delim && paren == 0 && bracket == 0 => {
                    parts.push(input[start..idx].to_string());
                    start = idx + c.len_utf8();
                }
                _ => {}
            }
        }
    }
    parts.push(input[start..].to_string());
    parts
}

fn scope_selector_list(selector_list: &str, scope_attr: &str) -> String {
    split_top_level_char(selector_list, ',')
        .into_iter()
        .map(|s| scope_single_selector(s.trim(), scope_attr))
        .collect::<Vec<_>>()
        .join(", ")
}

fn scope_single_selector(sel: &str, scope_attr: &str) -> String {
    if sel.is_empty() {
        return String::new();
    }

    let chars: Vec<char> = sel.chars().collect();
    let mut out = String::with_capacity(sel.len() + 24);
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || matches!(c, '>' | '+' | '~') {
            out.push(c);
            i += 1;
            continue;
        }

        // Read single compound selector segment up to whitespace or combinator outside (...) and [...]
        let seg_start = i;
        let mut p_depth = 0usize;
        let mut b_depth = 0usize;
        let mut in_q: Option<char> = None;
        while i < chars.len() {
            let sc = chars[i];
            if let Some(q) = in_q {
                if sc == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if sc == q {
                    in_q = None;
                }
            } else {
                match sc {
                    '\'' | '"' => in_q = Some(sc),
                    '(' => p_depth += 1,
                    ')' => p_depth = p_depth.saturating_sub(1),
                    '[' => b_depth += 1,
                    ']' => b_depth = b_depth.saturating_sub(1),
                    _ if p_depth == 0 && b_depth == 0 && (sc.is_whitespace() || matches!(sc, '>' | '+' | '~')) => {
                        break;
                    }
                    _ => {}
                }
            }
            i += 1;
        }

        let segment: String = chars[seg_start..i].iter().collect();
        out.push_str(&scope_compound_segment(&segment, scope_attr));
    }

    out
}

fn scope_compound_segment(seg: &str, scope_attr: &str) -> String {
    if seg.starts_with(":global(") && seg.ends_with(')') {
        return seg[":global(".len()..seg.len() - 1].to_string();
    }

    let lower = seg.to_ascii_lowercase();
    if matches!(lower.as_str(), ":root" | "html" | "body" | "*") {
        return seg.to_string();
    }

    // Insert `[scope_attr]` right before the first CSS pseudo-class/pseudo-element (`:` outside `[...]`)
    let mut bracket = 0usize;
    let mut in_q: Option<char> = None;
    let mut insert_at: Option<usize> = None;
    let mut prev_bs = false;

    for (idx, ch) in seg.char_indices() {
        if let Some(q) = in_q {
            if prev_bs {
                prev_bs = false;
            } else if ch == '\\' {
                prev_bs = true;
            } else if ch == q {
                in_q = None;
            }
        } else {
            match ch {
                '\'' | '"' => in_q = Some(ch),
                '[' => bracket += 1,
                ']' => bracket = bracket.saturating_sub(1),
                ':' if bracket == 0 => {
                    if idx > 0 && seg[..idx].ends_with('\\') {
                        continue;
                    }
                    insert_at = Some(idx);
                    break;
                }
                _ => {}
            }
        }
    }

    let attr_tok = format!("[{}]", scope_attr);
    if let Some(pos) = insert_at {
        format!("{}{}{}", &seg[..pos], attr_tok, &seg[pos..])
    } else {
        format!("{}{}", seg, attr_tok)
    }
}

/// Zero-dependency ECMA-426 Source Map v3 JSON generator using Base64 VLQ mappings.
pub struct SourceMapBuilder {
    pub sources: Vec<String>,
    pub sources_content: Vec<String>,
}

const B64_CHARS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encode_vlq(value: i32, out: &mut String) {
    let mut vlq: u32 = if value < 0 {
        ((-value as u32) << 1) | 1
    } else {
        (value as u32) << 1
    };
    loop {
        let mut digit = (vlq & 0x1f) as usize;
        vlq >>= 5;
        if vlq > 0 {
            digit |= 0x20;
        }
        out.push(B64_CHARS[digit] as char);
        if vlq == 0 {
            break;
        }
    }
}

impl SourceMapBuilder {
    pub fn build(
        file_name: &str,
        sources: &[String],
        sources_content: &[String],
        line_mappings: &[Option<(usize, usize)>],
    ) -> String {
        let mut mappings = String::with_capacity(line_mappings.len() * 6);
        let mut prev_src_idx = 0i32;
        let mut prev_src_line = 0i32;

        for (out_idx, mapping_opt) in line_mappings.iter().enumerate() {
            if out_idx > 0 {
                mappings.push(';');
            }
            if let Some((src_idx, src_line_0)) = mapping_opt {
                encode_vlq(0, &mut mappings); // gen_col delta = 0 at line start
                let s_idx = *src_idx as i32;
                let s_line = *src_line_0 as i32;
                encode_vlq(s_idx - prev_src_idx, &mut mappings);
                encode_vlq(s_line - prev_src_line, &mut mappings);
                encode_vlq(0, &mut mappings); // src_col = 0
                prev_src_idx = s_idx;
                prev_src_line = s_line;
            }
        }

        let json_escape = |s: &str| -> String {
            let mut esc = String::with_capacity(s.len() + 8);
            for ch in s.chars() {
                match ch {
                    '\\' => esc.push_str("\\\\"),
                    '"' => esc.push_str("\\\""),
                    '\n' => esc.push_str("\\n"),
                    '\r' => esc.push_str("\\r"),
                    '\t' => esc.push_str("\\t"),
                    c if c.is_control() => esc.push_str(&format!("\\u{:04x}", c as u32)),
                    c => esc.push(c),
                }
            }
            esc
        };

        let srcs_json: Vec<String> = sources.iter().map(|s| format!("\"{}\"", json_escape(s))).collect();
        let contents_json: Vec<String> = sources_content
            .iter()
            .map(|c| format!("\"{}\"", json_escape(c)))
            .collect();

        format!(
            "{{\n  \"version\": 3,\n  \"file\": \"{}\",\n  \"sources\": [{}],\n  \"sourcesContent\": [{}],\n  \"names\": [],\n  \"mappings\": \"{}\"\n}}\n",
            json_escape(file_name),
            srcs_json.join(", "),
            contents_json.join(", "),
            mappings
        )
    }
}
