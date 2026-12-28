use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use crate::compiler::unocss::{compile_all_styles_multi, UnifiedCssOutput};
use crate::config::types::{TailwindConfig, UnoCssConfig};
use crate::fast_hash::{fast_map, is_ws, FastMap};
use crate::source::ast::{Component, Node};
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
    pub child_imports: FastMap<String, usize>,
}

#[derive(Debug, Clone)]
pub struct ResolvedComponentGraph {
    /// Topological / discovery-ordered list of components (`components[0]` is always the entry root component).
    pub components: Vec<LoadedComponent>,
}

impl ResolvedComponentGraph {
    pub fn from_single(component: Component, name: &str) -> Self {
        let scope_attr = compute_scope_attr(name);
        let rel = format!("{}.zvelte", name);
        Self {
            components: vec![LoadedComponent {
                id: 0,
                name: name.to_string(),
                abs_path: PathBuf::from(&rel),
                rel_path: rel,
                scope_attr,
                component,
                source_text: String::new(),
                child_imports: fast_map(),
            }],
        }
    }

    pub fn watch_paths(&self) -> Vec<PathBuf> {
        self.components.iter().map(|c| c.abs_path.clone()).collect()
    }
}

/// Deterministic short attribute name (`data-zv-<6hex>`) using FNV-1a hashing.
#[inline]
pub fn compute_scope_attr(key: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for &b in key.as_bytes() {
        hash ^= b as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let h = hash & 0x00ff_ffff;
    let mut buf = *b"data-zv-000000";
    buf[8] = HEX[((h >> 20) & 0xf) as usize];
    buf[9] = HEX[((h >> 16) & 0xf) as usize];
    buf[10] = HEX[((h >> 12) & 0xf) as usize];
    buf[11] = HEX[((h >> 8) & 0xf) as usize];
    buf[12] = HEX[((h >> 4) & 0xf) as usize];
    buf[13] = HEX[(h & 0xf) as usize];
    // SAFETY: strictly ASCII hex bytes
    unsafe { String::from_utf8_unchecked(buf.to_vec()) }
}

/// Recursively loads an entry `.zvelte` file and all transitively imported child `.zvelte` components.
pub fn load_component_graph(
    project_dir: &Path,
    entry_rel: &str,
) -> Result<ResolvedComponentGraph, String> {
    load_cached(project_dir, entry_rel, None)
}

/// Entries are reused by exact source content, never just a timestamp. Resolve
/// the import edges again so changed paths, cycles and new imports are checked.
#[derive(Default)]
pub(crate) struct ParseCache {
    entries: std::collections::HashMap<PathBuf, (String, Component)>,
    pub(crate) hits: usize,
}

pub(crate) fn load_cached(
    project_dir: &Path, entry_rel: &str, mut cache: Option<&mut ParseCache>,
) -> Result<ResolvedComponentGraph, String> {
    if let Some(c) = cache.as_mut() { c.hits = 0; }
    let entry_path = project_dir.join(entry_rel);
    let project_dir_canon =
        std::fs::canonicalize(project_dir).unwrap_or_else(|_| project_dir.to_path_buf());
    let mut components: Vec<LoadedComponent> = Vec::new();
    let mut path_to_id: FastMap<PathBuf, usize> = fast_map();
    let mut visiting: Vec<PathBuf> = Vec::new();

    load_recursive(
        project_dir,
        &project_dir_canon,
        &entry_path,
        "Root",
        entry_rel,
        &mut components,
        &mut path_to_id,
        &mut visiting,
        &mut cache,
    )?;
    if let Some(c) = cache { c.entries.retain(|path, _| path_to_id.contains_key(path)); }

    Ok(ResolvedComponentGraph { components })
}

#[allow(clippy::too_many_arguments)]
fn load_recursive(
    project_dir: &Path,
    project_dir_canon: &Path,
    file_path: &Path,
    comp_name: &str,
    rel_hint: &str,
    components: &mut Vec<LoadedComponent>,
    path_to_id: &mut FastMap<PathBuf, usize>,
    visiting: &mut Vec<PathBuf>,
    cache: &mut Option<&mut ParseCache>,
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
        return Err(format!(
            "circular component import detected: {}",
            cycle.join(" -> ")
        ));
    }

    if let Some(&existing_id) = path_to_id.get(&canon) {
        return Ok(existing_id);
    }

    visiting.push(canon.clone());
    let source_text = std::fs::read_to_string(&canon)
        .map_err(|e| format!("failed to read component {}: {}", rel_hint, e))?;
    let parsed = if let Some((_, parsed)) = cache.as_ref()
        .and_then(|c| c.entries.get(&canon)).filter(|(src, _)| src == &source_text)
    {
        let parsed = parsed.clone();
        if let Some(c) = cache { c.hits += 1; }
        parsed
    } else {
        let parsed = parse_component(&source_text)
            .map_err(|e| format!("parse error in {}: {}", rel_hint, e))?;
        if let Some(c) = cache {
            c.entries.insert(canon.clone(), (source_text.clone(), parsed.clone()));
        }
        parsed
    };

    let rel_path = canon
        .strip_prefix(project_dir_canon)
        .map(|p| {
            let s = p.to_string_lossy();
            if s.contains('\\') {
                s.replace('\\', "/")
            } else {
                s.into_owned()
            }
        })
        .unwrap_or_else(|_| rel_hint.to_string());

    let child_import_specs: Vec<(String, String)> = parsed
        .imports
        .iter()
        .map(|imp| (imp.name.clone(), imp.path.clone()))
        .collect();

    let scope_attr = compute_scope_attr(&rel_path);
    let my_id = components.len();
    components.push(LoadedComponent {
        id: my_id,
        name: comp_name.to_string(),
        rel_path,
        abs_path: canon.clone(),
        scope_attr,
        component: parsed,
        source_text,
        child_imports: fast_map(),
    });
    path_to_id.insert(canon.clone(), my_id);

    if !child_import_specs.is_empty() {
        let parent_dir = canon.parent().unwrap_or(project_dir);
        let mut child_map = fast_map();

        for (imp_name, imp_path) in child_import_specs {
            let child_file = parent_dir.join(&imp_path);
            let child_id = load_recursive(
                project_dir,
                project_dir_canon,
                &child_file,
                &imp_name,
                &imp_path,
                components,
                path_to_id,
                visiting,
                cache,
            )?;
            child_map.insert(imp_name, child_id);
        }

        components[my_id].child_imports = child_map;
    }

    visiting.pop();
    Ok(my_id)
}

/// Zero-clone unified Tailwind + UnoCSS compilation across the entire component graph,
/// with plain-CSS fast path skipping redundant directive passes per component.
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

    let is_cli_css = (uno_cfg.enabled && uno_cfg.mode == "cli")
        || (!uno_cfg.explicit && tw_cfg.enabled && tw_cfg.mode == "cli");

    let mut node_slices: Vec<&[Node]> = Vec::with_capacity(graph.components.len());
    let mut merged_directive_styles = String::new();
    let mut scoped_custom_blocks: Vec<String> = Vec::with_capacity(graph.components.len());

    for loaded in &graph.components {
        node_slices.push(loaded.component.root_nodes.as_slice());
        let st = loaded.component.styles.as_str();
        let st_trim = st.trim();
        if !st_trim.is_empty() {
            let has_directives = is_cli_css
                || st.as_bytes().contains(&b'@')
                || st.contains("--at-apply:")
                || st.contains("theme(")
                || st.as_bytes().contains(&b'\r');

            if has_directives {
                let dir_out = compile_all_styles_multi(&[], st, tw_cfg, uno_cfg, project_dir)?;
                if !dir_out.processed_custom_style.trim().is_empty() {
                    let scoped =
                        scope_component_css(&dir_out.processed_custom_style, &loaded.scope_attr);
                    if !scoped.trim().is_empty() {
                        scoped_custom_blocks.push(scoped);
                    }
                }
                if !merged_directive_styles.is_empty() {
                    merged_directive_styles.push('\n');
                }
                for raw_line in st.lines() {
                    let t = raw_line.trim();
                    if t.starts_with("@apply ")
                        || t.contains("--at-apply:")
                        || t.starts_with("@tailwind ")
                        || t.starts_with("@unocss")
                        || t.starts_with("@import ")
                    {
                        merged_directive_styles.push_str(raw_line);
                        merged_directive_styles.push('\n');
                    }
                }
            } else {
                let scoped = scope_component_css(st_trim, &loaded.scope_attr);
                if !scoped.trim().is_empty() {
                    scoped_custom_blocks.push(scoped);
                }
            }
        }
    }

    let unified = compile_all_styles_multi(
        &node_slices,
        &merged_directive_styles,
        tw_cfg,
        uno_cfg,
        project_dir,
    )?;

    Ok(UnifiedCssOutput {
        processed_custom_style: scoped_custom_blocks.join("\n"),
        base_css: unified.base_css,
        utilities_css: unified.utilities_css,
        tailwind_utilities: unified.tailwind_utilities,
        unocss_rules: unified.unocss_rules,
    })
}

/// Zero-copy `&[u8]` CSS scoper attaching `[data-zv-xxxxxx]` while preserving `@keyframes`, `@media`, `:root`, and `:global(...)`.
pub fn scope_component_css(css: &str, scope_attr: &str) -> String {
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len + 64);
    let mut i = 0usize;

    while i < len {
        let ws_start = i;
        while i < len && is_ws(bytes[i]) {
            i += 1;
        }
        if i > ws_start {
            out.push_str(&css[ws_start..i]);
        }
        if i >= len {
            break;
        }

        if i + 1 < len && bytes[i] == b'/' && bytes[i + 1] == b'*' {
            let c_start = i;
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            }
            out.push_str(&css[c_start..i]);
            continue;
        }

        let hdr_start = i;
        let mut in_q: Option<u8> = None;
        while i < len {
            let b = bytes[i];
            if let Some(q) = in_q {
                if b == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if b == q {
                    in_q = None;
                }
                i += 1;
            } else if b == b'\'' || b == b'"' {
                in_q = Some(b);
                i += 1;
            } else if b == b'{' || b == b';' {
                break;
            } else {
                i += 1;
            }
        }

        let header = &css[hdr_start..i];
        let hdr_trim = header.trim();
        if i >= len {
            out.push_str(header);
            break;
        }

        if bytes[i] == b';' {
            out.push_str(header);
            out.push(';');
            i += 1;
            continue;
        }

        i += 1; // skip '{'
        let body_start = i;
        let mut depth = 1usize;
        let mut b_q: Option<u8> = None;
        while i < len && depth > 0 {
            let b = bytes[i];
            if let Some(q) = b_q {
                if b == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if b == q {
                    b_q = None;
                }
            } else if b == b'\'' || b == b'"' {
                b_q = Some(b);
            } else if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            i += 1;
        }
        let body_end = i;
        if i < len && bytes[i] == b'}' {
            i += 1;
        }
        let body = &css[body_start..body_end];

        if hdr_trim.starts_with('@') {
            let lower_at = hdr_trim.to_ascii_lowercase();
            if lower_at.starts_with("@keyframes")
                || lower_at.starts_with("@-webkit-keyframes")
                || lower_at.starts_with("@font-face")
                || lower_at.starts_with("@page")
            {
                out.push_str(hdr_trim);
                out.push_str(" {");
                out.push_str(body);
                out.push('}');
            } else {
                out.push_str(hdr_trim);
                out.push_str(" {\n");
                out.push_str(&scope_component_css(body, scope_attr));
                out.push_str("\n}");
            }
        } else {
            append_scoped_selector_list(&mut out, hdr_trim, scope_attr);
            out.push_str(" {");
            out.push_str(body);
            out.push('}');
        }
    }

    let trimmed = out.trim();
    if trimmed.len() == out.len() {
        out
    } else {
        trimmed.to_string()
    }
}

fn append_scoped_selector_list(out: &mut String, selector_list: &str, scope_attr: &str) {
    let bytes = selector_list.as_bytes();
    let mut start = 0usize;
    let mut paren = 0usize;
    let mut bracket = 0usize;
    let mut in_q: Option<u8> = None;
    let mut esc = false;
    let mut first = true;

    for (idx, &b) in bytes.iter().enumerate() {
        if let Some(q) = in_q {
            if esc {
                esc = false;
            } else if b == b'\\' {
                esc = true;
            } else if b == q {
                in_q = None;
            }
        } else {
            match b {
                b'\'' | b'"' => in_q = Some(b),
                b'(' => paren += 1,
                b')' => paren = paren.saturating_sub(1),
                b'[' => bracket += 1,
                b']' => bracket = bracket.saturating_sub(1),
                b',' if paren == 0 && bracket == 0 => {
                    if !first {
                        out.push_str(", ");
                    }
                    first = false;
                    append_scoped_single_selector(out, selector_list[start..idx].trim(), scope_attr);
                    start = idx + 1;
                }
                _ => {}
            }
        }
    }
    if !first {
        out.push_str(", ");
    }
    append_scoped_single_selector(out, selector_list[start..].trim(), scope_attr);
}

fn append_scoped_single_selector(out: &mut String, sel: &str, scope_attr: &str) {
    if sel.is_empty() {
        return;
    }

    let bytes = sel.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];
        if is_ws(b) || matches!(b, b'>' | b'+' | b'~') {
            out.push(b as char);
            i += 1;
            continue;
        }

        let seg_start = i;
        let mut p_depth = 0usize;
        let mut b_depth = 0usize;
        let mut in_q: Option<u8> = None;
        while i < len {
            let sb = bytes[i];
            if let Some(q) = in_q {
                if sb == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if sb == q {
                    in_q = None;
                }
            } else {
                match sb {
                    b'\'' | b'"' => in_q = Some(sb),
                    b'(' => p_depth += 1,
                    b')' => p_depth = p_depth.saturating_sub(1),
                    b'[' => b_depth += 1,
                    b']' => b_depth = b_depth.saturating_sub(1),
                    _ if p_depth == 0
                        && b_depth == 0
                        && (is_ws(sb) || matches!(sb, b'>' | b'+' | b'~')) =>
                    {
                        break;
                    }
                    _ => {}
                }
            }
            i += 1;
        }

        append_scoped_compound_segment(out, &sel[seg_start..i], scope_attr);
    }
}

fn append_scoped_compound_segment(out: &mut String, seg: &str, scope_attr: &str) {
    if seg.starts_with(":global(") && seg.ends_with(')') {
        out.push_str(&seg[":global(".len()..seg.len() - 1]);
        return;
    }

    if seg.eq_ignore_ascii_case(":root")
        || seg.eq_ignore_ascii_case("html")
        || seg.eq_ignore_ascii_case("body")
        || seg == "*"
    {
        out.push_str(seg);
        return;
    }

    let bytes = seg.as_bytes();
    let mut bracket = 0usize;
    let mut in_q: Option<u8> = None;
    let mut insert_at: Option<usize> = None;
    let mut prev_bs = false;

    for (idx, &b) in bytes.iter().enumerate() {
        if let Some(q) = in_q {
            if prev_bs {
                prev_bs = false;
            } else if b == b'\\' {
                prev_bs = true;
            } else if b == q {
                in_q = None;
            }
        } else {
            match b {
                b'\'' | b'"' => in_q = Some(b),
                b'[' => bracket += 1,
                b']' => bracket = bracket.saturating_sub(1),
                b':' if bracket == 0 => {
                    if idx > 0 && bytes[idx - 1] == b'\\' {
                        continue;
                    }
                    insert_at = Some(idx);
                    break;
                }
                _ => {}
            }
        }
    }

    if let Some(pos) = insert_at {
        out.push_str(&seg[..pos]);
        out.push('[');
        out.push_str(scope_attr);
        out.push(']');
        out.push_str(&seg[pos..]);
    } else {
        out.push_str(seg);
        out.push('[');
        out.push_str(scope_attr);
        out.push(']');
    }
}

/// Zero-dependency ECMA-426 Source Map v3 JSON generator using Base64 VLQ mappings.
pub struct SourceMapBuilder {
    pub sources: Vec<String>,
    pub sources_content: Vec<String>,
}

const B64_CHARS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

#[inline]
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

#[inline]
fn push_json_escaped(out: &mut String, s: &str) {
    out.push('"');
    let bytes = s.as_bytes();
    let mut last = 0usize;
    for (idx, &b) in bytes.iter().enumerate() {
        let esc = match b {
            b'\\' => "\\\\",
            b'"' => "\\\"",
            b'\n' => "\\n",
            b'\r' => "\\r",
            b'\t' => "\\t",
            0..=0x1f => {
                if idx > last {
                    out.push_str(&s[last..idx]);
                }
                let _ = write!(out, "\\u{:04x}", b as u32);
                last = idx + 1;
                continue;
            }
            _ => continue,
        };
        if idx > last {
            out.push_str(&s[last..idx]);
        }
        out.push_str(esc);
        last = idx + 1;
    }
    if last < bytes.len() {
        out.push_str(&s[last..]);
    }
    out.push('"');
}

impl SourceMapBuilder {
    pub fn build<S: AsRef<str>, C: AsRef<str>>(
        file_name: &str,
        sources: &[S],
        sources_content: &[C],
        line_mappings: &[Option<(usize, usize)>],
    ) -> String {
        let content_bytes: usize = sources_content.iter().map(|s| s.as_ref().len()).sum();
        let mut out = String::with_capacity(128 + content_bytes + line_mappings.len() * 6);
        out.push_str("{\n  \"version\": 3,\n  \"file\": ");
        push_json_escaped(&mut out, file_name);
        out.push_str(",\n  \"sources\": [");
        for (i, s) in sources.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            push_json_escaped(&mut out, s.as_ref());
        }
        out.push_str("],\n  \"sourcesContent\": [");
        for (i, c) in sources_content.iter().enumerate() {
            if i > 0 {
                out.push_str(", ");
            }
            push_json_escaped(&mut out, c.as_ref());
        }
        out.push_str("],\n  \"names\": [],\n  \"mappings\": \"");

        let mut prev_src_idx = 0i32;
        let mut prev_src_line = 0i32;
        for (out_idx, mapping_opt) in line_mappings.iter().enumerate() {
            if out_idx > 0 {
                out.push(';');
            }
            if let Some((src_idx, src_line_0)) = mapping_opt {
                encode_vlq(0, &mut out);
                let s_idx = *src_idx as i32;
                let s_line = *src_line_0 as i32;
                encode_vlq(s_idx - prev_src_idx, &mut out);
                encode_vlq(s_line - prev_src_line, &mut out);
                encode_vlq(0, &mut out);
                prev_src_idx = s_idx;
                prev_src_line = s_line;
            }
        }
        out.push_str("\"\n}\n");
        out
    }
}
