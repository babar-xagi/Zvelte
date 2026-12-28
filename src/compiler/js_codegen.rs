use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;

use crate::compiler::components::{
    compute_scope_attr, scope_component_css, ResolvedComponentGraph, SourceMapBuilder,
};
use crate::compiler::unocss::UnifiedCssOutput;
use crate::config::types::{RoutingConfig, UnoCssConfig};
use crate::fast_hash::{fast_map, fast_set, fast_set_cap, FastMap, FastSet, StackVar};
use crate::source::ast::*;

#[derive(Debug, Clone)]
pub struct CodegenOutput {
    pub html: String,
    pub js: String,
    pub source_map: Option<String>,
}

#[inline]
fn push_str_mapped(
    sb: &mut String,
    line_mappings: &mut Vec<Option<(usize, usize)>>,
    src_idx: usize,
    s: &str,
    src_line: Option<usize>,
) {
    if s.is_empty() {
        return;
    }
    sb.push_str(s);
    let line_count = s.as_bytes().iter().filter(|&&b| b == b'\n').count();
    if line_count > 0 {
        let mapping = src_line.map(|l| (src_idx, l.saturating_sub(1)));
        line_mappings.resize(line_mappings.len() + line_count, mapping);
    }
}

#[inline]
fn push_fmt_mapped(
    sb: &mut String,
    line_mappings: &mut Vec<Option<(usize, usize)>>,
    src_idx: usize,
    src_line: Option<usize>,
    args: std::fmt::Arguments<'_>,
) {
    let start = sb.len();
    let _ = sb.write_fmt(args);
    let added = &sb.as_bytes()[start..];
    if added.is_empty() {
        return;
    }
    let line_count = added.iter().filter(|&&b| b == b'\n').count();
    if line_count > 0 {
        let mapping = src_line.map(|l| (src_idx, l.saturating_sub(1)));
        line_mappings.resize(line_mappings.len() + line_count, mapping);
    }
}

macro_rules! emit_js {
    ($self:expr, $sb:expr, $line:expr, $($arg:tt)*) => {
        if !$self.maps {
            let _ = write!($sb, $($arg)*);
        } else {
        push_fmt_mapped(
            $sb,
            &mut $self.line_mappings,
            $self.src_idx,
            $line,
            format_args!($($arg)*),
        )
        }
    };
}

macro_rules! emit_str {
    ($self:expr, $sb:expr, $line:expr, $s:expr) => {
        if $self.maps {
            push_str_mapped($sb, &mut $self.line_mappings, $self.src_idx, $s, $line)
        } else {
            $sb.push_str($s)
        }
    };
}

#[inline]
fn is_js_ident_start_at(s: &str, bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes[i];
    if b < 0x80 {
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            Some(1)
        } else {
            None
        }
    } else {
        let ch = s[i..].chars().next()?;
        if ch.is_alphabetic() {
            Some(ch.len_utf8())
        } else {
            None
        }
    }
}

#[inline]
fn is_js_ident_cont_at(s: &str, bytes: &[u8], i: usize) -> Option<usize> {
    let b = bytes[i];
    if b < 0x80 {
        if b.is_ascii_alphanumeric() || b == b'_' || b == b'$' {
            Some(1)
        } else {
            None
        }
    } else {
        let ch = s[i..].chars().next()?;
        if ch.is_alphanumeric() {
            Some(ch.len_utf8())
        } else {
            None
        }
    }
}

#[inline]
fn skip_ws_fwd(s: &str, bytes: &[u8], mut i: usize) -> usize {
    let len = bytes.len();
    while i < len {
        let b = bytes[i];
        if b < 0x80 {
            if b.is_ascii_whitespace() {
                i += 1;
            } else {
                break;
            }
        } else if let Some(ch) = s[i..].chars().next() {
            if ch.is_whitespace() {
                i += ch.len_utf8();
            } else {
                break;
            }
        } else {
            break;
        }
    }
    i
}

#[inline]
fn prev_non_ws_char(s: &str, bytes: &[u8], before: usize) -> Option<char> {
    let mut i = before;
    while i > 0 {
        let b = bytes[i - 1];
        if b < 0x80 {
            if !b.is_ascii_whitespace() {
                return Some(b as char);
            }
            i -= 1;
        } else {
            return s[..i].chars().rev().find(|c| !c.is_whitespace());
        }
    }
    None
}

pub struct JsCodegen<'a> {
    component: &'a Component,
    project_name: &'a str,
    var_id: usize,
    expand_variant_groups: bool,
    local_vars: Vec<&'a str>,
    scope_attr: Option<Cow<'a, str>>,
    component_map: Option<&'a FastMap<String, usize>>,
    has_slots_context: bool,
    extra_rpc_python: Vec<&'a str>,
    extra_rpc_rust: Vec<&'a str>,
    extra_wasm_bridge: &'a str,
    hydrate: bool,
    keyed: bool,
    omit_lifecycle: bool,
    maps: bool,
    router_enabled: bool,
    router_mode: &'a str,
    router_base: &'a str,
    src_idx: usize,
    line_mappings: Vec<Option<(usize, usize)>>,

    // Precomputed O(1) lookup tables (eliminating O(N) scans & per-element script re-parsing)
    state_only_names: FastSet<&'a str>,
    prop_names: FastSet<&'a str>,
    state_names: FastSet<&'a str>,
    rpc_funcs: FastSet<Cow<'a, str>>,
    client_funcs: FastMap<&'a str, bool>,
}

impl<'a> JsCodegen<'a> {
    pub fn new(component: &'a Component, project_name: &'a str) -> Self {
        let mut state_only_names = fast_set_cap(component.states.len());
        let mut prop_names = fast_set_cap(component.props.len());
        let mut state_names = fast_set_cap(
            component.states.len() + component.props.len() + component.derived.len(),
        );
        for s in &component.states {
            state_only_names.insert(s.name.as_str());
            state_names.insert(s.name.as_str());
        }
        for p in &component.props {
            prop_names.insert(p.name.as_str());
            state_names.insert(p.name.as_str());
        }
        for d in &component.derived {
            state_names.insert(d.name.as_str());
        }

        Self {
            component,
            project_name,
            var_id: 0,
            expand_variant_groups: true,
            local_vars: Vec::new(),
            scope_attr: None,
            component_map: None,
            has_slots_context: false,
            extra_rpc_python: Vec::new(),
            extra_rpc_rust: Vec::new(),
            extra_wasm_bridge: "",
            hydrate: false,
            keyed: false,
            omit_lifecycle: false,
            maps: false,
            router_enabled: false,
            router_mode: "history",
            router_base: "",
            src_idx: 0,
            line_mappings: Vec::new(),
            state_only_names,
            prop_names,
            state_names,
            rpc_funcs: fast_set(),
            client_funcs: fast_map(),
        }
    }

    fn nodes_use_routing(nodes: &[Node]) -> bool {
        for n in nodes {
            if n.node_type == NodeType::Element
                && matches!(n.tag.as_str(), "Router" | "Route" | "Link")
            {
                return true;
            }
            if n.content.contains("$route")
                || n.content.contains("$params")
                || n.content.contains("navigate(")
            {
                return true;
            }
            for a in &n.attributes {
                if a.value.contains("$route")
                    || a.value.contains("$params")
                    || a.value.contains("navigate(")
                {
                    return true;
                }
            }
            for e in &n.events {
                if e.expression.contains("navigate(")
                    || e.expression.contains("$route")
                    || e.expression.contains("$params")
                {
                    return true;
                }
            }
            if Self::nodes_use_routing(&n.children)
                || Self::nodes_use_routing(&n.consequent)
                || Self::nodes_use_routing(&n.alternate)
            {
                return true;
            }
        }
        false
    }

    pub fn component_uses_routing(comp: &Component) -> bool {
        if Self::nodes_use_routing(&comp.root_nodes) {
            return true;
        }
        for s in &comp.scripts {
            if s.lang == ScriptLang::Js
                && (s.code.contains("navigate(")
                    || s.code.contains("$route")
                    || s.code.contains("$params"))
            {
                return true;
            }
        }
        for d in &comp.derived {
            if d.expression.contains("$route") || d.expression.contains("$params") {
                return true;
            }
        }
        for eff in &comp.effects {
            if eff.code.contains("$route")
                || eff.code.contains("$params")
                || eff.code.contains("navigate(")
            {
                return true;
            }
        }
        false
    }

    fn prepare_script_lookups(&mut self) {
        self.rpc_funcs.clear();
        self.client_funcs.clear();
        let scripts = &self.component.scripts;
        for script in scripts {
            if script.lang == ScriptLang::Python && script.context == ScriptContext::Server {
                for n in Self::extract_python_function_names_ref(&script.code) {
                    let mut stream_name = String::with_capacity(n.len() + 7);
                    stream_name.push_str(n);
                    stream_name.push_str("_stream");
                    self.rpc_funcs.insert(Cow::Owned(stream_name));
                    let mut ws_name = String::with_capacity(n.len() + 3);
                    ws_name.push_str(n);
                    ws_name.push_str("_ws");
                    self.rpc_funcs.insert(Cow::Owned(ws_name));
                    let mut wss_name = String::with_capacity(n.len() + 10);
                    wss_name.push_str(n);
                    wss_name.push_str("_ws_stream");
                    self.rpc_funcs.insert(Cow::Owned(wss_name));
                    self.rpc_funcs.insert(Cow::Borrowed(n));
                }
            } else if script.lang == ScriptLang::Rust && script.context == ScriptContext::Native {
                for n in Self::extract_rust_function_names_ref(&script.code) {
                    self.rpc_funcs.insert(Cow::Borrowed(n));
                }
            } else if script.lang == ScriptLang::Js && script.context == ScriptContext::Client {
                for (name, pass_event) in Self::extract_js_functions_ref(&script.code) {
                    self.client_funcs.insert(name, pass_event);
                }
            }
        }
        for &code in &self.extra_rpc_python {
            for n in Self::extract_python_function_names_ref(code) {
                let mut stream_name = String::with_capacity(n.len() + 7);
                stream_name.push_str(n);
                stream_name.push_str("_stream");
                self.rpc_funcs.insert(Cow::Owned(stream_name));
                let mut ws_name = String::with_capacity(n.len() + 3);
                ws_name.push_str(n);
                ws_name.push_str("_ws");
                self.rpc_funcs.insert(Cow::Owned(ws_name));
                let mut wss_name = String::with_capacity(n.len() + 10);
                wss_name.push_str(n);
                wss_name.push_str("_ws_stream");
                self.rpc_funcs.insert(Cow::Owned(wss_name));
                self.rpc_funcs.insert(Cow::Borrowed(n));
            }
        }
        for &code in &self.extra_rpc_rust {
            for n in Self::extract_rust_function_names_ref(code) {
                self.rpc_funcs.insert(Cow::Borrowed(n));
            }
        }
    }

    #[inline]
    fn is_active_state_var(
        &self,
        ident: &str,
        extra_locals: Option<&FastSet<&str>>,
        scoped_locals: Option<&FastSet<&str>>,
    ) -> bool {
        if !self.state_names.contains(ident) {
            return false;
        }
        if let Some(sc) = scoped_locals {
            if sc.contains(ident) {
                return false;
            }
        }
        if let Some(ex) = extra_locals {
            if ex.contains(ident) {
                return false;
            }
        }
        if !self.local_vars.is_empty() && self.local_vars.iter().any(|&v| v == ident) {
            return false;
        }
        true
    }

    #[inline]
    fn next_var(&mut self, prefix: &str) -> StackVar {
        let id = self.var_id;
        self.var_id += 1;
        StackVar::from_prefix_id(prefix, id)
    }

    fn escape_js_string(s: &str) -> Cow<'_, str> {
        let bytes = s.as_bytes();
        let Some(first) = bytes
            .iter()
            .position(|&b| matches!(b, b'\\' | b'"' | b'\n' | b'\r' | b'\t'))
        else {
            return Cow::Borrowed(s);
        };
        let mut out = String::with_capacity(s.len() + 8);
        out.push_str(&s[..first]);
        let mut last = first;
        for (idx, &b) in bytes.iter().enumerate().skip(first) {
            let esc = match b {
                b'\\' => "\\\\",
                b'"' => "\\\"",
                b'\n' => "\\n",
                b'\r' => "\\r",
                b'\t' => "\\t",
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
        Cow::Owned(out)
    }

    fn escape_html(s: &str) -> Cow<'_, str> {
        let bytes = s.as_bytes();
        let Some(first) = bytes
            .iter()
            .position(|&b| matches!(b, b'&' | b'<' | b'>' | b'"'))
        else {
            return Cow::Borrowed(s);
        };
        let mut out = String::with_capacity(s.len() + 12);
        out.push_str(&s[..first]);
        let mut last = first;
        for (idx, &b) in bytes.iter().enumerate().skip(first) {
            let esc = match b {
                b'&' => "&amp;",
                b'<' => "&lt;",
                b'>' => "&gt;",
                b'"' => "&quot;",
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
        Cow::Owned(out)
    }

    pub fn format_expr(&self, expr: &str) -> String {
        self.format_expr_cow(expr, None).into_owned()
    }

    #[inline]
    fn format_expr_cow<'b>(
        &self,
        expr: &'b str,
        extra_locals: Option<&FastSet<&'b str>>,
    ) -> Cow<'b, str> {
        if self.state_names.is_empty() {
            return Cow::Borrowed(expr);
        }
        let bytes = expr.as_bytes();
        let len = bytes.len();
        let mut out: Option<String> = None;
        let mut last_copied = 0usize;
        let mut i = 0usize;
        let mut scoped_locals: Option<FastSet<&'b str>> = None;
        let mut prev_ident: Option<&'b str> = None;

        while i < len {
            let b = bytes[i];
            if b == b'"' || b == b'\'' || b == b'`' {
                let quote = b;
                i += 1;
                while i < len {
                    let sb = bytes[i];
                    if sb == b'\\' && i + 1 < len {
                        let ch_len = expr[i + 1..].chars().next().map_or(0, |c| c.len_utf8());
                        i += 1 + ch_len;
                        continue;
                    }
                    // Inside backtick template literals, format ${...} expressions recursively
                    if quote == b'`' && sb == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
                        i += 2;
                        let inner_start = i;
                        let mut inner_end = i;
                        let mut depth = 1usize;
                        let mut in_q: Option<u8> = None;
                        let mut esc = false;
                        while i < len {
                            let ib = bytes[i];
                            if let Some(iq) = in_q {
                                if esc {
                                    esc = false;
                                } else if ib == b'\\' {
                                    esc = true;
                                } else if ib == iq {
                                    in_q = None;
                                }
                            } else if ib == b'"' || ib == b'\'' || ib == b'`' {
                                in_q = Some(ib);
                            } else if ib == b'{' {
                                depth += 1;
                            } else if ib == b'}' {
                                depth -= 1;
                                if depth == 0 {
                                    inner_end = i;
                                    i += 1;
                                    break;
                                }
                            }
                            i += 1;
                            inner_end = i;
                        }
                        let inner = &expr[inner_start..inner_end];
                        let merged_locals: Option<FastSet<&'b str>>;
                        let pass_locals: Option<&FastSet<&'b str>> = match (extra_locals, scoped_locals.as_ref()) {
                            (None, None) => None,
                            (Some(ex), None) => Some(ex),
                            (None, Some(sc)) => Some(sc),
                            (Some(ex), Some(sc)) => {
                                let mut m = fast_set_cap(ex.len() + sc.len());
                                m.extend(ex.iter().copied());
                                m.extend(sc.iter().copied());
                                merged_locals = Some(m);
                                merged_locals.as_ref()
                            }
                        };
                        if let Cow::Owned(formatted_inner) = self.format_expr_cow(inner, pass_locals) {
                            let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 16));
                            buf.push_str(&expr[last_copied..inner_start]);
                            buf.push_str(&formatted_inner);
                            last_copied = inner_end;
                        }
                        continue;
                    }
                    i += 1;
                    if sb == quote {
                        break;
                    }
                }
                continue;
            }
            if b == b'(' {
                let mut p = i + 1;
                let mut depth = 1usize;
                while p < len && depth > 0 {
                    match bytes[p] {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    p += 1;
                }
                if depth == 0 {
                    let after = skip_ws_fwd(expr, bytes, p);
                    if after + 1 < len && bytes[after] == b'=' && bytes[after + 1] == b'>' {
                        let inner = &expr[i + 1..p - 1];
                        for param in inner.split(',') {
                            let name = param.split('=').next().unwrap_or("").trim();
                            if !name.is_empty()
                                && name.chars().all(|ch| ch.is_alphanumeric() || ch == '_')
                            {
                                scoped_locals.get_or_insert_with(fast_set).insert(name);
                            }
                        }
                    }
                }
                prev_ident = None;
                i += 1;
                continue;
            }
            if let Some(step) = is_js_ident_start_at(expr, bytes, i) {
                let start = i;
                i += step;
                while i < len {
                    if let Some(cstep) = is_js_ident_cont_at(expr, bytes, i) {
                        i += cstep;
                    } else {
                        break;
                    }
                }
                let ident = &expr[start..i];
                let is_prop_access = start > 0 && bytes[start - 1] == b'.';

                if let Some(prev) = prev_ident {
                    if prev == "let" || prev == "const" || prev == "var" || prev == "function" {
                        scoped_locals.get_or_insert_with(fast_set).insert(ident);
                    }
                }

                let peek_idx = skip_ws_fwd(expr, bytes, i);
                if peek_idx + 1 < len && bytes[peek_idx] == b'=' && bytes[peek_idx + 1] == b'>' {
                    scoped_locals.get_or_insert_with(fast_set).insert(ident);
                }

                if !is_prop_access
                    && self.is_active_state_var(ident, extra_locals, scoped_locals.as_ref())
                {
                    let is_object_key = peek_idx < len
                        && bytes[peek_idx] == b':'
                        && matches!(prev_non_ws_char(expr, bytes, start), Some('{') | Some(','));
                    if !is_object_key {
                        let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 16));
                        buf.push_str(&expr[last_copied..start]);
                        buf.push_str("state.");
                        buf.push_str(ident);
                        last_copied = i;
                    }
                }
                prev_ident = Some(ident);
            } else {
                if b < 0x80 {
                    if matches!(b, b';' | b'{' | b'}' | b'(' | b')' | b',') {
                        prev_ident = None;
                    }
                    i += 1;
                } else {
                    let ch_len = expr[i..].chars().next().map_or(1, |c| c.len_utf8());
                    i += ch_len;
                }
            }
        }

        match out {
            None => Cow::Borrowed(expr),
            Some(mut buf) => {
                if last_copied < len {
                    buf.push_str(&expr[last_copied..]);
                }
                Cow::Owned(buf)
            }
        }
    }

    fn extract_js_functions_ref(code: &str) -> Vec<(&str, bool)> {
        let mut funcs = Vec::new();
        for raw_line in code.lines() {
            let line = raw_line.trim();
            if let Some(r) = line
                .strip_prefix("function ")
                .or_else(|| line.strip_prefix("async function "))
            {
                if let Some((lp, rp)) = r.find('(').and_then(|lp| r.find(')').map(|rp| (lp, rp))) {
                    let fn_name = r[..lp].trim();
                    let params = r[lp + 1..rp].trim();
                    let pass_event = !params.is_empty()
                        && !params.split(',').next().unwrap_or("").contains('=');
                    if !fn_name.is_empty() {
                        funcs.push((fn_name, pass_event));
                    }
                }
            } else if let Some(r) = line
                .strip_prefix("const ")
                .or_else(|| line.strip_prefix("let "))
            {
                if let Some(eq_idx) = r.find('=') {
                    let rhs = r[eq_idx + 1..].trim();
                    if rhs.starts_with("function")
                        || rhs.starts_with("async ")
                        || rhs.contains("=>")
                    {
                        let fn_name = r[..eq_idx].trim();
                        let pass_event = rhs
                            .find('(')
                            .and_then(|lp| rhs.find(')').map(|rp| &rhs[lp + 1..rp]))
                            .map(|p| {
                                let p = p.trim();
                                !p.is_empty() && !p.split(',').next().unwrap_or("").contains('=')
                            })
                            .unwrap_or(false);
                        if !fn_name.is_empty() {
                            funcs.push((fn_name, pass_event));
                        }
                    }
                }
            }
        }
        funcs
    }

    pub fn extract_js_functions(code: &str) -> Vec<(String, bool)> {
        Self::extract_js_functions_ref(code)
            .into_iter()
            .map(|(n, p)| (n.to_string(), p))
            .collect()
    }

    fn rewrite_rpc_calls_with_await<'b>(
        expr: &'b str,
        rpc_funcs: &FastSet<Cow<'_, str>>,
    ) -> (Cow<'b, str>, bool) {
        if rpc_funcs.is_empty() {
            let has_await = expr.contains("await ");
            return (Cow::Borrowed(expr), has_await);
        }

        let bytes = expr.as_bytes();
        let len = bytes.len();
        let mut out: Option<String> = None;
        let mut last_copied = 0usize;
        let mut i = 0usize;
        let mut used_async = false;

        while i < len {
            let b = bytes[i];
            if b == b'"' || b == b'\'' || b == b'`' {
                let q = b;
                i += 1;
                while i < len {
                    let sb = bytes[i];
                    if sb == b'\\' && i + 1 < len {
                        let ch_len = expr[i + 1..].chars().next().map_or(0, |c| c.len_utf8());
                        i += 1 + ch_len;
                        continue;
                    }
                    i += 1;
                    if sb == q {
                        break;
                    }
                }
                continue;
            }

            if let Some(step) = is_js_ident_start_at(expr, bytes, i) {
                let start = i;
                i += step;
                while i < len {
                    if let Some(cstep) = is_js_ident_cont_at(expr, bytes, i) {
                        i += cstep;
                    } else {
                        break;
                    }
                }
                let ident = &expr[start..i];
                if ident == "await" {
                    used_async = true;
                }

                let is_prop = start > 0 && bytes[start - 1] == b'.';
                let peek = skip_ws_fwd(expr, bytes, i);

                if !is_prop && rpc_funcs.contains(ident) && peek < len && bytes[peek] == b'(' {
                    // Find matching closing paren
                    let mut p = peek + 1;
                    let mut depth = 1usize;
                    let mut in_q: Option<u8> = None;
                    let mut esc = false;
                    while p < len && depth > 0 {
                        let pb = bytes[p];
                        if let Some(iq) = in_q {
                            if esc {
                                esc = false;
                            } else if pb == b'\\' {
                                esc = true;
                            } else if pb == iq {
                                in_q = None;
                            }
                        } else if pb == b'"' || pb == b'\'' || pb == b'`' {
                            in_q = Some(pb);
                        } else if pb == b'(' {
                            depth += 1;
                        } else if pb == b')' {
                            depth -= 1;
                        }
                        p += 1;
                    }

                    let after = skip_ws_fwd(expr, bytes, p);
                    let rest_after = &expr[after..];
                    let chained_promise = rest_after.starts_with(".then(")
                        || rest_after.starts_with(".catch(")
                        || rest_after.starts_with(".finally(");

                    let already_awaited = match out.as_ref() {
                        Some(buf) => {
                            let tail = &expr[last_copied..start];
                            if !tail.trim().is_empty() {
                                tail.trim_end().ends_with("await")
                            } else {
                                buf.trim_end().ends_with("await")
                            }
                        }
                        None => expr[..start].trim_end().ends_with("await"),
                    };
                    if !chained_promise && !already_awaited {
                        let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 16));
                        buf.push_str(&expr[last_copied..start]);
                        buf.push_str("await ");
                        buf.push_str(ident);
                        last_copied = i;
                        used_async = true;
                    }
                }
            } else if b < 0x80 {
                i += 1;
            } else {
                let ch_len = expr[i..].chars().next().map_or(1, |c| c.len_utf8());
                i += ch_len;
            }
        }

        match out {
            None => (Cow::Borrowed(expr), used_async),
            Some(mut buf) => {
                if last_copied < len {
                    buf.push_str(&expr[last_copied..]);
                }
                (Cow::Owned(buf), used_async)
            }
        }
    }

    fn count_braces_outside_quotes(line: &str) -> i32 {
        let bytes = line.as_bytes();
        if !bytes.iter().any(|&b| b == b'{' || b == b'}') {
            return 0;
        }
        let len = bytes.len();
        let mut delta = 0i32;
        let mut i = 0usize;
        while i < len {
            let b = bytes[i];
            if b == b'"' || b == b'\'' || b == b'`' {
                let q = b;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len {
                        let ch_len = line[i + 1..].chars().next().map_or(0, |c| c.len_utf8());
                        i += 1 + ch_len;
                        continue;
                    }
                    if bytes[i] == q {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            if b == b'{' {
                delta += 1;
            } else if b == b'}' {
                delta -= 1;
            }
            i += 1;
        }
        delta
    }

    fn client_code<'b>(&self, script: &'b ScriptBlock) -> Cow<'b, str> {
        if script.compiled_python {
            // Rust already resolved lexical scope. A second source rewrite
            // would duplicate update() calls and mis-handle shadowed names.
            Cow::Borrowed(&script.code)
        } else {
            Cow::Owned(self.compile_client_script(&script.code))
        }
    }

    fn compile_client_script(&self, code: &str) -> String {
        let mut out = String::with_capacity(code.len() + 64);
        let mut brace_depth = 0i32;
        let mut fn_scopes: Vec<(i32, Vec<&str>, bool, bool)> = Vec::new();
        let mut skip_effect_depth = 0i32;

        for raw_line in code.lines() {
            let trimmed = raw_line.trim();
            if skip_effect_depth > 0 {
                skip_effect_depth += Self::count_braces_outside_quotes(raw_line);
                if skip_effect_depth < 0 {
                    skip_effect_depth = 0;
                }
                continue;
            }
            if brace_depth == 0 {
                if let Some(after_label) = trimmed.strip_prefix("$:") {
                    let eff_delta = Self::count_braces_outside_quotes(after_label);
                    if eff_delta > 0 {
                        skip_effect_depth = eff_delta;
                    }
                    continue;
                }
                if trimmed.contains("$props()") {
                    continue;
                }
                if trimmed.starts_with("import ")
                    && trimmed.contains(" from ")
                    && (trimmed.contains(".zvelte")
                        || trimmed.contains("'zvelte'")
                        || trimmed.contains("\"zvelte\"")
                        || trimmed.contains("'svelte'")
                        || trimmed.contains("\"svelte\""))
                {
                    continue;
                }
                if let Some(after_exp) = trimmed.strip_prefix("export let ") {
                    let prop_name = after_exp
                        .trim_end_matches(';')
                        .split('=')
                        .next()
                        .unwrap_or("")
                        .split(':')
                        .next()
                        .unwrap_or("")
                        .trim();
                    if self.prop_names.contains(prop_name) {
                        continue;
                    }
                }
                // Skip top-level hoisted state variable declarations (`let count = 0;`)
                let stripped_decl = trimmed
                    .strip_prefix("let ")
                    .or_else(|| trimmed.strip_prefix("var "))
                    .or_else(|| trimmed.strip_prefix("const "))
                    .map(|s| s.trim());
                if let Some(decl_body) = stripped_decl {
                    if let Some(eq_idx) = decl_body.find('=') {
                        let lhs = decl_body[..eq_idx].trim();
                        if self.state_only_names.contains(lhs) {
                            let rhs = decl_body[eq_idx + 1..].trim_start();
                            let is_fn_expr = rhs.starts_with("function") || rhs.contains("=>");
                            if !is_fn_expr && Self::count_braces_outside_quotes(trimmed) == 0 {
                                continue;
                            }
                        }
                    }
                }
            }

            // Detect function entry (`function f(a)`, `const f = (a) => {`, or lifecycle callbacks)
            let fn_entry: Option<(Vec<&str>, bool)> = if let Some(after_kw) = trimmed
                .strip_prefix("async function ")
                .or_else(|| trimmed.strip_prefix("function "))
            {
                if let (Some(lp), Some(rp)) = (after_kw.find('('), after_kw.find(')')) {
                    Some((
                        after_kw[lp + 1..rp]
                            .split(',')
                            .map(|p| p.split('=').next().unwrap_or("").trim())
                            .filter(|p| !p.is_empty())
                            .collect(),
                        true,
                    ))
                } else {
                    None
                }
            } else if trimmed
                .strip_prefix("const ")
                .or_else(|| trimmed.strip_prefix("let "))
                .is_some_and(|r| r.contains("=>") && trimmed.ends_with('{'))
            {
                if let (Some(lp), Some(rp)) = (trimmed.find('('), trimmed.find(')')) {
                    Some((
                        trimmed[lp + 1..rp]
                            .split(',')
                            .map(|p| p.split('=').next().unwrap_or("").trim())
                            .filter(|p| !p.is_empty())
                            .collect(),
                        true,
                    ))
                } else {
                    Some((Vec::new(), true))
                }
            } else if (trimmed.starts_with("onMount(")
                || trimmed.starts_with("onDestroy(")
                || trimmed.starts_with("$effect("))
                && Self::count_braces_outside_quotes(trimmed) > 0
            {
                Some((Vec::new(), false))
            } else {
                None
            };

            if let Some((params, auto_update)) = fn_entry {
                let next_depth = brace_depth + Self::count_braces_outside_quotes(raw_line);
                if next_depth > brace_depth {
                    fn_scopes.push((brace_depth, params, false, auto_update));
                    out.push_str(&self.format_expr_cow(raw_line, None));
                    out.push('\n');
                    brace_depth = next_depth;
                    continue;
                }
            }

            let active_locals: Option<FastSet<&str>> = if fn_scopes.iter().any(|(_, p, _, _)| !p.is_empty()) {
                let mut set = fast_set();
                for (_, params, _, _) in &fn_scopes {
                    for &p in params {
                        set.insert(p);
                    }
                }
                Some(set)
            } else {
                None
            };

            // Track local declarations inside function bodies cleanly
            if brace_depth > 0 {
                if let Some(decl) = trimmed
                    .strip_prefix("let ")
                    .or_else(|| trimmed.strip_prefix("const "))
                    .or_else(|| trimmed.strip_prefix("var "))
                {
                    let rest = decl.trim();
                    let end = rest
                        .find(|c: char| !c.is_alphanumeric() && c != '_')
                        .unwrap_or(rest.len());
                    let name = &rest[..end];
                    if !name.is_empty() {
                        if let Some((_, params, _, _)) = fn_scopes.last_mut() {
                            params.push(name);
                        }
                    }
                }
            }

            let delta = Self::count_braces_outside_quotes(raw_line);
            let closing_fn = delta < 0
                && fn_scopes
                    .last()
                    .is_some_and(|(entry_d, _, _, _)| brace_depth + delta <= *entry_d);

            if closing_fn && trimmed == "}" {
                if let Some((_, _, mutated, auto_update)) = fn_scopes.pop() {
                    if mutated && auto_update {
                        out.push_str("    if (typeof update === \"function\") update();\n");
                    }
                }
                out.push_str(raw_line);
                out.push('\n');
                brace_depth += delta;
                continue;
            }

            let rewritten = self.format_expr_cow(raw_line, active_locals.as_ref());
            if let Some((_, _, mutated, _)) = fn_scopes.last_mut() {
                if rewritten.contains("state.") {
                    *mutated = true;
                }
            }
            out.push_str(&rewritten);
            out.push('\n');
            brace_depth += delta;

            if closing_fn {
                fn_scopes.pop();
            }
        }

        let trimmed = out.trim();
        if trimmed.len() == out.len() {
            out
        } else {
            trimmed.to_string()
        }
    }

    pub fn minify_output(out: CodegenOutput) -> CodegenOutput {
        CodegenOutput {
            html: crate::compiler::minify::minify_html(&out.html),
            js: crate::compiler::minify::minify_js(&out.js),
            source_map: out.source_map,
        }
    }

    fn extract_python_function_names_ref(code: &str) -> Vec<&str> {
        let mut names = Vec::new();
        for raw_line in code.lines() {
            // Only module-level definitions are callable on the worker. Nested
            // helpers can also collide with JS keywords or the runtime update().
            let line = raw_line.trim_end();
            let rest = line
                .strip_prefix("def ")
                .or_else(|| line.strip_prefix("async def "));
            if let Some(r) = rest {
                if let Some(paren_idx) = r.find('(') {
                    let fn_name = r[..paren_idx].trim();
                    if !fn_name.is_empty() {
                        names.push(fn_name);
                    }
                }
            }
        }
        names
    }

    pub fn extract_python_function_names(code: &str) -> Vec<String> {
        Self::extract_python_function_names_ref(code)
            .into_iter()
            .map(|s| s.to_string())
            .collect()
    }

    fn extract_rust_function_names_ref(code: &str) -> Vec<&str> {
        let mut names = Vec::new();
        for raw_line in code.lines() {
            let line = raw_line.trim();
            if line.contains("extern \"C\" fn ") || line.contains("extern fn ") {
                if let Some(fn_idx) = line.find("fn ") {
                    let after_fn = &line[fn_idx + 3..];
                    if let Some(paren_idx) = after_fn.find('(') {
                        let fn_name = after_fn[..paren_idx].trim();
                        if !fn_name.is_empty() {
                            names.push(fn_name);
                        }
                    }
                }
            }
        }
        names
    }

    pub fn extract_rust_function_names(code: &str) -> Vec<String> {
        Self::extract_rust_function_names_ref(code)
            .into_iter()
            .map(|s| s.to_string())
            .collect()
    }

    pub fn generate_html(&self) -> String {
        self.generate_html_with_css(None, &self.component.styles, None)
    }

    pub fn generate_html_with_css(
        &self,
        tailwind_base: Option<&str>,
        custom_styles: &str,
        tailwind_utilities: Option<&str>,
    ) -> String {
        self.generate_html_with_ssr(
            tailwind_base,
            custom_styles,
            tailwind_utilities,
            None,
            "app.js",
        )
    }

    pub fn generate_html_with_ssr(
        &self,
        tailwind_base: Option<&str>,
        custom_styles: &str,
        tailwind_utilities: Option<&str>,
        ssr_html: Option<&str>,
        script_src: &str,
    ) -> String {
        let base_t = tailwind_base.map(|b| b.trim()).unwrap_or("");
        let custom_t = custom_styles.trim();
        let utils_t = tailwind_utilities.map(|u| u.trim()).unwrap_or("");
        let css_len = base_t.len() + custom_t.len() + utils_t.len() + 8;
        let ssr_len = ssr_html.map(|s| s.len() + 32).unwrap_or(0);

        let title = Self::escape_html(self.project_name);
        let mut html = String::with_capacity(280 + title.len() + css_len + ssr_len);
        html.push_str(
            "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n  <meta charset=\"UTF-8\">\n  <meta name=\"viewport\" content=\"width=device-width, initial-scale=1.0\">\n  <title>",
        );
        html.push_str(&title);
        html.push_str(" - Zvelte</title>\n");

        if !base_t.is_empty() || !custom_t.is_empty() || !utils_t.is_empty() {
            html.push_str("  <style>\n");
            let mut need_nl = false;
            if !base_t.is_empty() {
                html.push_str(base_t);
                need_nl = true;
            }
            if !custom_t.is_empty() {
                if need_nl {
                    html.push('\n');
                }
                html.push_str(custom_t);
                need_nl = true;
            }
            if !utils_t.is_empty() {
                if need_nl {
                    html.push('\n');
                }
                html.push_str(utils_t);
            }
            let trim_len = html.trim_end().len();
            html.truncate(trim_len);
            html.push_str("\n  </style>\n");
        }

        html.push_str("</head>\n<body>\n");
        if let Some(ssr) = ssr_html {
            html.push_str("  <div id=\"app\" data-zvelte-ssr=\"true\">");
            html.push_str(ssr);
            html.push_str("</div>\n");
        } else {
            html.push_str("  <div id=\"app\"></div>\n");
        }
        html.push_str("  <script src=\"");
        html.push_str(script_src);
        html.push_str("\"></script>\n</body>\n</html>\n");
        html
    }

    pub fn generate_js(&mut self) -> String {
        self.prepare_script_lookups();
        let hint = self.component.states.len() + self.component.derived.len() + self.component.root_nodes.len();
        self.line_mappings.clear();
        if self.maps { self.line_mappings.reserve(512 + hint * 8); }
        let mut sb = String::with_capacity(12288 + hint * 256 + self.extra_wasm_bridge.len());

        emit_str!(
            self,
            &mut sb,
            None,
            r#"(function() {
  "use strict";

  // Zvelte Reactive Runtime (Fine-Grained DOM Updates)
  const __slots = null;
  const state = {
"#
        );

        let comp = self.component;

        // Emit state initializers + `$:` derived slots
        for state in &comp.states {
            let map = Some((self.src_idx, state.line.saturating_sub(1)));
            sb.push_str("    ");
            sb.push_str(&state.name);
            sb.push_str(": ");
            sb.push_str(&state.initial_value);
            sb.push_str(",\n");
            if self.maps {
                let nl = if state.initial_value.as_bytes().contains(&b'\n') {
                    1 + state.initial_value.as_bytes().iter().filter(|&&b| b == b'\n').count()
                } else {
                    1
                };
                self.line_mappings.resize(self.line_mappings.len() + nl, map);
            }
        }
        for prop in &comp.props {
            if !self.state_only_names.contains(prop.name.as_str()) {
                let def = prop.default_value.as_deref().unwrap_or("undefined");
                let map = Some((self.src_idx, prop.line.saturating_sub(1)));
                sb.push_str("    ");
                sb.push_str(&prop.name);
                sb.push_str(": ");
                sb.push_str(def);
                sb.push_str(",\n");
                if self.maps {
                    let nl = if def.as_bytes().contains(&b'\n') {
                        1 + def.as_bytes().iter().filter(|&&b| b == b'\n').count()
                    } else {
                        1
                    };
                    self.line_mappings.resize(self.line_mappings.len() + nl, map);
                }
            }
        }
        for der in &comp.derived {
            if !self.state_only_names.contains(der.name.as_str()) {
                sb.push_str("    ");
                sb.push_str(&der.name);
                sb.push_str(": null,\n");
                if self.maps { self.line_mappings.push(Some((self.src_idx, der.line.saturating_sub(1)))); }
            }
        }

        emit_str!(self, &mut sb, None, "  };\n");
        self.emit_derived(&mut sb);
        emit_str!(
            self,
            &mut sb,
            None,
            r##"  }
  __recompute_derived();

"##
        );
        emit_str!(self, &mut sb, None, include_str!("runtime/reactivity.js"));
        if self.hydrate {
            emit_str!(self, &mut sb, None, include_str!("runtime/hydrate.js"));
        } else {
            emit_str!(self, &mut sb, None, r#"  const __cursors = null;
  function __el(parent, tag) { return document.createElement(tag); }
  function __text(parent, text) { return document.createTextNode(text == null ? "" : text); }
  function __put(parent, node) { parent.appendChild(node); }
  function __reset(node) { node.replaceChildren(); }
"#);
        }
        if self.keyed || Self::has_keyed(&comp.root_nodes) {
            emit_str!(self, &mut sb, None, include_str!("runtime/keyed.js"));
        }
        emit_str!(self, &mut sb, None, r##"  const __rt = __runtime(state, __recompute_derived);
  const { subscribe, cleanup: __on_scope_cleanup, update } = __rt;

  // Zvelte v0.2.0 Security, Transitions & Lifecycle Runtime
  function __safeUrl(url) {
    if (url == null) return "";
    const s = String(url).trim();
    const compact = s.replace(/[\s\u0000-\u001F]+/g, "").toLowerCase();
    if (compact.startsWith("javascript:") || compact.startsWith("vbscript:") || compact.startsWith("data:text/html")) {
      return "#blocked";
    }
    return s;
  }
  function __sanitizeHtml(raw) {
    if (raw == null) return "";
    let out = String(raw);
    out = out.replace(/<\s*(script|iframe|object|embed|link|meta)[^>]*>[\s\S]*?<\s*\/\s*\1\s*>/gi, "");
    out = out.replace(/<\s*(script|iframe|object|embed|link|meta)[^>]*\/?\s*>/gi, "");
    out = out.replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, "");
    out = out.replace(/(href|src|action|formaction)\s*=\s*(["'])\s*(?:javascript|vbscript|data\s*:\s*text\/html):[\s\S]*?\2/gi, "$1=\"#blocked\"");
    out = out.replace(/(href|src|action|formaction)\s*=\s*(?:javascript|vbscript|data\s*:\s*text\/html):[^\s>]*/gi, "$1=\"#blocked\"");
    return out;
  }
  function __zvelte_transition(el, kind, dir, opts) {
    opts = opts || {};
    const duration = typeof opts.duration === "number" ? opts.duration : 220;
    const x = typeof opts.x === "number" ? opts.x : 0;
    const y = typeof opts.y === "number" ? opts.y : (kind === "fly" ? 16 : 0);
    const startScale = typeof opts.start === "number" ? opts.start : 0.92;
    const isOut = dir === "out";
    let from = { opacity: 0 };
    let to = { opacity: 1 };
    if (kind === "fly") {
      from = { opacity: 0, transform: "translate(" + x + "px," + y + "px)" };
      to = { opacity: 1, transform: "translate(0px,0px)" };
    } else if (kind === "scale") {
      from = { opacity: 0, transform: "scale(" + startScale + ")" };
      to = { opacity: 1, transform: "scale(1)" };
    } else if (kind === "slide") {
      from = { opacity: 0, transform: "translateY(-8px)" };
      to = { opacity: 1, transform: "translateY(0px)" };
    }
    const frames = isOut ? [to, from] : [from, to];
    if (el && typeof el.animate === "function") {
      try { return el.animate(frames, { duration: duration, easing: "ease-out", fill: "both" }); } catch (_) {}
    }
    if (el && el.style) {
      el.style.transition = "opacity " + duration + "ms ease, transform " + duration + "ms ease";
      el.style.opacity = isOut ? "0" : "1";
    }
    return null;
  }
"##);
        if !self.omit_lifecycle {
            emit_str!(self, &mut sb, None, r##"  let __root_mounted = false;
  const __post_mount_queue = [];
  function __schedule_mount(fn) {
    if (__root_mounted) fn();
    else __post_mount_queue.push(fn);
  }
  function __flush_post_mounts() {
    __root_mounted = true;
    while (__post_mount_queue.length > 0) {
      const f = __post_mount_queue.shift();
      try { f(); } catch (e) { console.error("[Zvelte Lifecycle Error]", e); }
    }
  }
  const __mount_callbacks = [];
  const __destroy_callbacks = [];
  function onMount(fn) { __mount_callbacks.push(fn); }
  function onDestroy(fn) { __destroy_callbacks.push(fn); }
  function $effect(fn) {
    let __c = null;
    let __init_done = false;
    const __run = function() {
      __init_done = true;
      if (typeof __c === "function") { try { __c(); } catch (_) {} }
      __c = fn();
    };
    __on_scope_cleanup(function() {
      if (typeof __c === "function") { try { __c(); } catch (_) {} }
      __c = null;
    });
    subscribe(__run);
    if (__root_mounted) __schedule_mount(function() { if (!__init_done) __run(); });
  }
  __schedule_mount(function() {
    while (__mount_callbacks.length > 0) {
      const mf = __mount_callbacks.shift();
      const cleanup = mf();
      if (typeof cleanup === "function") __destroy_callbacks.push(cleanup);
    }
  });
  function __run_destroys() {
    while (__destroy_callbacks.length > 0) {
      const df = __destroy_callbacks.pop();
      try { df(); } catch (_) {}
    }
  }
  if (typeof window !== "undefined" && window && typeof window.addEventListener === "function") {
    window.addEventListener("beforeunload", __run_destroys);
  }

"##
        );

        }

        // Emit Zvelte v0.3.0 Client-Side Router Runtime when routing tags/APIs are used
        if self.router_enabled || Self::component_uses_routing(comp) {
            let rmode = Self::escape_js_string(self.router_mode);
            let rbase = Self::escape_js_string(self.router_base);
            emit_js!(
                self,
                &mut sb,
                None,
                r##"  // Zvelte v0.3.0 Client-Side Router (History / Hash + Dynamic [slug] Params)
  const __router_mode = "{}";
  const __router_base = "{}";
  function __parseQuery(qs) {{
    const out = {{}};
    if (!qs) return out;
    const raw = qs.charAt(0) === "?" ? qs.slice(1) : qs;
    if (!raw) return out;
    for (const pair of raw.split("&")) {{
      if (!pair) continue;
      const eq = pair.indexOf("=");
      const k = decodeURIComponent(eq >= 0 ? pair.slice(0, eq) : pair);
      const v = eq >= 0 ? decodeURIComponent(pair.slice(eq + 1)) : "";
      out[k] = v;
    }}
    return out;
  }}
  function __readLocation() {{
    if (typeof window === "undefined" || !window.location) {{
      return {{ path: "/", params: {{}}, query: {{}}, hash: "" }};
    }}
    let rawPath = window.location.pathname || "/";
    let search = window.location.search || "";
    let hash = window.location.hash || "";
    if (__router_mode === "hash") {{
      const h = hash.replace(/^#/, "") || "/";
      const qi = h.indexOf("?");
      rawPath = qi >= 0 ? h.slice(0, qi) : h;
      search = qi >= 0 ? h.slice(qi) : "";
    }}
    if (__router_base && rawPath.startsWith(__router_base)) {{
      rawPath = rawPath.slice(__router_base.length) || "/";
    }}
    if (!rawPath.startsWith("/")) rawPath = "/" + rawPath;
    if (rawPath.length > 1 && rawPath.endsWith("/")) rawPath = rawPath.slice(0, -1);
    return {{ path: rawPath, params: {{}}, query: __parseQuery(search), hash: hash }};
  }}
  let $route = __readLocation();
  let $params = $route.params;
  function __matchRoute(pattern, pathname) {{
    if (!pattern) return null;
    if (pattern === "*") return {{}};
    const p = pattern.length > 1 && pattern.endsWith("/") ? pattern.slice(0, -1) : pattern;
    const cur = pathname.length > 1 && pathname.endsWith("/") ? pathname.slice(0, -1) : pathname;
    if (p === cur) return {{}};
    const pSegs = p.split("/").filter(Boolean);
    const cSegs = cur.split("/").filter(Boolean);
    const params = {{}};
    for (let i = 0; i < pSegs.length; i++) {{
      const seg = pSegs[i];
      if (seg.startsWith("[...") && seg.endsWith("]")) {{
        params[seg.slice(4, -1)] = decodeURIComponent(cSegs.slice(i).join("/"));
        return params;
      }}
      if (seg === "*") return params;
      if (i >= cSegs.length) return null;
      if (seg.startsWith("[") && seg.endsWith("]")) {{
        params[seg.slice(1, -1)] = decodeURIComponent(cSegs[i]);
      }} else if (seg.startsWith(":")) {{
        params[seg.slice(1)] = decodeURIComponent(cSegs[i]);
      }} else if (seg !== cSegs[i]) {{
        return null;
      }}
    }}
    if (pSegs.length !== cSegs.length) return null;
    return params;
  }}
  function navigate(to, opts) {{
    opts = opts || {{}};
    const target = String(to || "/");
    if (typeof window !== "undefined" && window.history) {{
      if (__router_mode === "hash") {{
        const nextHash = "#" + (target.startsWith("/") ? target : "/" + target);
        if (opts.replace && typeof window.location.replace === "function") window.location.replace(nextHash);
        else window.location.hash = nextHash;
      }} else {{
        const fullUrl = (__router_base || "") + (target.startsWith("/") ? target : "/" + target);
        if (opts.replace) window.history.replaceState({{}}, "", fullUrl);
        else window.history.pushState({{}}, "", fullUrl);
      }}
      $route = __readLocation();
    }} else {{
      const qi = target.indexOf("?");
      const p = qi >= 0 ? target.slice(0, qi) : target;
      const q = qi >= 0 ? target.slice(qi) : "";
      $route = {{ path: p || "/", params: {{}}, query: __parseQuery(q), hash: "" }};
    }}
    $params = $route.params;
    if (typeof update === "function") update();
  }}
  window.navigate = navigate;
  if (typeof window !== "undefined" && typeof window.addEventListener === "function") {{
    const __onRouteEvt = function() {{
      $route = __readLocation();
      $params = $route.params;
      if (typeof update === "function") update();
    }};
    window.addEventListener("popstate", __onRouteEvt);
    if (__router_mode === "hash") window.addEventListener("hashchange", __onRouteEvt);
  }}

"##,
                rmode,
                rbase
            );
        }

        // Inject compiled WebAssembly runtime bridge if `<script context="wasm">` is present
        if !self.extra_wasm_bridge.trim().is_empty() {
            let bridge = self.extra_wasm_bridge;
            emit_str!(self, &mut sb, None, bridge);
        }

        // Check for server/native RPC scripts across root + imported components
        let mut py_rpc_names: Vec<&str> = Vec::new();
        let mut rs_rpc_names: Vec<&str> = Vec::new();
        for script in &comp.scripts {
            if script.lang == ScriptLang::Python && script.context == ScriptContext::Server {
                py_rpc_names.extend(Self::extract_python_function_names_ref(&script.code));
            } else if script.lang == ScriptLang::Rust && script.context == ScriptContext::Native {
                rs_rpc_names.extend(Self::extract_rust_function_names_ref(&script.code));
            }
        }
        for &code in &self.extra_rpc_python {
            for fn_name in Self::extract_python_function_names_ref(code) {
                if !py_rpc_names.contains(&fn_name) {
                    py_rpc_names.push(fn_name);
                }
            }
        }
        for &code in &self.extra_rpc_rust {
            for fn_name in Self::extract_rust_function_names_ref(code) {
                if !rs_rpc_names.contains(&fn_name) {
                    rs_rpc_names.push(fn_name);
                }
            }
        }

        if !py_rpc_names.is_empty() || !rs_rpc_names.is_empty() {
            emit_str!(
                self,
                &mut sb,
                None,
                r#"  // Zvelte Server & Native RPC Bridge
  async function __zvelte_rpc(method, params) {
    try {
      const response = await fetch("/api/rpc", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ method: method, params: params || [] })
      });
      const data = await response.json();
      if (data && data.error) {
        console.error("[Zvelte RPC Error]", data.error);
        return "RPC Error: " + data.error;
      }
      return data ? data.result : "No response data";
    } catch (err) {
      console.error("[Zvelte RPC Network Error]", err);
      return "Network Error: " + err;
    }
  }
  window.__zvelte_rpc = __zvelte_rpc;

  async function __zvelte_rpc_stream(method, params, onChunk) {
    const response = await fetch("/api/rpc/stream", {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ method: method, params: params || [], stream: true })
    });
    if (!response.body || typeof response.body.getReader !== "function") {
      const text = typeof response.text === "function" ? await response.text() : "";
      let acc = "";
      for (const line of text.split(/\r?\n/)) {
        const trimmed = line.trim();
        if (!trimmed.startsWith("data:")) continue;
        const payload = JSON.parse(trimmed.slice(5).trim());
        if (payload.error) throw new Error(payload.error);
        if (Object.prototype.hasOwnProperty.call(payload, "chunk")) {
          const chunkStr = payload.chunk != null ? String(payload.chunk) : "";
          acc += chunkStr;
          if (typeof onChunk === "function") { onChunk(payload.chunk, acc); update(); }
        }
      }
      return acc;
    }
    const reader = response.body.getReader();
    const decoder = new TextDecoder();
    let buffer = "";
    let fullText = "";
    while (true) {
      const step = await reader.read();
      if (step.done) break;
      buffer += decoder.decode(step.value, { stream: true });
      const frames = buffer.split("\n\n");
      buffer = frames.pop() || "";
      for (const frame of frames) {
        for (const rawLine of frame.split(/\r?\n/)) {
          const line = rawLine.trim();
          if (!line.startsWith("data:")) continue;
          const payload = JSON.parse(line.slice(5).trim());
          if (payload.error) throw new Error(payload.error);
          if (Object.prototype.hasOwnProperty.call(payload, "chunk")) {
            const c = payload.chunk != null ? String(payload.chunk) : "";
            fullText += c;
            if (typeof onChunk === "function") { onChunk(payload.chunk, fullText); update(); }
          }
        }
      }
    }
    return fullText;
  }
  window.__zvelte_rpc_stream = __zvelte_rpc_stream;

  // Zvelte v0.3.0 Bidirectional WebSocket RPC Bridge (ws:// /api/ws)
  let __zvelte_ws = null;
  let __zvelte_ws_ready = null;
  let __zvelte_ws_seq = 0;
  const __zvelte_ws_pending = {};
  function __zvelte_ws_connect() {
    if (__zvelte_ws && __zvelte_ws.readyState === 1) return Promise.resolve(__zvelte_ws);
    if (__zvelte_ws_ready) return __zvelte_ws_ready;
    if (typeof WebSocket === "undefined" || typeof window === "undefined" || !window.location) {
      return Promise.reject(new Error("WebSocket unavailable"));
    }
    const proto = window.location.protocol === "https:" ? "wss:" : "ws:";
    const wsUrl = proto + "//" + window.location.host + "/api/ws";
    __zvelte_ws_ready = new Promise(function(resolve, reject) {
      const ws = new WebSocket(wsUrl);
      __zvelte_ws = ws;
      ws.onopen = function() { __zvelte_ws_ready = null; resolve(ws); };
      ws.onerror = function(e) { __zvelte_ws_ready = null; reject(e); };
      ws.onclose = function() {
        __zvelte_ws = null;
        __zvelte_ws_ready = null;
        for (const k of Object.keys(__zvelte_ws_pending)) {
          __zvelte_ws_pending[k].reject(new Error("WebSocket closed"));
          delete __zvelte_ws_pending[k];
        }
      };
      ws.onmessage = function(evt) {
        let msg;
        try { msg = JSON.parse(evt.data); } catch (_) { return; }
        const entry = msg && msg.id != null ? __zvelte_ws_pending[msg.id] : null;
        if (!entry) return;
        if (msg.error) {
          delete __zvelte_ws_pending[msg.id];
          entry.reject(new Error(msg.error));
          return;
        }
        if (entry.stream) {
          if (Object.prototype.hasOwnProperty.call(msg, "chunk")) {
            const c = msg.chunk != null ? String(msg.chunk) : "";
            entry.acc += c;
            if (typeof entry.onChunk === "function") { entry.onChunk(msg.chunk, entry.acc); update(); }
          }
          if (msg.done) {
            delete __zvelte_ws_pending[msg.id];
            entry.resolve(entry.acc);
          }
        } else {
          delete __zvelte_ws_pending[msg.id];
          entry.resolve(msg.result);
        }
      };
    });
    return __zvelte_ws_ready;
  }
  async function __zvelte_ws_call(method, params, stream, onChunk) {
    let ws;
    try {
      ws = await __zvelte_ws_connect();
    } catch (_) {
      return stream ? __zvelte_rpc_stream(method, params, onChunk) : __zvelte_rpc(method, params);
    }
    // Once sent, a failed response must never cause a second invocation over HTTP.
    const id = ++__zvelte_ws_seq;
    const payload = JSON.stringify({ id, method, params: params || [], stream });
    return new Promise(function(resolve, reject) {
      __zvelte_ws_pending[id] = { resolve, reject, stream, acc: "", onChunk };
      try { ws.send(payload); }
      catch (e) { delete __zvelte_ws_pending[id]; reject(e); }
    });
  }
  function __zvelte_ws_rpc(method, params) {
    return __zvelte_ws_call(method, params, false);
  }
  function __zvelte_ws_stream(method, params, onChunk) {
    return __zvelte_ws_call(method, params, true, onChunk);
  }
  window.__zvelte_ws_rpc = __zvelte_ws_rpc;
  window.__zvelte_ws_stream = __zvelte_ws_stream;

"#
            );

            for &fn_name in &py_rpc_names {
                emit_js!(
                    self,
                    &mut sb,
                    None,
                    r#"  async function {0}(...args) {{
    return await __zvelte_rpc("{0}", args);
  }}
  async function {0}_stream(...args) {{
    const cb = typeof args[args.length - 1] === "function" ? args.pop() : null;
    return await __zvelte_rpc_stream("{0}", args, cb);
  }}
  async function {0}_ws(...args) {{
    return await __zvelte_ws_rpc("{0}", args);
  }}
  async function {0}_ws_stream(...args) {{
    const cb = typeof args[args.length - 1] === "function" ? args.pop() : null;
    return await __zvelte_ws_stream("{0}", args, cb);
  }}
  window.{0} = {0};
  window.{0}_stream = {0}_stream;
  window.{0}_ws = {0}_ws;
  window.{0}_ws_stream = {0}_ws_stream;

"#,
                    fn_name
                );
            }
            for &fn_name in &rs_rpc_names {
                emit_js!(
                    self,
                    &mut sb,
                    None,
                    r#"  async function {0}(...args) {{
    return await __zvelte_rpc("{0}", args);
  }}
  window.{0} = {0};

"#,
                    fn_name
                );
            }
        }

        // Inject user client-side JavaScript scripts (compiled with Svelte-style reactivity)
        for script in &comp.scripts {
            if script.lang == ScriptLang::Js && script.context == ScriptContext::Client {
                let compiled_client = self.client_code(script);
                if !compiled_client.is_empty() {
                    emit_str!(self, &mut sb, Some(script.line), "\n  // User Client Script\n");
                    for (offset, cline) in compiled_client.lines().enumerate() {
                        emit_js!(self, &mut sb, Some(script.line + offset), "  {}\n", cline);
                    }
                }
            }
        }

        // Emit statement-level `$: { ... }` / `$: stmt;` reactive effects
        for eff in &comp.effects {
            let formatted = self.compile_client_effect_block(&eff.code);
            emit_js!(
                self,
                &mut sb,
                Some(eff.line),
                "  $effect(function() {{\n{}\n  }});\n",
                formatted
            );
        }

        emit_str!(
            self,
            &mut sb,
            None,
            r#"  document.addEventListener("DOMContentLoaded", function() {
    const root = document.getElementById("app");
    if (!root) return;
"#
        );
        if self.hydrate {
            emit_str!(self, &mut sb, None, "    __start(root);\n");
        } else {
            emit_str!(self, &mut sb, None, "    if (root.firstChild) root.replaceChildren();\n");
        }

        for node in &comp.root_nodes {
            let node_var = self.emit_node(&mut sb, node, "root");
            emit_js!(self, &mut sb, Some(node.line), "    __put(root, {});\n", node_var);
        }

        if self.hydrate {
            emit_str!(self, &mut sb, None, "    __finish(root);\n");
        }
        if !self.omit_lifecycle {
            emit_str!(self, &mut sb, None, "    __flush_post_mounts();\n");
        }
        emit_str!(
            self,
            &mut sb,
            None,
            "    update();\n  });\n})();\n"
        );

        sb
    }

    fn compile_client_effect_block(&self, code: &str) -> String {
        let trimmed = code.trim();
        let body = if trimmed.starts_with('{') && trimmed.ends_with('}') && trimmed.len() >= 2 {
            trimmed[1..trimmed.len() - 1].trim()
        } else {
            trimmed
        };
        let compiled = self.compile_client_script(body);
        let mut out = String::with_capacity(compiled.len() + 32);
        let mut first = true;
        for l in compiled.lines() {
            if !first {
                out.push('\n');
            }
            first = false;
            out.push_str("    ");
            out.push_str(l);
        }
        out
    }

    #[inline]
    fn is_url_attr(name: &str) -> bool {
        name.eq_ignore_ascii_case("href")
            || name.eq_ignore_ascii_case("src")
            || name.eq_ignore_ascii_case("action")
            || name.eq_ignore_ascii_case("formaction")
    }

    fn sanitize_url_literal(val: &str) -> Cow<'_, str> {
        if !val.as_bytes().contains(&b':') {
            return Cow::Borrowed(val);
        }
        // Check compact lowercase prefix without allocating if possible
        let mut prefix = [0u8; 16];
        let mut plen = 0usize;
        for ch in val.chars() {
            if !ch.is_whitespace() && !ch.is_control() {
                if ch.is_ascii() {
                    prefix[plen] = (ch as u8).to_ascii_lowercase();
                    plen += 1;
                    if plen == 16 {
                        break;
                    }
                } else {
                    return Cow::Borrowed(val);
                }
            }
        }
        let p = &prefix[..plen];
        if p.starts_with(b"javascript:")
            || p.starts_with(b"vbscript:")
            || p.starts_with(b"data:text/html")
        {
            Cow::Borrowed("#blocked")
        } else {
            Cow::Borrowed(val)
        }
    }

    fn has_keyed(nodes: &[Node]) -> bool {
        nodes.iter().any(|n| n.node_type == NodeType::EachBlock || Self::has_keyed(&n.children)
            || Self::has_keyed(&n.consequent) || Self::has_keyed(&n.alternate))
    }

    fn emit_derived(&mut self, mut sb: &mut String) {
        let python = self.component.scripts.iter().any(|s| s.compiled_python);
        let mut assignments = Vec::with_capacity(self.component.derived.len());
        for (i, der) in self.component.derived.iter().enumerate() {
            let value = self.format_expr_cow(&der.expression, None);
            let guard = python
                .then(|| super::dependencies::derived_guard(&value))
                .flatten();
            if let Some(ref watch) = guard {
                emit_js!(
                    self,
                    &mut sb,
                    Some(der.line),
                    "    const __dirty{i} = {watch};\n"
                );
            }
            assignments.push((der, value, guard.is_some()));
        }
        emit_str!(self, &mut sb, None, "  function __recompute_derived() {\n");
        for (i, (der, value, guard)) in assignments.into_iter().enumerate() {
            let check = if guard {
                format!("if (__dirty{i}()) ")
            } else {
                String::new()
            };
            emit_js!(
                self,
                &mut sb,
                Some(der.line),
                "    {check}state.{} = {value};\n",
                der.name
            );
        }
    }

    fn dependency_argument(&self, expr: &str) -> Cow<'static, str> {
        let python =
            expr.contains("__py_") && self.component.scripts.iter().any(|s| s.compiled_python);
        super::dependencies::argument(expr, python)
    }

    fn row_local(&self, nodes: &[Node], item: &str, index: Option<&str>) -> bool {
        let local = |s: &str| s.trim() == item || index == Some(s.trim());
        nodes.iter().all(|n| match n.node_type {
            NodeType::Text => true,
            NodeType::DynamicText => local(&n.content),
            NodeType::Element => n.tag.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                && self.component_map.is_none_or(|map| !map.contains_key(&n.tag))
                && n.events.is_empty() && n.bindings.is_empty() && n.actions.is_empty() && n.transitions.is_empty()
                && n.attributes.iter().all(|a| a.value.strip_prefix('{')
                    .and_then(|s| s.strip_suffix('}')).is_none_or(local))
                && self.row_local(&n.children, item, index),
            _ => false,
        })
    }

    fn emit_keyed(&mut self, sb: &mut String, node: &'a Node, parent: &str, key: &str) -> StackVar {
        let host = self.next_var("each_cont");
        let item = node.item_name.as_deref().unwrap_or("item");
        let index = node.index_name.as_deref();
        let collection = self.format_expr_cow(node.collection.as_deref().unwrap_or("[]"), None);
        let depth = self.local_vars.len();
        self.local_vars.push(item);
        if let Some(i) = index { self.local_vars.push(i); }
        let key_expr = self.format_expr_cow(key, None);
        let idx = index.unwrap_or("__row_index");
        let index_decl = index.map(|i| format!("const {i} = __idx; ")).unwrap_or_default();
        emit_js!(self, sb, Some(node.line),
            "    const {host} = __el({parent}, \"span\");\n    {host}.style.display = \"contents\";\n    __keyed({host}, () => ({collection}), (__list, __idx) => {{ const {item} = __list[__idx]; {index_decl}return ({key_expr}); }}, function({item}, {idx}, __nodes) {{\n");
        for child in &node.children {
            let child_var = self.emit_node(sb, child, host.as_str());
            emit_js!(self, sb, Some(child.line), "      __nodes.push({child_var});\n");
        }
        self.local_vars.truncate(depth);
        let local = self.row_local(&node.children, item, index);
        let indexed = index.is_some();
        let identity = local && !indexed && key.trim() == item;
        emit_js!(self, sb, Some(node.line),
            "      return function(__next_item, __next_index) {{ {item} = __next_item; {idx} = __next_index; }};\n    }}, __rt, {local}, {indexed}, {identity});\n");
        host
    }

    // Compact a sequence of homogeneous arithmetic leaves. Keep DOM structure,
    // including separators, and never cross an event, slot or other binding.
    fn emit_series(&self, sb: &mut String, nodes: &[Node], parent: &str) -> usize {
        if self.maps || nodes.len() < 4 {
            return 0;
        }
        let first = &nodes[0];
        let tag = &first.tag;
        if !tag.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
            || tag.contains('-')
            || self.component_map.is_some_and(|m| m.contains_key(tag))
        {
            return 0;
        }
        let gap = &nodes[1];
        let spaced = gap.node_type == NodeType::Text;
        if spaced && (gap.hot_text_id.is_some() || !gap.content.trim().is_empty()) {
            return 0;
        }
        let python = self.component.scripts.iter().any(|s| s.compiled_python);
        let mut constants = Vec::new();
        let mut pattern = None;
        let mut end = 0;
        let step = if spaced { 2 } else { 1 };
        for i in (0..nodes.len()).step_by(step) {
            let el = &nodes[i];
            if spaced && i > 0 {
                let sep = &nodes[i - 1];
                if sep.node_type != NodeType::Text
                    || sep.content != gap.content
                    || sep.hot_text_id.is_some()
                {
                    break;
                }
            }
            if el.node_type != NodeType::Element
                || el.tag != *tag
                || !el.attributes.is_empty()
                || !el.events.is_empty()
                || !el.bindings.is_empty()
                || !el.actions.is_empty()
                || !el.transitions.is_empty()
                || el.children.len() != 1
                || el.children[0].node_type != NodeType::DynamicText
            {
                break;
            }
            let expr = self.format_expr_cow(&el.children[0].content, None);
            let Some((key, op, n)) = super::dependencies::arithmetic(&expr, python) else {
                break;
            };
            if let Some((ref name, operator)) = pattern {
                if name != key || operator != op {
                    break;
                }
            } else {
                pattern = Some((key.to_owned(), op));
            }
            constants.push(n);
            end = i + 1;
        }
        if constants.len() < 4 {
            return 0;
        }
        let (key, op) = pattern.unwrap();
        let scope = self.scope_attr.as_deref().unwrap_or("");
        let sep = if spaced {
            serde_json::to_string(&gap.content).unwrap()
        } else {
            "null".into()
        };
        let stride = i64::from(constants[1]) - i64::from(constants[0]);
        let values = if constants.len() >= 24
            && constants
                .windows(2)
                .all(|p| i64::from(p[1]) - i64::from(p[0]) == stride)
        {
            format!(
                "Array.from({{length:{}}},(_,i)=>{}+i*({stride}))",
                constants.len(),
                constants[0]
            )
        } else {
            serde_json::to_string(&constants).unwrap()
        };
        writeln!(sb, "    __series({parent}, \"{tag}\", \"{scope}\", {sep}, state, subscribe, \"{key}\", {op}, {values});").unwrap();
        end
    }

    fn emit_node(&mut self, sb: &mut String, node: &'a Node, parent: &str) -> StackVar {
        match node.node_type {
            NodeType::Element => {
                if let Some(cmap) = self.component_map {
                    if let Some(&comp_id) = cmap.get(&node.tag) {
                        return self.emit_component_instance(sb, node, comp_id, parent);
                    }
                }
                if node.tag == "Link" {
                    return self.emit_link_element(sb, node, parent);
                }
                if node.tag == "Route" {
                    return self.emit_route_block(sb, node, parent);
                }
                if node.tag == "Router" {
                    return self.emit_router_switch(sb, node, parent);
                }
                let el_var = self.next_var("el");
                let node_map = Some((self.src_idx, node.line.saturating_sub(1)));
                sb.push_str("    const ");
                sb.push_str(el_var.as_str());
                sb.push_str(" = __el(");
                sb.push_str(parent);
                sb.push_str(", \"");
                sb.push_str(&node.tag);
                sb.push_str("\");\n");
                if self.maps { self.line_mappings.push(node_map); }
                if let Some(ref sa) = self.scope_attr {
                    sb.push_str("    ");
                    sb.push_str(el_var.as_str());
                    sb.push_str(".setAttribute(\"");
                    sb.push_str(sa);
                    sb.push_str("\", \"\");\n");
                    if self.maps { self.line_mappings.push(node_map); }
                }

                // Attributes (with automatic XSS URL protocol filtering on href/src/action/formaction)
                for attr in &node.attributes {
                    let expand_attr = self.expand_variant_groups
                        && (attr.name == "class"
                            || crate::compiler::unocss::is_grouped_attributify_attr(
                                &node.tag,
                                &attr.name,
                            ));
                    let attr_name_esc = Self::escape_js_string(&attr.name);
                    let is_url = Self::is_url_attr(&attr.name);
                    let ab = attr.value.as_bytes();

                    if ab.len() >= 2 && ab[0] == b'{' && ab[ab.len() - 1] == b'}' {
                        let expr = &attr.value[1..attr.value.len() - 1];
                        let normalized_expr = if expand_attr {
                            crate::compiler::unocss::expand_variant_groups_in_expr_cow(expr)
                        } else {
                            Cow::Borrowed(expr)
                        };
                        let formatted = self.format_expr_cow(&normalized_expr, None);
                        let dep = self.dependency_argument(&formatted);
                        if is_url {
                            emit_js!(
                                self,
                                sb,
                                Some(node.line),
                                "    __attr({}, \"{}\", __safeUrl({}));\n",
                                el_var,
                                attr_name_esc,
                                formatted
                            );
                            emit_js!(
                                self,
                                sb,
                                Some(node.line),
                                "    subscribe(() => {{ __attr({}, \"{}\", __safeUrl({})); }}{dep});\n",
                                el_var,
                                attr_name_esc,
                                formatted
                            );
                        } else {
                            emit_js!(
                                self,
                                sb,
                                Some(node.line),
                                "    __attr({}, \"{}\", {});\n",
                                el_var,
                                attr_name_esc,
                                formatted
                            );
                            emit_js!(
                                self,
                                sb,
                                Some(node.line),
                                "    subscribe(() => {{ __attr({}, \"{}\", {}); }}{dep});\n",
                                el_var,
                                attr_name_esc,
                                formatted
                            );
                        }
                    } else {
                        let raw_val: Cow<'_, str> = if expand_attr && !attr.value.is_empty() {
                            crate::compiler::unocss::expand_variant_groups_cow(&attr.value)
                        } else {
                            Cow::Borrowed(attr.value.as_str())
                        };
                        let val = if is_url {
                            Self::sanitize_url_literal(&raw_val)
                        } else {
                            raw_val
                        };
                        let val_esc = Self::escape_js_string(&val);
                        sb.push_str("    ");
                        sb.push_str(el_var.as_str());
                        sb.push_str(".setAttribute(\"");
                        sb.push_str(&attr_name_esc);
                        sb.push_str("\", \"");
                        sb.push_str(&val_esc);
                        sb.push_str("\");\n");
                        if self.maps { self.line_mappings.push(node_map); }
                    }
                }

                // Two-way bindings (bind:value / bind:checked)
                for binding in &node.bindings {
                    let var_name = binding.variable.as_str();
                    let is_state = !self.local_vars.iter().any(|&v| v == var_name)
                        && (self.state_only_names.contains(var_name)
                            || self.prop_names.contains(var_name));
                    let pfx = if is_state { "state." } else { "" };

                    if binding.property == "value" {
                        emit_js!(
                            self,
                            sb,
                            Some(binding.line),
                            "    if (__cursors && {0}.value !== {0}.defaultValue) {1}{2} = {0}.value; else {0}.value = {1}{2} ?? \"\";\n    subscribe(() => {{ if ({0}.value !== {1}{2}) {0}.value = {1}{2} != null ? {1}{2} : \"\"; }});\n    {0}.addEventListener(\"input\", function(e) {{ {1}{2} = e.target.value; update(); }});\n",
                            el_var,
                            pfx,
                            var_name
                        );
                    } else if binding.property == "checked" {
                        emit_js!(
                            self,
                            sb,
                            Some(binding.line),
                            "    if (__cursors && {0}.checked !== {0}.defaultChecked) {1}{2} = {0}.checked; else {0}.checked = Boolean({1}{2});\n    subscribe(() => {{ {0}.checked = Boolean({1}{2}); }});\n    {0}.addEventListener(\"change\", function(e) {{ {1}{2} = e.target.checked; update(); }});\n",
                            el_var,
                            pfx,
                            var_name
                        );
                    }
                }

                // Events (click / on:click / onclick / modifiers / arrow callbacks / awaited RPC)
                if !node.events.is_empty() {
                    for event in &node.events {
                        let raw_trim = event.expression.trim();
                        let mut mod_prefix = String::new();
                        let mut is_once = false;
                        for m in &event.modifiers {
                            match m.as_str() {
                                "preventDefault" => mod_prefix.push_str("event.preventDefault(); "),
                                "stopPropagation" => mod_prefix.push_str("event.stopPropagation(); "),
                                "once" => is_once = true,
                                _ => {}
                            }
                        }

                        let formatted_base: Cow<'_, str> = if self.rpc_funcs.contains(raw_trim) {
                            Cow::Owned(format!("await {}()", raw_trim))
                        } else if let Some(&pass_event) = self.client_funcs.get(raw_trim) {
                            if pass_event {
                                Cow::Owned(format!("{}(event)", raw_trim))
                            } else {
                                Cow::Owned(format!("{}()", raw_trim))
                            }
                        } else {
                            let f = self.format_expr_cow(&event.expression, None);
                            let is_arrow = (raw_trim.starts_with('(') && raw_trim.contains("=>"))
                                || raw_trim.split_whitespace().next().is_some_and(|w| {
                                    raw_trim[w.len()..].trim_start().starts_with("=>")
                                });
                            if is_arrow {
                                let (awaited_arrow, _) =
                                    Self::rewrite_rpc_calls_with_await(&f, &self.rpc_funcs);
                                if awaited_arrow.contains("await ")
                                    && !awaited_arrow.trim_start().starts_with("async ")
                                {
                                    Cow::Owned(format!("await (async {})(event)", awaited_arrow))
                                } else if awaited_arrow.contains("await ") {
                                    Cow::Owned(format!("await ({})(event)", awaited_arrow))
                                } else {
                                    Cow::Owned(format!("({})(event)", awaited_arrow))
                                }
                            } else {
                                match f {
                                    Cow::Borrowed(fb) => {
                                        Self::rewrite_rpc_calls_with_await(fb, &self.rpc_funcs).0
                                    }
                                    Cow::Owned(fo) => {
                                        match Self::rewrite_rpc_calls_with_await(
                                            &fo,
                                            &self.rpc_funcs,
                                        )
                                        .0
                                        {
                                            Cow::Borrowed(_) => Cow::Owned(fo),
                                            Cow::Owned(rewritten) => Cow::Owned(rewritten),
                                        }
                                    }
                                }
                            }
                        };

                        let needs_async = formatted_base.contains("await ");
                        let async_kw = if needs_async { "async " } else { "" };
                        let opts_arg = if is_once { ", { once: true }" } else { "" };
                        emit_js!(
                            self,
                            sb,
                            Some(event.line),
                            "    {}.addEventListener(\"{}\", {}function(event) {{ {}{}; update(); }}{});\n",
                            el_var,
                            event.event_name,
                            async_kw,
                            mod_prefix,
                            formatted_base,
                            opts_arg
                        );
                    }
                }

                // Children
                let mut cursor = 0;
                while cursor < node.children.len() {
                    let used = self.emit_series(sb, &node.children[cursor..], &el_var);
                    if used != 0 {
                        cursor += used;
                        continue;
                    }
                    let child = &node.children[cursor];
                    cursor += 1;
                    // A plain element with a scalar text binding needs no
                    // persistent local names or repeated DOM setup code.
                    if child.node_type == NodeType::Text && child.hot_text_id.is_none() {
                        let text = Self::escape_js_string(&child.content);
                        emit_js!(self, sb, Some(child.line),
                            "    __put({el_var}, __text({el_var}, \"{text}\"));\n");
                        continue;
                    }
                    if child.node_type == NodeType::Element
                        && child.tag.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                        && self.component_map.is_none_or(|m| !m.contains_key(&child.tag))
                        && child.attributes.is_empty() && child.events.is_empty()
                        && child.bindings.is_empty() && child.actions.is_empty()
                        && child.transitions.is_empty() && child.children.len() == 1
                        && child.children[0].node_type == NodeType::DynamicText
                    {
                        let expr = self.format_expr_cow(&child.children[0].content, None);
                        let dep = self.dependency_argument(&expr);
                        if !dep.is_empty() {
                            let scope = self.scope_attr.as_deref().unwrap_or("");
                            emit_js!(self, sb, Some(child.line),
                                "    __leaf({el_var}, \"{}\", \"{scope}\", subscribe, () => ({expr}){dep});\n", child.tag);
                            continue;
                        }
                    }
                    let child_var = self.emit_node(sb, child, el_var.as_str());
                    sb.push_str("    __put(");
                    sb.push_str(el_var.as_str());
                    sb.push_str(", ");
                    sb.push_str(child_var.as_str());
                    sb.push_str(");\n");
                    if self.maps { self.line_mappings.push(Some((self.src_idx, child.line.saturating_sub(1)))); }
                }

                // Actions (`use:action={param}`)
                for act in &node.actions {
                    let act_var = self.next_var("__act");
                    let param_expr = act
                        .param
                        .as_deref()
                        .map(|p| self.format_expr_cow(p, None))
                        .unwrap_or(Cow::Borrowed("undefined"));
                    emit_js!(
                        self,
                        sb,
                        Some(act.line),
                        "    const {} = typeof {} === \"function\" ? {}({}, {}) : null;\n",
                        act_var,
                        act.name,
                        act.name,
                        el_var,
                        param_expr
                    );
                    if act.param.is_some() {
                        emit_js!(
                            self,
                            sb,
                            Some(act.line),
                            "    subscribe(function() {{ if ({0} && typeof {0}.update === \"function\") {0}.update({1}); }});\n",
                            act_var,
                            param_expr
                        );
                    }
                    emit_js!(
                        self,
                        sb,
                        Some(act.line),
                        "    __on_scope_cleanup(function() {{ if ({0} && typeof {0}.destroy === \"function\") {0}.destroy(); }});\n",
                        act_var
                    );
                }

                // Transitions (`transition:fade`, `in:fly`, `out:scale`)
                for tr in &node.transitions {
                    let opts_expr = tr
                        .params
                        .as_deref()
                        .map(|p| self.format_expr_cow(p, None))
                        .unwrap_or(Cow::Borrowed("null"));
                    let k_esc = Self::escape_js_string(&tr.kind);
                    let d_esc = Self::escape_js_string(&tr.direction);
                    emit_js!(
                        self,
                        sb,
                        Some(tr.line),
                        "    {}.setAttribute(\"data-zvelte-transition\", \"{}\");\n",
                        el_var,
                        k_esc
                    );
                    if tr.direction != "out" {
                        emit_js!(
                            self,
                            sb,
                            Some(tr.line),
                            "    __zvelte_transition({}, \"{}\", \"in\", {});\n",
                            el_var,
                            k_esc,
                            opts_expr
                        );
                    }
                    if tr.direction == "out" || tr.direction == "both" {
                        emit_js!(
                            self,
                            sb,
                            Some(tr.line),
                            "    __on_scope_cleanup(function() {{ __zvelte_transition({}, \"{}\", \"{}\", {}); }});\n",
                            el_var,
                            k_esc,
                            d_esc,
                            opts_expr
                        );
                    }
                }

                el_var
            }
            NodeType::Text => {
                let txt_var = self.next_var("txt");
                if let Some(id) = node.hot_text_id {
                    emit_js!(self, sb, Some(node.line),
                        "    const {txt_var} = window.__zvelteText({id}, __on_scope_cleanup);\n");
                    return txt_var;
                }
                let escaped = Self::escape_js_string(&node.content);
                sb.push_str("    const ");
                sb.push_str(txt_var.as_str());
                sb.push_str(" = __text(");
                sb.push_str(parent);
                sb.push_str(", \"");
                sb.push_str(&escaped);
                sb.push_str("\");\n");
                if self.maps { self.line_mappings.push(Some((self.src_idx, node.line.saturating_sub(1)))); }
                txt_var
            }
            NodeType::DynamicText => {
                let dyn_var = self.next_var("txt_dyn");
                let formatted = self.format_expr_cow(&node.content, None);
                let dep = self.dependency_argument(&formatted);
                if !dep.is_empty() {
                    emit_js!(self, sb, Some(node.line),
                        "    const {dyn_var} = __bound({parent}, subscribe, () => ({formatted}){dep});\n");
                    return dyn_var;
                }
                let map_entry = Some((self.src_idx, node.line.saturating_sub(1)));
                let start = sb.len();
                sb.push_str("    const ");
                sb.push_str(dyn_var.as_str());
                sb.push_str(" = __text(");
                sb.push_str(parent);
                sb.push_str(", null);\n    __setNodeText(");
                sb.push_str(dyn_var.as_str());
                sb.push_str(", ");
                sb.push_str(&formatted);
                sb.push_str(");\n    subscribe(() => { __setNodeText(");
                sb.push_str(dyn_var.as_str());
                sb.push_str(", ");
                sb.push_str(&formatted);
                sb.push_str("); }");
                sb.push_str(");\n");
                if self.maps {
                    let nl = sb.as_bytes()[start..].iter().filter(|&&b| b == b'\n').count();
                    self.line_mappings.resize(self.line_mappings.len() + nl, map_entry);
                }
                dyn_var
            }
            NodeType::IfBlock => {
                let if_container = self.next_var("if_cont");
                let scope_var = self.next_var("__scope");
                let cond_expr = node.condition.as_deref().unwrap_or("true");
                let formatted_cond = self.format_expr_cow(cond_expr, None);
                let render_fn = self.next_var("__render_if");
                let prev_scope = self.next_var("__prev_scope");

                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "    const {0} = __el({parent}, \"span\");\n    {0}.style.display = \"contents\";\n    const {1} = __rt.block();\n    let {2}_previous;\n    function {2}() {{\n      const __branch = Boolean({4});\n      if ({2}_previous === __branch) return __flush({1});\n      {2}_previous = __branch;\n      __clear_scope({1});\n      const {3} = __rt.enter({1});\n      try {{\n      __reset({0});\n      if (__branch) {{\n",
                    if_container,
                    scope_var,
                    render_fn,
                    prev_scope,
                    formatted_cond
                );

                for child in &node.consequent {
                    let child_var = self.emit_node(sb, child, if_container.as_str());
                    emit_js!(
                        self,
                        sb,
                        Some(child.line),
                        "        __put({}, {});\n",
                        if_container,
                        child_var
                    );
                }

                if !node.alternate.is_empty() {
                    emit_str!(self, sb, Some(node.line), "      } else {\n");
                    for child in &node.alternate {
                        let child_var = self.emit_node(sb, child, if_container.as_str());
                        emit_js!(
                            self,
                            sb,
                            Some(child.line),
                            "        __put({}, {});\n",
                            if_container,
                            child_var
                        );
                    }
                }

                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "      }}\n      }} finally {{ __rt.enter({0}); }}\n    }}\n    {1}();\n    subscribe({1});\n",
                    prev_scope,
                    render_fn
                );

                if_container
            }
            NodeType::EachBlock => {
                // Unkeyed lists reuse DOM by position, including during hydration.
                let key = node.key_name.as_deref().unwrap_or("__idx");
                self.emit_keyed(sb, node, parent, key)
            }
            NodeType::Slot => {
                let slot_var = self.next_var("slot_cont");
                let sname = if node.content.is_empty() {
                    "default"
                } else {
                    &node.content
                };
                let s_esc = Self::escape_js_string(sname);
                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "    const {0} = __el({parent}, \"span\");\n    {0}.style.display = \"contents\";\n    if (__slots && __slots[\"{1}\"]) {{\n      __slots[\"{1}\"]({0});\n",
                    slot_var,
                    s_esc
                );
                if !node.children.is_empty() {
                    emit_str!(self, sb, Some(node.line), "    } else {\n");
                    for child in &node.children {
                        let child_var = self.emit_node(sb, child, slot_var.as_str());
                        emit_js!(
                            self,
                            sb,
                            Some(child.line),
                            "      __put({}, {});\n",
                            slot_var,
                            child_var
                        );
                    }
                }
                emit_str!(self, sb, Some(node.line), "    }\n");
                slot_var
            }
            NodeType::RawHtml => {
                let html_cont = self.next_var("html_cont");
                let formatted = self.format_expr_cow(&node.content, None);
                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "    const {0} = __el({parent}, \"span\");\n    {0}.style.display = \"contents\";\n    if (__cursors) __cursors.delete({0});\n    let {0}_html = __sanitizeHtml({1});\n    if ({0}.innerHTML !== {0}_html) {0}.innerHTML = {0}_html;\n    subscribe(() => {{ const html = __sanitizeHtml({1}); if (html !== {0}_html) {0}.innerHTML = {0}_html = html; }});\n",
                    html_cont,
                    formatted
                );
                html_cont
            }
            NodeType::AwaitBlock => {
                let await_cont = self.next_var("await_cont");
                let scope_var = self.next_var("__scope");
                let tok_var = self.next_var("__await_tok");
                let has_var = self.next_var("__await_has");
                let last_var = self.next_var("__await_last");
                let check_fn = self.next_var("__check_await");
                let prev_scope = self.next_var("__prev_scope");

                let await_expr = node
                    .await_expr
                    .as_deref()
                    .unwrap_or("Promise.resolve(undefined)");
                let formatted_prom = self.format_expr_cow(await_expr, None);
                let val_ident = node.then_binding.as_deref().unwrap_or("__await_val");
                let err_ident = node.catch_binding.as_deref().unwrap_or("__await_err");

                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "    const {0} = __el({parent}, \"span\");\n    {0}.style.display = \"contents\";\n    const {1} = __rt.block();\n    let {2} = 0;\n    let {3} = false;\n    let {4} = undefined;\n    function {5}_render_then(__resolved_val) {{\n      __clear_scope({1});\n      const {6} = __rt.enter({1});\n      try {{\n        __reset({0});\n        const {7} = __resolved_val;\n",
                    await_cont,
                    scope_var,
                    tok_var,
                    has_var,
                    last_var,
                    check_fn,
                    prev_scope,
                    val_ident
                );
                self.local_vars.push(val_ident);
                for child in &node.consequent {
                    let cv = self.emit_node(sb, child, await_cont.as_str());
                    emit_js!(
                        self,
                        sb,
                        Some(child.line),
                        "        __put({}, {});\n",
                        await_cont,
                        cv
                    );
                }
                self.local_vars.pop();

                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "      }} finally {{ __rt.enter({0}); }}\n    }}\n    function {1}_render_catch(__rejected_err) {{\n      __clear_scope({2});\n      const {0} = __rt.enter({2});\n      try {{\n        __reset({3});\n        const {4} = __rejected_err;\n",
                    prev_scope,
                    check_fn,
                    scope_var,
                    await_cont,
                    err_ident
                );
                self.local_vars.push(err_ident);
                for child in &node.alternate {
                    let cv = self.emit_node(sb, child, await_cont.as_str());
                    emit_js!(
                        self,
                        sb,
                        Some(child.line),
                        "        __put({}, {});\n",
                        await_cont,
                        cv
                    );
                }
                self.local_vars.pop();

                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "      }} finally {{ __rt.enter({0}); }}\n    }}\n    function {1}_render_pending() {{\n      __clear_scope({2});\n      const {0} = __rt.enter({2});\n      try {{\n        __reset({3});\n",
                    prev_scope,
                    check_fn,
                    scope_var,
                    await_cont
                );
                for child in &node.children {
                    let cv = self.emit_node(sb, child, await_cont.as_str());
                    emit_js!(
                        self,
                        sb,
                        Some(child.line),
                        "        __put({}, {});\n",
                        await_cont,
                        cv
                    );
                }

                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    r#"      }} finally {{ __rt.enter({5}); }}
    }}
    function {0}() {{
      const __next = {1};
      if ({2} && __next === {3}) return __flush({6});
      {2} = true;
      {3} = __next;
      const __my_tok = ++{4};
      if (__next && typeof __next.then === "function") {{
        {0}_render_pending();
        __next.then(
          function(__v) {{ if (__my_tok === {4}) {0}_render_then(__v); }},
          function(__e) {{ if (__my_tok === {4}) {0}_render_catch(__e); }}
        );
      }} else {{
        {0}_render_then(__next);
      }}
    }}
    {0}();
    subscribe({0});
    __on_scope_cleanup(function() {{ ++{4}; }});
"#,
                    check_fn,
                    formatted_prom,
                    has_var,
                    last_var,
                    tok_var,
                    prev_scope,
                    scope_var
                );
                await_cont
            }
        }
    }

    fn emit_link_element(&mut self, sb: &mut String, node: &'a Node, parent: &str) -> StackVar {
        let el_var = self.next_var("el");
        let node_map = Some((self.src_idx, node.line.saturating_sub(1)));
        sb.push_str("    const ");
        sb.push_str(el_var.as_str());
        sb.push_str(" = __el(");
        sb.push_str(parent);
        sb.push_str(", \"a\");\n");
        if self.maps { self.line_mappings.push(node_map); }
        if let Some(ref sa) = self.scope_attr {
            sb.push_str("    ");
            sb.push_str(el_var.as_str());
            sb.push_str(".setAttribute(\"");
            sb.push_str(sa);
            sb.push_str("\", \"\");\n");
            if self.maps { self.line_mappings.push(node_map); }
        }

        let mut has_href = false;
        for attr in &node.attributes {
            let target_attr_name = if attr.name == "to" {
                has_href = true;
                "href"
            } else {
                if attr.name == "href" {
                    has_href = true;
                }
                attr.name.as_str()
            };
            let expand_attr = self.expand_variant_groups
                && (target_attr_name == "class"
                    || crate::compiler::unocss::is_grouped_attributify_attr("a", target_attr_name));
            let attr_name_esc = Self::escape_js_string(target_attr_name);
            let is_url = Self::is_url_attr(target_attr_name);
            let ab = attr.value.as_bytes();

            if ab.len() >= 2 && ab[0] == b'{' && ab[ab.len() - 1] == b'}' {
                let expr = &attr.value[1..attr.value.len() - 1];
                let normalized_expr = if expand_attr {
                    crate::compiler::unocss::expand_variant_groups_in_expr_cow(expr)
                } else {
                    Cow::Borrowed(expr)
                };
                let formatted = self.format_expr_cow(&normalized_expr, None);
                if is_url {
                    emit_js!(
                        self,
                        sb,
                        Some(node.line),
                        "    __attr({0}, \"{1}\", __safeUrl({2}));\n    subscribe(() => {{ __attr({0}, \"{1}\", __safeUrl({2})); }});\n",
                        el_var,
                        attr_name_esc,
                        formatted
                    );
                } else {
                    emit_js!(
                        self,
                        sb,
                        Some(node.line),
                        "    __attr({0}, \"{1}\", {2});\n    subscribe(() => {{ __attr({0}, \"{1}\", {2}); }});\n",
                        el_var,
                        attr_name_esc,
                        formatted
                    );
                }
            } else {
                let raw_val: Cow<'_, str> = if expand_attr && !attr.value.is_empty() {
                    crate::compiler::unocss::expand_variant_groups_cow(&attr.value)
                } else {
                    Cow::Borrowed(attr.value.as_str())
                };
                let val = if is_url {
                    Self::sanitize_url_literal(&raw_val)
                } else {
                    raw_val
                };
                let val_esc = Self::escape_js_string(&val);
                sb.push_str("    ");
                sb.push_str(el_var.as_str());
                sb.push_str(".setAttribute(\"");
                sb.push_str(&attr_name_esc);
                sb.push_str("\", \"");
                sb.push_str(&val_esc);
                sb.push_str("\");\n");
                if self.maps { self.line_mappings.push(node_map); }
            }
        }
        if !has_href {
            sb.push_str("    ");
            sb.push_str(el_var.as_str());
            sb.push_str(".setAttribute(\"href\", \"/\");\n");
            if self.maps { self.line_mappings.push(node_map); }
        }

        emit_js!(
            self,
            sb,
            Some(node.line),
            "    {0}.addEventListener(\"click\", function(event) {{ if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return; event.preventDefault(); navigate({0}.getAttribute(\"href\") || \"/\"); }});\n",
            el_var
        );

        for child in &node.children {
            let child_var = self.emit_node(sb, child, el_var.as_str());
            sb.push_str("    __put(");
            sb.push_str(el_var.as_str());
            sb.push_str(", ");
            sb.push_str(child_var.as_str());
            sb.push_str(");\n");
            if self.maps { self.line_mappings.push(Some((self.src_idx, child.line.saturating_sub(1)))); }
        }

        el_var
    }

    fn emit_route_block(&mut self, sb: &mut String, node: &'a Node, parent: &str) -> StackVar {
        let route_cont = self.next_var("route_cont");
        let scope_var = self.next_var("__scope");
        let render_fn = self.next_var("__render_route");
        let prev_scope = self.next_var("__prev_scope");
        let last_key = self.next_var("__rkey");

        let pattern = node
            .attributes
            .iter()
            .find(|a| a.name == "path")
            .map(|a| a.value.as_str())
            .unwrap_or("/");
        let pat_esc = Self::escape_js_string(pattern);

        emit_js!(
            self,
            sb,
            Some(node.line),
            "    const {0} = __el({parent}, \"span\");\n    {0}.style.display = \"contents\";\n    const {1} = __rt.block();\n    let {4} = \"__init__\";\n    function {2}() {{\n      const __m = __matchRoute(\"{5}\", $route.path);\n      const __k = __m ? $route.path + \"|\" + JSON.stringify(__m) : null;\n      if (__k === {4}) {{ if (__m) $params = $route.params = __m; return __flush({1}); }}\n      {4} = __k;\n      __clear_scope({1});\n      const {3} = __rt.enter({1});\n      try {{\n        __reset({0});\n        if (__m) {{\n          $route.params = __m;\n          $params = __m;\n",
            route_cont,
            scope_var,
            render_fn,
            prev_scope,
            last_key,
            pat_esc
        );

        for child in &node.children {
            let child_var = self.emit_node(sb, child, route_cont.as_str());
            emit_js!(
                self,
                sb,
                Some(child.line),
                "          __put({}, {});\n",
                route_cont,
                child_var
            );
        }

        emit_js!(
            self,
            sb,
            Some(node.line),
            "        }}\n      }} finally {{ __rt.enter({0}); }}\n    }}\n    {1}();\n    subscribe({1});\n",
            prev_scope,
            render_fn
        );

        route_cont
    }

    fn emit_router_switch(&mut self, sb: &mut String, node: &'a Node, parent: &str) -> StackVar {
        let router_cont = self.next_var("router_cont");
        let scope_var = self.next_var("__scope");
        let render_fn = self.next_var("__render_router");
        let prev_scope = self.next_var("__prev_scope");
        let last_key = self.next_var("__rtkey");

        let route_children: Vec<&'a Node> = node
            .children
            .iter()
            .filter(|c| c.node_type == NodeType::Element && c.tag == "Route")
            .collect();

        emit_js!(
            self,
            sb,
            Some(node.line),
            "    const {0} = __el({parent}, \"span\");\n    {0}.style.display = \"contents\";\n    const {1} = __rt.block();\n    let {3} = \"__init__\";\n    function {2}() {{\n      let __matched_idx = -1;\n      let __matched_params = null;\n",
            router_cont,
            scope_var,
            render_fn,
            last_key
        );

        for (idx, rnode) in route_children.iter().enumerate() {
            let pattern = rnode
                .attributes
                .iter()
                .find(|a| a.name == "path")
                .map(|a| a.value.as_str())
                .unwrap_or("/");
            let pat_esc = Self::escape_js_string(pattern);
            emit_js!(
                self,
                sb,
                Some(rnode.line),
                "      if (__matched_idx < 0) {{ const __pm = __matchRoute(\"{0}\", $route.path); if (__pm) {{ __matched_idx = {1}; __matched_params = __pm; }} }}\n",
                pat_esc,
                idx
            );
        }

        emit_js!(
            self,
            sb,
            Some(node.line),
            "      const __k = __matched_idx >= 0 ? __matched_idx + \"|\" + $route.path + \"|\" + JSON.stringify(__matched_params) : \"none\";\n      if (__k === {3}) {{ $params = $route.params = __matched_params || {{}}; return __flush({1}); }}\n      {3} = __k;\n      __clear_scope({1});\n      const {2} = __rt.enter({1});\n      try {{\n        __reset({0});\n        $route.params = __matched_params || {{}};\n        $params = $route.params;\n",
            router_cont,
            scope_var,
            prev_scope,
            last_key
        );

        for (idx, rnode) in route_children.iter().enumerate() {
            let kw = if idx == 0 { "if" } else { "} else if" };
            emit_js!(
                self,
                sb,
                Some(rnode.line),
                "        {0} (__matched_idx === {1}) {{\n",
                kw,
                idx
            );
            for child in &rnode.children {
                let child_var = self.emit_node(sb, child, router_cont.as_str());
                emit_js!(
                    self,
                    sb,
                    Some(child.line),
                    "          __put({}, {});\n",
                    router_cont,
                    child_var
                );
            }
        }
        if !route_children.is_empty() {
            emit_str!(self, sb, Some(node.line), "        }\n");
        }

        emit_js!(
            self,
            sb,
            Some(node.line),
            "      }} finally {{ __rt.enter({0}); }}\n    }}\n    {1}();\n    subscribe({1});\n",
            prev_scope,
            render_fn
        );

        router_cont
    }

    fn emit_component_instance(
        &mut self,
        sb: &mut String,
        node: &'a Node,
        comp_id: usize,
        parent: &str,
    ) -> StackVar {
        let inst_var = self.next_var("comp");
        if !self.maps && node.children.is_empty() && node.bindings.is_empty() && node.attributes.len()==1 {
            let attr = &node.attributes[0];
            if attr.name != "slot" && attr.name != "__proto__" {
                if let Some(expr) = attr.value.strip_prefix('{').and_then(|s|s.strip_suffix('}')) {
                    let value = self.format_expr_cow(expr, None);
                    let prop = Self::escape_js_string(&attr.name);
                    let dep = self.dependency_argument(&value);
                    writeln!(sb,"    const {inst_var}=__comp_{comp_id}({{\"{prop}\":{value}}},{{}},{{}},{parent});").unwrap();
                    writeln!(sb,"    __on_scope_cleanup({inst_var}.destroy);").unwrap();
                    writeln!(sb,"    subscribe(()=>{inst_var}.setProp(\"{prop}\",{value}){dep});").unwrap();
                    return inst_var.with_suffix(".el");
                }
            }
        }
        let props_var = self.next_var("props");
        let slots_var = self.next_var("slots");
        let binds_var = self.next_var("binds");

        emit_js!(self, sb, Some(node.line), "    const {} = {{\n", props_var);
        let mut reactive_props: Vec<(Cow<'a, str>, Cow<'a, str>)> = Vec::new();
        for attr in &node.attributes {
            if attr.name == "slot" {
                continue;
            }
            let pname = Self::escape_js_string(&attr.name);
            let ab = attr.value.as_bytes();
            if ab.len() >= 2 && ab[0] == b'{' && ab[ab.len() - 1] == b'}' {
                let expr = &attr.value[1..attr.value.len() - 1];
                let formatted = self.format_expr_cow(expr, None);
                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "      \"{}\": {},\n",
                    pname,
                    formatted
                );
                reactive_props.push((pname, formatted));
            } else if attr.value.is_empty() {
                emit_js!(self, sb, Some(node.line), "      \"{}\": true,\n", pname);
            } else {
                let val_esc = Self::escape_js_string(&attr.value);
                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "      \"{}\": \"{}\",\n",
                    pname,
                    val_esc
                );
            }
        }
        emit_str!(self, sb, Some(node.line), "    };\n");

        emit_js!(self, sb, Some(node.line), "    const {} = {{\n", binds_var);
        let mut bound_props: Vec<(Cow<'a, str>, bool, &'a str)> = Vec::new();
        for binding in &node.bindings {
            let var_name = binding.variable.as_str();
            let is_state = !self.local_vars.iter().any(|&v| v == var_name)
                && (self.state_only_names.contains(var_name)
                    || self.prop_names.contains(var_name));
            let pfx = if is_state { "state." } else { "" };
            let bprop = Self::escape_js_string(&binding.property);
            emit_js!(
                self,
                sb,
                Some(binding.line),
                "      \"{0}\": {{ get: function() {{ return {1}{2}; }}, set: function(__v) {{ if ({1}{2} !== __v) {{ {1}{2} = __v; update(); }} }} }},\n",
                bprop,
                pfx,
                var_name
            );
            bound_props.push((bprop, is_state, var_name));
        }
        emit_str!(self, sb, Some(node.line), "    };\n");

        emit_js!(self, sb, Some(node.line), "    const {} = {{\n", slots_var);
        if !node.children.is_empty() {
            // Partition children by `slot="name"` attribute (BTreeMap keeps keys sorted, zero Node clones)
            let mut named_slots: BTreeMap<&'a str, Vec<&'a Node>> = BTreeMap::new();
            for child in &node.children {
                let slot_name = child
                    .attributes
                    .iter()
                    .find(|a| a.name == "slot")
                    .map(|a| a.value.as_str())
                    .unwrap_or("default");
                named_slots.entry(slot_name).or_default().push(child);
            }
            for (sname, children) in named_slots {
                let s_esc = Self::escape_js_string(sname);
                emit_js!(
                    self,
                    sb,
                    Some(node.line),
                    "      \"{}\": function(__slot_target) {{\n",
                    s_esc
                );
                for c in children {
                    let cvar = self.emit_node(sb, c, "__slot_target");
                    emit_js!(
                        self,
                        sb,
                        Some(c.line),
                        "        __put(__slot_target, {});\n",
                        cvar
                    );
                }
                emit_str!(self, sb, Some(node.line), "      },\n");
            }
        }
        emit_str!(self, sb, Some(node.line), "    };\n");

        emit_js!(
            self,
            sb,
            Some(node.line),
            "    const {0} = __comp_{1}({2}, {3}, {4}, {parent});\n    __on_scope_cleanup(function() {{ if ({0} && {0}.destroy) {0}.destroy(); }});\n",
            inst_var,
            comp_id,
            props_var,
            slots_var,
            binds_var
        );

        for (pname, formatted_expr) in reactive_props {
            let dep = self.dependency_argument(&formatted_expr);
            emit_js!(
                self,
                sb,
                Some(node.line),
                "    subscribe(function() {{ {}.setProp(\"{}\", {}); }}{dep});\n",
                inst_var,
                pname,
                formatted_expr
            );
        }
        for (bprop, is_state, var_name) in bound_props {
            let pfx = if is_state { "state." } else { "" };
            emit_js!(
                self,
                sb,
                Some(node.line),
                "    subscribe(function() {{ {}.setProp(\"{}\", {}{}); }});\n",
                inst_var,
                bprop,
                pfx,
                var_name
            );
        }

        inst_var.with_suffix(".el")
    }

    // Display-only children have no local scripts, lifecycle or output bindings.
    // Keep the same per-instance runtime and prop semantics, sharing the setup.
    fn display_nodes(&self, nodes: &[Node]) -> bool {
        nodes.iter().all(|node| match node.node_type {
            NodeType::Text => true,
            NodeType::DynamicText => !self
                .dependency_argument(&self.format_expr_cow(&node.content, None))
                .is_empty(),
            NodeType::Element => {
                node.tag
                    .as_bytes()
                    .first()
                    .is_some_and(u8::is_ascii_lowercase)
                    && node.events.is_empty()
                    && node.actions.is_empty()
                    && node.transitions.is_empty()
                    && node.bindings.is_empty()
                    && node.attributes.iter().all(|a| !a.value.starts_with('{'))
                    && self.display_nodes(&node.children)
            }
            _ => false,
        })
    }

    fn emit_view(&mut self, sb: &mut String, id: usize) -> bool {
        let comp = self.component;
        let [prop] = comp.props.as_slice() else {
            return false;
        };
        if self.maps
            || !comp.imports.is_empty()
            || !comp.states.is_empty()
            || !comp.derived.is_empty()
            || !comp.effects.is_empty()
            || !comp
                .scripts
                .iter()
                .all(|s| s.compiled_python && s.code.trim().is_empty())
            || !self.display_nodes(&comp.root_nodes)
        {
            return false;
        }
        let fallback = prop.default_value.as_deref().unwrap_or("undefined");
        if fallback != "undefined" && serde_json::from_str::<serde_json::Value>(fallback).is_err() {
            return false;
        }
        writeln!(sb, "  function __comp_{id}(p,s,b,r) {{ return __view(r,p,b,\"{}\",{fallback},(__comp_root,state,subscribe,__on_scope_cleanup)=>{{", prop.name).unwrap();
        for node in &comp.root_nodes {
            let var = self.emit_node(sb, node, "__comp_root");
            writeln!(sb, "    __put(__comp_root,{var});").unwrap();
        }
        sb.push_str("  }); }\n");
        true
    }

    fn emit_child_component_factory(
        &mut self,
        comp_id: usize,
        scope_attr: Option<Cow<'a, str>>,
        src_idx: usize,
        mut sb: &mut String,
    ) {
        self.prepare_script_lookups();
        self.src_idx = src_idx;
        self.scope_attr = scope_attr;
        self.has_slots_context = true;
        if self.emit_view(sb, comp_id) {return;}
        if self.maps { self.line_mappings.reserve(128); }

        emit_js!(
            self,
            &mut sb,
            None,
            r#"  function __comp_{}(__init_props, __slots, __bindings, __parent) {{
    __init_props = __init_props || {{}};
    __bindings = __bindings || {{}};
    const state = {{
"#,
            comp_id
        );

        let comp = self.component;
        for state in &comp.states {
            emit_js!(
                self,
                &mut sb,
                Some(state.line),
                "      {}: {},\n",
                state.name,
                state.initial_value
            );
        }
        for prop in &comp.props {
            let def = prop.default_value.as_deref().unwrap_or("undefined");
            emit_js!(
                self,
                &mut sb,
                Some(prop.line),
                "      {0}: (__bindings[\"{0}\"] ? __bindings[\"{0}\"].get() : (__init_props[\"{0}\"] !== undefined ? __init_props[\"{0}\"] : {1})),\n",
                prop.name,
                def
            );
        }
        for der in &comp.derived {
            if !self.state_only_names.contains(der.name.as_str())
                && !self.prop_names.contains(der.name.as_str())
            {
                emit_js!(self, &mut sb, Some(der.line), "      {}: null,\n", der.name);
            }
        }

        emit_str!(self, &mut sb, None, "    };\n");
        self.emit_derived(sb);
        emit_str!(
            self,
            &mut sb,
            None,
            r#"    }
    __recompute_derived();

    const __rt = __child(__parent, state, __recompute_derived, __bindings);
    const { subscribe, cleanup: __on_scope_cleanup, update, el: __comp_root, onMount, onDestroy, $effect } = __rt;
"#
        );

        for script in &comp.scripts {
            if script.lang == ScriptLang::Js && script.context == ScriptContext::Client {
                let compiled_client = self.client_code(script);
                if !compiled_client.is_empty() {
                    emit_str!(
                        self,
                        &mut sb,
                        Some(script.line),
                        "    // Component Client Script\n"
                    );
                    for (offset, cline) in compiled_client.lines().enumerate() {
                        emit_js!(self, &mut sb, Some(script.line + offset), "    {}\n", cline);
                    }
                }
            }
        }

        for eff in &comp.effects {
            let formatted = self.compile_client_effect_block(&eff.code);
            emit_js!(
                self,
                &mut sb,
                Some(eff.line),
                "    $effect(function() {{\n{}\n    }});\n",
                formatted
            );
        }

        for node in &comp.root_nodes {
            let node_var = self.emit_node(&mut sb, node, "__comp_root");
            emit_js!(
                self,
                &mut sb,
                Some(node.line),
                "    __put(__comp_root, {});\n",
                node_var
            );
        }

        emit_str!(
            self,
            &mut sb,
            None,
            r#"    __rt.mount();
    return __rt;
  }

"#
        );


    }

    /// Generates unified HTML, JS bundle, and optional ECMA-426 v3 source map for a component graph.
    pub fn generate_graph_bundle(
        project_name: &str,
        graph: &ResolvedComponentGraph,
        styles: &UnifiedCssOutput,
        unocss_cfg: &UnoCssConfig,
        minify: bool,
        emit_source_map: bool,
    ) -> CodegenOutput {
        Self::generate_graph_bundle_with_wasm(
            project_name,
            graph,
            styles,
            unocss_cfg,
            minify,
            emit_source_map,
            "",
        )
    }

    pub fn generate_graph_bundle_with_wasm(
        project_name: &str,
        graph: &ResolvedComponentGraph,
        styles: &UnifiedCssOutput,
        unocss_cfg: &UnoCssConfig,
        minify: bool,
        emit_source_map: bool,
        wasm_bridge_js: &str,
    ) -> CodegenOutput {
        Self::generate_graph_bundle_full(
            project_name,
            graph,
            styles,
            unocss_cfg,
            &RoutingConfig::default(),
            minify,
            emit_source_map,
            wasm_bridge_js,
            None,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn generate_graph_bundle_full(
        project_name: &str,
        graph: &ResolvedComponentGraph,
        styles: &UnifiedCssOutput,
        unocss_cfg: &UnoCssConfig,
        routing_cfg: &RoutingConfig,
        minify: bool,
        emit_source_map: bool,
        wasm_bridge_js: &str,
        ssr_html: Option<&str>,
    ) -> CodegenOutput {
        let expand_groups =
            unocss_cfg.enabled && unocss_cfg.mode != "off" && unocss_cfg.variant_group;
        let root_loaded = &graph.components[0];

        // Borrow all Python/Rust server scripts across the graph (zero String clones!)
        let mut all_py: Vec<&str> = Vec::new();
        let mut all_rs: Vec<&str> = Vec::new();
        let mut graph_uses_routing =
            !routing_cfg.prerender.is_empty() || routing_cfg.mode == "hash" || !routing_cfg.base.is_empty();
        for comp_entry in &graph.components {
            if !graph_uses_routing && Self::component_uses_routing(&comp_entry.component) {
                graph_uses_routing = true;
            }
            for s in &comp_entry.component.scripts {
                if s.lang == ScriptLang::Python && s.context == ScriptContext::Server {
                    all_py.push(s.code.as_str());
                } else if s.lang == ScriptLang::Rust && s.context == ScriptContext::Native {
                    all_rs.push(s.code.as_str());
                }
            }
        }

        let mut root_gen = JsCodegen::new(&root_loaded.component, project_name);
        root_gen.hydrate = ssr_html.is_some();
        // Child factories share the lifecycle queue. For a single component
        // check both original and lowered scripts (Python decorators).
        root_gen.omit_lifecycle = minify && graph.components.len() == 1
            && root_loaded.component.effects.is_empty()
            && ["onMount", "onDestroy", "$effect"].iter().all(|hook| {
                !root_loaded.source_text.contains(hook)
                    && !root_loaded.component.scripts.iter().any(|s| s.code.contains(hook))
            });
        root_gen.keyed = graph.components.iter().skip(1).any(|c| Self::has_keyed(&c.component.root_nodes));
        root_gen.maps = emit_source_map;
        root_gen.expand_variant_groups = expand_groups;
        if !root_loaded.child_imports.is_empty() {
            root_gen.component_map = Some(&root_loaded.child_imports);
        }
        root_gen.extra_rpc_python = all_py.clone();
        root_gen.extra_rpc_rust = all_rs.clone();
        root_gen.extra_wasm_bridge = wasm_bridge_js;
        root_gen.router_enabled = routing_cfg.enabled && graph_uses_routing;
        root_gen.router_mode = routing_cfg.mode.as_str();
        root_gen.router_base = routing_cfg.base.as_str();
        if !root_loaded.component.styles.trim().is_empty() {
            root_gen.scope_attr = Some(Cow::Borrowed(root_loaded.scope_attr.as_str()));
        }

        let html = root_gen.generate_html_with_ssr(
            Some(&styles.base_css),
            &styles.processed_custom_style,
            Some(&styles.utilities_css),
            ssr_html,
            if root_gen.router_enabled { "/app.js" } else { "app.js" },
        );

        let mut full_js = root_gen.generate_js();
        let mut full_mappings = std::mem::take(&mut root_gen.line_mappings);

        // Emit factories for all imported components (1..N) inside the IIFE before closing `})();`
        if graph.components.len() > 1 {
            let closing_marker = "})();\n";
            if let Some(pos) = full_js.rfind(closing_marker) {
                let removed_tail_lines = full_js[pos..].as_bytes().iter().filter(|&&b| b == b'\n').count();
                full_js.truncate(pos);
                for _ in 0..removed_tail_lines {
                    full_mappings.pop();
                }

                let shared = include_str!("runtime/child.js");
                full_js.reserve(shared.len() + (graph.components.len() - 1) * 1024);
                full_js.push_str(shared);
                if emit_source_map { full_mappings.resize(full_mappings.len() + shared.lines().count(), None); }
                for (idx, child) in graph.components.iter().enumerate().skip(1) {
                    let mut child_gen = JsCodegen::new(&child.component, project_name);
                    child_gen.maps = emit_source_map;
                    child_gen.hydrate = ssr_html.is_some();
                    child_gen.expand_variant_groups = expand_groups;
                    if !child.child_imports.is_empty() {
                        child_gen.component_map = Some(&child.child_imports);
                    }
                    child_gen.extra_rpc_python = all_py.clone();
                    child_gen.extra_rpc_rust = all_rs.clone();
                    let child_scope = if !child.component.styles.trim().is_empty() {
                        Some(Cow::Borrowed(child.scope_attr.as_str()))
                    } else {
                        None
                    };
                    child_gen.line_mappings = full_mappings;
                    child_gen.emit_child_component_factory(idx, child_scope, idx, &mut full_js);
                    full_mappings = child_gen.line_mappings;
                }

                full_js.push_str("})();\n");
                if emit_source_map { full_mappings.push(None); }
            }
        }

        let (final_html, final_js, final_mappings) = if minify {
            let min_html = crate::compiler::minify::minify_html(&html);
            let (min_js, m_maps) =
                crate::compiler::minify::minify_js_with_mappings(&full_js, &full_mappings);
            (min_html, min_js, m_maps)
        } else {
            (html, full_js, full_mappings)
        };

        if emit_source_map {
            let mut js_with_url = final_js;
            if !js_with_url.ends_with('\n') {
                js_with_url.push('\n');
            }
            js_with_url.push_str("//# sourceMappingURL=app.js.map\n");

            let sources: Vec<&str> = graph.components.iter().map(|c| c.rel_path.as_str()).collect();
            let contents: Vec<&str> = graph
                .components
                .iter()
                .map(|c| c.source_text.as_str())
                .collect();
            let map_json = SourceMapBuilder::build("app.js", &sources, &contents, &final_mappings);
            CodegenOutput {
                html: final_html,
                js: js_with_url,
                source_map: Some(map_json),
            }
        } else {
            CodegenOutput {
                html: final_html,
                js: final_js,
                source_map: None,
            }
        }
    }

    pub fn generate(&mut self) -> CodegenOutput {
        self.generate_with_styles(
            &crate::config::types::TailwindConfig::default(),
            &crate::config::types::UnoCssConfig::default(),
            None,
        )
        .unwrap_or_else(|_| CodegenOutput {
            html: self.generate_html(),
            js: self.generate_js(),
            source_map: None,
        })
    }

    pub fn generate_with_tailwind(
        &mut self,
        tailwind_cfg: &crate::config::types::TailwindConfig,
        project_dir: Option<&std::path::Path>,
    ) -> Result<CodegenOutput, String> {
        let tw = crate::compiler::tailwind::compile_tailwind(
            self.component,
            tailwind_cfg,
            project_dir,
        )?;
        let scoped_custom = if !self.component.styles.trim().is_empty() {
            let sa = self
                .scope_attr
                .as_deref()
                .map(|s| s.to_string())
                .unwrap_or_else(|| compute_scope_attr(self.project_name));
            let res = scope_component_css(&tw.processed_custom_style, &sa);
            self.scope_attr = Some(Cow::Owned(sa));
            res
        } else {
            tw.processed_custom_style
        };
        let html = self.generate_html_with_css(
            Some(&tw.tailwind_base),
            &scoped_custom,
            Some(&tw.tailwind_utilities),
        );
        let js = self.generate_js();
        Ok(CodegenOutput {
            html,
            js,
            source_map: None,
        })
    }

    pub fn generate_with_styles(
        &mut self,
        tailwind_cfg: &crate::config::types::TailwindConfig,
        unocss_cfg: &crate::config::types::UnoCssConfig,
        project_dir: Option<&std::path::Path>,
    ) -> Result<CodegenOutput, String> {
        let styles = crate::compiler::unocss::compile_all_styles(
            self.component,
            tailwind_cfg,
            unocss_cfg,
            project_dir,
        )?;
        Ok(self.generate_with_prebuilt_styles(&styles, unocss_cfg))
    }

    pub fn generate_with_prebuilt_styles(
        &mut self,
        styles: &crate::compiler::unocss::UnifiedCssOutput,
        unocss_cfg: &crate::config::types::UnoCssConfig,
    ) -> CodegenOutput {
        self.expand_variant_groups =
            unocss_cfg.enabled && unocss_cfg.mode != "off" && unocss_cfg.variant_group;
        let scoped_custom = if !self.component.styles.trim().is_empty() {
            let sa = self
                .scope_attr
                .as_deref()
                .map(|s| s.to_string())
                .unwrap_or_else(|| compute_scope_attr(self.project_name));
            let res = scope_component_css(&styles.processed_custom_style, &sa);
            self.scope_attr = Some(Cow::Owned(sa));
            res
        } else {
            styles.processed_custom_style.clone()
        };
        let html = self.generate_html_with_css(
            Some(&styles.base_css),
            &scoped_custom,
            Some(&styles.utilities_css),
        );
        let js = self.generate_js();
        CodegenOutput {
            html,
            js,
            source_map: None,
        }
    }
}
