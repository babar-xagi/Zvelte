use std::collections::{HashMap, HashSet};
use crate::compiler::components::{scope_component_css, compute_scope_attr, ResolvedComponentGraph, SourceMapBuilder};
use crate::compiler::unocss::UnifiedCssOutput;
use crate::config::types::UnoCssConfig;
use crate::source::ast::*;

#[derive(Debug, Clone)]
pub struct CodegenOutput {
    pub html: String,
    pub js: String,
    pub source_map: Option<String>,
}

pub struct JsCodegen<'a> {
    component: &'a Component,
    project_name: &'a str,
    var_id: usize,
    _in_dynamic_block: bool,
    expand_variant_groups: bool,
    local_vars: Vec<String>,
    scope_attr: Option<String>,
    component_map: HashMap<String, usize>,
    has_slots_context: bool,
    extra_rpc_python: Vec<String>,
    extra_rpc_rust: Vec<String>,
    extra_wasm_bridge: String,
    src_idx: usize,
    line_mappings: Vec<Option<(usize, usize)>>,
}

impl<'a> JsCodegen<'a> {
    pub fn new(component: &'a Component, project_name: &'a str) -> Self {
        Self {
            component,
            project_name,
            var_id: 0,
            _in_dynamic_block: false,
            expand_variant_groups: true,
            local_vars: Vec::new(),
            scope_attr: None,
            component_map: HashMap::new(),
            has_slots_context: false,
            extra_rpc_python: Vec::new(),
            extra_rpc_rust: Vec::new(),
            extra_wasm_bridge: String::new(),
            src_idx: 0,
            line_mappings: Vec::new(),
        }
    }

    fn is_active_state_var(&self, ident: &str, extra_locals: &HashSet<String>) -> bool {
        if extra_locals.contains(ident) || self.local_vars.iter().any(|v| v == ident) {
            return false;
        }
        self.component.states.iter().any(|s| s.name == ident)
            || self.component.props.iter().any(|p| p.name == ident)
            || self.component.derived.iter().any(|d| d.name == ident)
    }

    fn push_js(&mut self, sb: &mut String, s: &str, src_line: Option<usize>) {
        if s.is_empty() {
            return;
        }
        let line_count = s.matches('\n').count();
        sb.push_str(s);
        let mapping = src_line.map(|l| (self.src_idx, l.saturating_sub(1)));
        for _ in 0..line_count {
            self.line_mappings.push(mapping);
        }
    }

    fn next_var(&mut self, prefix: &str) -> String {
        let id = self.var_id;
        self.var_id += 1;
        format!("{}_{}", prefix, id)
    }

    fn escape_js_string(s: &str) -> String {
        let mut out = String::with_capacity(s.len() + 8);
        for c in s.chars() {
            match c {
                '\\' => out.push_str("\\\\"),
                '"' => out.push_str("\\\""),
                '\n' => out.push_str("\\n"),
                '\r' => out.push_str("\\r"),
                '\t' => out.push_str("\\t"),
                _ => out.push(c),
            }
        }
        out
    }

    fn escape_html(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match c {
                '&' => out.push_str("&amp;"),
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(c),
            }
        }
        out
    }

    pub fn format_expr(&self, expr: &str) -> String {
        let empty = HashSet::new();
        self.format_expr_with_locals(expr, &empty)
    }

    fn format_expr_with_locals(&self, expr: &str, extra_locals: &HashSet<String>) -> String {
        let mut out = String::new();
        let chars: Vec<char> = expr.chars().collect();
        let mut i = 0;
        let mut scoped_locals = extra_locals.clone();
        let mut prev_ident: Option<String> = None;

        while i < chars.len() {
            let c = chars[i];
            if c == '"' || c == '\'' || c == '`' {
                let quote = c;
                out.push(quote);
                i += 1;
                while i < chars.len() {
                    let sc = chars[i];
                    if sc == '\\' && i + 1 < chars.len() {
                        out.push(sc);
                        i += 1;
                        out.push(chars[i]);
                        i += 1;
                        continue;
                    }
                    // Inside backtick template literals, format ${...} expressions recursively
                    if quote == '`' && sc == '$' && i + 1 < chars.len() && chars[i + 1] == '{' {
                        out.push_str("${");
                        i += 2;
                        let mut inner = String::new();
                        let mut depth = 1usize;
                        let mut in_q: Option<char> = None;
                        let mut esc = false;
                        while i < chars.len() {
                            let ic = chars[i];
                            if let Some(iq) = in_q {
                                if esc {
                                    esc = false;
                                } else if ic == '\\' {
                                    esc = true;
                                } else if ic == iq {
                                    in_q = None;
                                }
                            } else if ic == '"' || ic == '\'' || ic == '`' {
                                in_q = Some(ic);
                            } else if ic == '{' {
                                depth += 1;
                            } else if ic == '}' {
                                depth -= 1;
                                if depth == 0 {
                                    i += 1;
                                    break;
                                }
                            }
                            inner.push(ic);
                            i += 1;
                        }
                        out.push_str(&self.format_expr_with_locals(&inner, &scoped_locals));
                        out.push('}');
                        continue;
                    }
                    out.push(sc);
                    i += 1;
                    if sc == quote {
                        break;
                    }
                }
                continue;
            }
            if c == '(' {
                let mut p = i + 1;
                let mut depth = 1usize;
                while p < chars.len() && depth > 0 {
                    match chars[p] {
                        '(' => depth += 1,
                        ')' => depth -= 1,
                        _ => {}
                    }
                    p += 1;
                }
                if depth == 0 {
                    let mut after = p;
                    while after < chars.len() && chars[after].is_whitespace() {
                        after += 1;
                    }
                    if after + 1 < chars.len() && chars[after] == '=' && chars[after + 1] == '>' {
                        let inner: String = chars[i + 1..p - 1].iter().collect();
                        for param in inner.split(',') {
                            let name = param.split('=').next().unwrap_or("").trim();
                            if !name.is_empty()
                                && name
                                    .chars()
                                    .all(|ch| ch.is_alphanumeric() || ch == '_')
                            {
                                scoped_locals.insert(name.to_string());
                            }
                        }
                    }
                }
                prev_ident = None;
                out.push(c);
                i += 1;
                continue;
            }
            if c.is_alphabetic() || c == '_' {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let ident: String = chars[start..i].iter().collect();
                let is_prop_access = start > 0 && chars[start - 1] == '.';

                if let Some(ref prev) = prev_ident {
                    if prev == "let" || prev == "const" || prev == "var" || prev == "function" {
                        scoped_locals.insert(ident.clone());
                    }
                }

                let mut peek_idx = i;
                while peek_idx < chars.len() && chars[peek_idx].is_whitespace() {
                    peek_idx += 1;
                }
                if peek_idx + 1 < chars.len() && chars[peek_idx] == '=' && chars[peek_idx + 1] == '>' {
                    scoped_locals.insert(ident.clone());
                }

                let prev_sig = (0..start)
                    .rev()
                    .map(|idx| chars[idx])
                    .find(|ch| !ch.is_whitespace());
                let is_object_key = peek_idx < chars.len()
                    && chars[peek_idx] == ':'
                    && matches!(prev_sig, Some('{') | Some(','));

                let is_state = !is_prop_access
                    && !is_object_key
                    && self.is_active_state_var(&ident, &scoped_locals);
                if is_state {
                    out.push_str("state.");
                    out.push_str(&ident);
                } else {
                    out.push_str(&ident);
                }
                prev_ident = Some(ident);
            } else {
                if !c.is_whitespace() && matches!(c, ';' | '{' | '}' | '(' | ')' | ',') {
                    prev_ident = None;
                }
                out.push(c);
                i += 1;
            }
        }

        out
    }

    pub fn extract_js_functions(code: &str) -> Vec<(String, bool)> {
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
                        funcs.push((fn_name.to_string(), pass_event));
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
                            funcs.push((fn_name.to_string(), pass_event));
                        }
                    }
                }
            }
        }
        funcs
    }

    fn rewrite_rpc_calls_with_await(expr: &str, rpc_funcs: &HashSet<String>) -> (String, bool) {
        if rpc_funcs.is_empty() {
            let has_await = expr.contains("await ");
            return (expr.to_string(), has_await);
        }

        let chars: Vec<char> = expr.chars().collect();
        let mut out = String::with_capacity(expr.len() + 16);
        let mut i = 0;
        let mut used_async = false;

        while i < chars.len() {
            let c = chars[i];
            if c == '"' || c == '\'' || c == '`' {
                let q = c;
                out.push(q);
                i += 1;
                while i < chars.len() {
                    let sc = chars[i];
                    if sc == '\\' && i + 1 < chars.len() {
                        out.push(sc);
                        out.push(chars[i + 1]);
                        i += 2;
                        continue;
                    }
                    out.push(sc);
                    i += 1;
                    if sc == q {
                        break;
                    }
                }
                continue;
            }

            if c.is_alphabetic() || c == '_' {
                let start = i;
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '_') {
                    i += 1;
                }
                let ident: String = chars[start..i].iter().collect();
                if ident == "await" {
                    used_async = true;
                }

                let is_prop = start > 0 && chars[start - 1] == '.';
                let mut peek = i;
                while peek < chars.len() && chars[peek].is_whitespace() {
                    peek += 1;
                }

                if !is_prop && rpc_funcs.contains(&ident) && peek < chars.len() && chars[peek] == '(' {
                    // Find matching closing paren
                    let mut p = peek + 1;
                    let mut depth = 1usize;
                    let mut in_q: Option<char> = None;
                    let mut esc = false;
                    while p < chars.len() && depth > 0 {
                        let pc = chars[p];
                        if let Some(iq) = in_q {
                            if esc {
                                esc = false;
                            } else if pc == '\\' {
                                esc = true;
                            } else if pc == iq {
                                in_q = None;
                            }
                        } else if pc == '"' || pc == '\'' || pc == '`' {
                            in_q = Some(pc);
                        } else if pc == '(' {
                            depth += 1;
                        } else if pc == ')' {
                            depth -= 1;
                        }
                        p += 1;
                    }

                    let mut after = p;
                    while after < chars.len() && chars[after].is_whitespace() {
                        after += 1;
                    }
                    let rest_after: String = chars[after..].iter().collect();
                    let chained_promise = rest_after.starts_with(".then(")
                        || rest_after.starts_with(".catch(")
                        || rest_after.starts_with(".finally(");

                    let trimmed_out = out.trim_end();
                    let already_awaited = trimmed_out.ends_with("await");
                    if !chained_promise && !already_awaited {
                        out.push_str("await ");
                        used_async = true;
                    }
                }

                out.push_str(&ident);
            } else {
                out.push(c);
                i += 1;
            }
        }

        (out, used_async)
    }

    fn count_braces_outside_quotes(line: &str) -> i32 {
        let mut delta = 0i32;
        let chars: Vec<char> = line.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c == '"' || c == '\'' || c == '`' {
                let q = c;
                i += 1;
                while i < chars.len() {
                    if chars[i] == '\\' && i + 1 < chars.len() {
                        i += 2;
                        continue;
                    }
                    if chars[i] == q {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            if c == '{' {
                delta += 1;
            } else if c == '}' {
                delta -= 1;
            }
            i += 1;
        }
        delta
    }

    fn compile_client_script(&self, code: &str) -> String {
        let mut out = String::new();
        let mut brace_depth = 0i32;
        let mut fn_scopes: Vec<(i32, HashSet<String>, bool, bool)> = Vec::new();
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
                    if self.component.props.iter().any(|p| p.name == prop_name) {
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
                        if self.component.states.iter().any(|s| s.name == lhs) {
                            let is_fn_expr = decl_body[eq_idx + 1..].trim_start().starts_with("function")
                                || decl_body[eq_idx + 1..].contains("=>");
                            if !is_fn_expr && Self::count_braces_outside_quotes(trimmed) == 0 {
                                continue;
                            }
                        }
                    }
                }
            }

            // Detect function entry (`function f(a)`, `const f = (a) => {`, or lifecycle callbacks)
            let fn_entry: Option<(HashSet<String>, bool)> = if let Some(after_kw) = trimmed
                .strip_prefix("async function ")
                .or_else(|| trimmed.strip_prefix("function "))
            {
                if let (Some(lp), Some(rp)) = (after_kw.find('('), after_kw.find(')')) {
                    Some((
                        after_kw[lp + 1..rp]
                            .split(',')
                            .map(|p| p.split('=').next().unwrap_or("").trim().to_string())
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
                            .map(|p| p.split('=').next().unwrap_or("").trim().to_string())
                            .filter(|p| !p.is_empty())
                            .collect(),
                        true,
                    ))
                } else {
                    Some((HashSet::new(), true))
                }
            } else if (trimmed.starts_with("onMount(")
                || trimmed.starts_with("onDestroy(")
                || trimmed.starts_with("$effect("))
                && Self::count_braces_outside_quotes(trimmed) > 0
            {
                Some((HashSet::new(), false))
            } else {
                None
            };

            if let Some((params, auto_update)) = fn_entry {
                let next_depth = brace_depth + Self::count_braces_outside_quotes(raw_line);
                if next_depth > brace_depth {
                    fn_scopes.push((brace_depth, params, false, auto_update));
                    out.push_str(&self.format_expr(raw_line));
                    out.push('\n');
                    brace_depth = next_depth;
                    continue;
                }
            }

            let mut active_locals = HashSet::new();
            for (_, params, _, _) in &fn_scopes {
                active_locals.extend(params.iter().cloned());
            }

            // Track local declarations inside function bodies cleanly
            if brace_depth > 0 {
                if let Some(decl) = trimmed
                    .strip_prefix("let ")
                    .or_else(|| trimmed.strip_prefix("const "))
                    .or_else(|| trimmed.strip_prefix("var "))
                {
                    let name: String = decl
                        .trim()
                        .chars()
                        .take_while(|c| c.is_alphanumeric() || *c == '_')
                        .collect();
                    if !name.is_empty() {
                        if let Some((_, params, _, _)) = fn_scopes.last_mut() {
                            params.insert(name);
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

            let rewritten = self.format_expr_with_locals(raw_line, &active_locals);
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

        out.trim().to_string()
    }

    pub fn minify_output(out: CodegenOutput) -> CodegenOutput {
        CodegenOutput {
            html: Self::minify_html_and_css(&out.html),
            js: Self::minify_js(&out.js),
            source_map: out.source_map,
        }
    }

    fn minify_html_and_css(html: &str) -> String {
        html.lines()
            .map(|l| l.trim())
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn minify_js(js: &str) -> String {
        let mut lines = Vec::new();
        for raw_line in js.lines() {
            let trimmed = raw_line.trim();
            if trimmed.is_empty()
                || (trimmed.starts_with("//") && !trimmed.starts_with("//# sourceMappingURL="))
            {
                continue;
            }
            lines.push(trimmed);
        }
        lines.join("\n")
    }
    pub fn extract_python_function_names(code: &str) -> Vec<String> {
        let mut names = Vec::new();
        for raw_line in code.lines() {
            let line = raw_line.trim();
            let rest = if let Some(stripped) = line.strip_prefix("def ") {
                Some(stripped)
            } else if let Some(stripped) = line.strip_prefix("async def ") {
                Some(stripped)
            } else {
                None
            };
            if let Some(r) = rest {
                if let Some(paren_idx) = r.find('(') {
                    let fn_name = r[..paren_idx].trim();
                    if !fn_name.is_empty() {
                        names.push(fn_name.to_string());
                    }
                }
            }
        }
        names
    }

    pub fn extract_rust_function_names(code: &str) -> Vec<String> {
        let mut names = Vec::new();
        for raw_line in code.lines() {
            let line = raw_line.trim();
            if line.contains("extern \"C\" fn ") || line.contains("extern fn ") {
                if let Some(fn_idx) = line.find("fn ") {
                    let after_fn = &line[fn_idx + 3..];
                    if let Some(paren_idx) = after_fn.find('(') {
                        let fn_name = after_fn[..paren_idx].trim();
                        if !fn_name.is_empty() {
                            names.push(fn_name.to_string());
                        }
                    }
                }
            }
        }
        names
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
        let mut combined_css = String::new();
        if let Some(base) = tailwind_base {
            if !base.trim().is_empty() {
                combined_css.push_str(base.trim());
                combined_css.push('\n');
            }
        }
        if !custom_styles.trim().is_empty() {
            combined_css.push_str(custom_styles.trim());
            combined_css.push('\n');
        }
        if let Some(utils) = tailwind_utilities {
            if !utils.trim().is_empty() {
                combined_css.push_str(utils.trim());
                combined_css.push('\n');
            }
        }

        let style_block = if !combined_css.trim().is_empty() {
            format!("  <style>\n{}\n  </style>\n", combined_css.trim_end())
        } else {
            String::new()
        };

        format!(
            r#"<!DOCTYPE html>
<html lang="en">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>{} - Zvelte</title>
{}</head>
<body>
  <div id="app"></div>
  <script src="app.js"></script>
</body>
</html>
"#,
            Self::escape_html(self.project_name), style_block
        )
    }

    pub fn generate_js(&mut self) -> String {
        self.line_mappings.clear();
        let mut sb = String::new();

        self.push_js(
            &mut sb,
            r#"(function() {
  "use strict";

  // Zvelte Reactive Runtime (Fine-Grained DOM Updates)
  const __slots = null;
  const __cleanups = [];
  function __on_scope_cleanup(fn) {
    __cleanups.push({ fn: fn, scope: __curr_scope });
  }
  const state = {
"#,
            None,
        );

        // Emit state initializers + `$:` derived slots
        for state in &self.component.states {
            self.push_js(
                &mut sb,
                &format!("    {}: {},\n", state.name, state.initial_value),
                Some(state.line),
            );
        }
        for prop in &self.component.props {
            if !self.component.states.iter().any(|s| s.name == prop.name) {
                let def = prop.default_value.as_deref().unwrap_or("undefined");
                self.push_js(
                    &mut sb,
                    &format!("    {}: {},\n", prop.name, def),
                    Some(prop.line),
                );
            }
        }
        for der in &self.component.derived {
            if !self.component.states.iter().any(|s| s.name == der.name) {
                self.push_js(&mut sb, &format!("    {}: null,\n", der.name), Some(der.line));
            }
        }

        self.push_js(&mut sb, "  };\n\n  function __recompute_derived() {\n", None);
        for der in &self.component.derived {
            let formatted = self.format_expr(&der.expression);
            self.push_js(
                &mut sb,
                &format!("    state.{} = {};\n", der.name, formatted),
                Some(der.line),
            );
        }
        self.push_js(
            &mut sb,
            r##"  }
  __recompute_derived();

  let subscribers = [];
  let __curr_scope = "root";
  let __scope_seq = 0;
  let __updating = false;
  function subscribe(fn) {
    subscribers.push({ fn: fn, scope: __curr_scope });
  }
  function __clear_scope(prefix) {
    for (let i = __cleanups.length - 1; i >= 0; i--) {
      if (__cleanups[i].scope === prefix || __cleanups[i].scope.startsWith(prefix + "/")) {
        try { __cleanups[i].fn(); } catch (_) {}
        __cleanups.splice(i, 1);
      }
    }
    subscribers = subscribers.filter(function(s) {
      return s.scope !== prefix && !s.scope.startsWith(prefix + "/");
    });
  }
  function update() {
    if (__updating) return;
    __updating = true;
    __recompute_derived();
    try {
      const snapshot = subscribers.slice();
      for (let i = 0; i < snapshot.length; i++) {
        snapshot[i].fn();
      }
    } finally {
      __updating = false;
    }
  }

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
  let __root_mounted = false;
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

"##,
            None,
        );

        // Inject compiled WebAssembly runtime bridge if `<script context="wasm">` is present
        if !self.extra_wasm_bridge.trim().is_empty() {
            self.push_js(&mut sb, &self.extra_wasm_bridge.clone(), None);
        }

        // Check for server/native RPC scripts across root + imported components
        let mut py_rpc_names: Vec<String> = Vec::new();
        let mut rs_rpc_names: Vec<String> = Vec::new();
        for script in &self.component.scripts {
            if script.lang == ScriptLang::Python && script.context == ScriptContext::Server {
                py_rpc_names.extend(Self::extract_python_function_names(&script.code));
            } else if script.lang == ScriptLang::Rust && script.context == ScriptContext::Native {
                rs_rpc_names.extend(Self::extract_rust_function_names(&script.code));
            }
        }
        for code in &self.extra_rpc_python {
            for fn_name in Self::extract_python_function_names(code) {
                if !py_rpc_names.contains(&fn_name) {
                    py_rpc_names.push(fn_name);
                }
            }
        }
        for code in &self.extra_rpc_rust {
            for fn_name in Self::extract_rust_function_names(code) {
                if !rs_rpc_names.contains(&fn_name) {
                    rs_rpc_names.push(fn_name);
                }
            }
        }

        if !py_rpc_names.is_empty() || !rs_rpc_names.is_empty() {
            let has_py = !py_rpc_names.is_empty();
            self.push_js(
                &mut sb,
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

"#,
                None,
            );

            for fn_name in &py_rpc_names {
                self.push_js(
                    &mut sb,
                    &format!(
                        r#"  async function {}(...args) {{
    return await __zvelte_rpc("{}", args);
  }}
  async function {}_stream(...args) {{
    const cb = typeof args[args.length - 1] === "function" ? args.pop() : null;
    return await __zvelte_rpc_stream("{}", args, cb);
  }}
  window.{} = {};
  window.{}_stream = {}_stream;

"#,
                        fn_name, fn_name, fn_name, fn_name, fn_name, fn_name, fn_name, fn_name
                    ),
                    None,
                );
            }
            if has_py {
                // Native Rust FFI wrappers (already emitted cleanly below)
            }
            for fn_name in rs_rpc_names {
                self.push_js(
                    &mut sb,
                    &format!(
                        r#"  async function {}(...args) {{
    return await __zvelte_rpc("{}", args);
  }}
  window.{} = {};

"#,
                        fn_name, fn_name, fn_name, fn_name
                    ),
                    None,
                );
            }
        }

        // Inject user client-side JavaScript scripts (compiled with Svelte-style reactivity)
        for script in &self.component.scripts {
            if script.lang == ScriptLang::Js && script.context == ScriptContext::Client {
                let compiled_client = self.compile_client_script(&script.code);
                if !compiled_client.is_empty() {
                    self.push_js(&mut sb, "\n  // User Client Script\n", Some(script.line));
                    for (offset, cline) in compiled_client.lines().enumerate() {
                        self.push_js(
                            &mut sb,
                            &format!("  {}\n", cline),
                            Some(script.line + offset),
                        );
                    }
                }
            }
        }

        // Emit statement-level `$: { ... }` / `$: stmt;` reactive effects
        for eff in &self.component.effects {
            let formatted = self.compile_client_effect_block(&eff.code);
            self.push_js(
                &mut sb,
                &format!("  $effect(function() {{\n{}\n  }});\n", formatted),
                Some(eff.line),
            );
        }

        self.push_js(
            &mut sb,
            r#"  document.addEventListener("DOMContentLoaded", function() {
    const root = document.getElementById("app");
    if (!root) return;

    function __setNodeText(node, val) {
      if (val && typeof val.then === "function") {
        val.then(res => { node.data = res != null ? res : ""; });
      } else {
        node.data = val != null ? val : "";
      }
    }

"#,
            None,
        );

        let root_nodes = self.component.root_nodes.clone();
        for node in &root_nodes {
            let node_var = self.emit_node(&mut sb, node);
            self.push_js(
                &mut sb,
                &format!("    root.appendChild({});\n", node_var),
                Some(node.line),
            );
        }

        self.push_js(
            &mut sb,
            "    __flush_post_mounts();\n    update();\n  });\n})();\n",
            None,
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
        compiled
            .lines()
            .map(|l| format!("    {}", l))
            .collect::<Vec<_>>()
            .join("\n")
    }

    fn is_url_attr(name: &str) -> bool {
        matches!(
            name.to_ascii_lowercase().as_str(),
            "href" | "src" | "action" | "formaction"
        )
    }

    fn sanitize_url_literal(val: &str) -> String {
        let compact: String = val
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_control())
            .collect::<String>()
            .to_ascii_lowercase();
        if compact.starts_with("javascript:")
            || compact.starts_with("vbscript:")
            || compact.starts_with("data:text/html")
        {
            "#blocked".to_string()
        } else {
            val.to_string()
        }
    }

    fn emit_node(&mut self, sb: &mut String, node: &Node) -> String {
        match node.node_type {
            NodeType::Element => {
                if let Some(&comp_id) = self.component_map.get(&node.tag) {
                    return self.emit_component_instance(sb, node, comp_id);
                }
                let el_var = self.next_var("el");
                self.push_js(
                    sb,
                    &format!("    const {} = document.createElement(\"{}\");\n", el_var, node.tag),
                    Some(node.line),
                );
                if let Some(ref sa) = self.scope_attr.clone() {
                    self.push_js(
                        sb,
                        &format!("    {}.setAttribute(\"{}\", \"\");\n", el_var, sa),
                        Some(node.line),
                    );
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

                    if attr.value.starts_with('{') && attr.value.ends_with('}') && attr.value.len() >= 2 {
                        let expr = &attr.value[1..attr.value.len() - 1];
                        let normalized_expr = if expand_attr {
                            crate::compiler::unocss::expand_variant_groups_in_expr(expr)
                        } else {
                            expr.to_string()
                        };
                        let formatted = self.format_expr(&normalized_expr);
                        let emitted_val = if is_url {
                            format!("__safeUrl({})", formatted)
                        } else {
                            formatted
                        };
                        self.push_js(
                            sb,
                            &format!(
                                "    {}.setAttribute(\"{}\", {});\n",
                                el_var, attr_name_esc, emitted_val
                            ),
                            Some(node.line),
                        );
                        self.push_js(
                            sb,
                            &format!(
                                "    subscribe(() => {{ {}.setAttribute(\"{}\", {}); }});\n",
                                el_var, attr_name_esc, emitted_val
                            ),
                            Some(node.line),
                        );
                    } else {
                        let raw_val = if expand_attr && !attr.value.is_empty() {
                            crate::compiler::unocss::expand_variant_groups(&attr.value)
                        } else {
                            attr.value.clone()
                        };
                        let val = if is_url {
                            Self::sanitize_url_literal(&raw_val)
                        } else {
                            raw_val
                        };
                        self.push_js(
                            sb,
                            &format!(
                                "    {}.setAttribute(\"{}\", \"{}\");\n",
                                el_var,
                                attr_name_esc,
                                Self::escape_js_string(&val)
                            ),
                            Some(node.line),
                        );
                    }
                }

                // Two-way bindings (bind:value / bind:checked)
                for binding in &node.bindings {
                    let var_name = &binding.variable;
                    let is_state = !self.local_vars.iter().any(|v| v == var_name)
                        && (self.component.states.iter().any(|s| s.name == *var_name)
                            || self.component.props.iter().any(|p| p.name == *var_name));
                    let target_expr = if is_state {
                        format!("state.{}", var_name)
                    } else {
                        var_name.clone()
                    };

                    if binding.property == "value" {
                        self.push_js(
                            sb,
                            &format!("    {}.value = {};\n", el_var, target_expr),
                            Some(binding.line),
                        );
                        self.push_js(
                            sb,
                            &format!(
                                "    subscribe(() => {{ if ({}.value !== {}) {}.value = {} != null ? {} : \"\"; }});\n",
                                el_var, target_expr, el_var, target_expr, target_expr
                            ),
                            Some(binding.line),
                        );
                        self.push_js(
                            sb,
                            &format!(
                                "    {}.addEventListener(\"input\", function(e) {{ {} = e.target.value; update(); }});\n",
                                el_var, target_expr
                            ),
                            Some(binding.line),
                        );
                    } else if binding.property == "checked" {
                        self.push_js(
                            sb,
                            &format!("    {}.checked = Boolean({});\n", el_var, target_expr),
                            Some(binding.line),
                        );
                        self.push_js(
                            sb,
                            &format!(
                                "    subscribe(() => {{ {}.checked = Boolean({}); }});\n",
                                el_var, target_expr
                            ),
                            Some(binding.line),
                        );
                        self.push_js(
                            sb,
                            &format!(
                                "    {}.addEventListener(\"change\", function(e) {{ {} = e.target.checked; update(); }});\n",
                                el_var, target_expr
                            ),
                            Some(binding.line),
                        );
                    }
                }

                // Collect RPC & client JS functions once per element for smart handler wrapping
                let mut rpc_funcs = HashSet::new();
                let mut client_funcs = std::collections::HashMap::new();
                for script in &self.component.scripts {
                    if script.lang == ScriptLang::Python && script.context == ScriptContext::Server {
                        for n in Self::extract_python_function_names(&script.code) {
                            rpc_funcs.insert(format!("{}_stream", n));
                            rpc_funcs.insert(n);
                        }
                    } else if script.lang == ScriptLang::Rust && script.context == ScriptContext::Native {
                        rpc_funcs.extend(Self::extract_rust_function_names(&script.code));
                    } else if script.lang == ScriptLang::Js && script.context == ScriptContext::Client {
                        for (name, pass_event) in Self::extract_js_functions(&script.code) {
                            client_funcs.insert(name, pass_event);
                        }
                    }
                }
                for code in &self.extra_rpc_python {
                    for n in Self::extract_python_function_names(code) {
                        rpc_funcs.insert(format!("{}_stream", n));
                        rpc_funcs.insert(n);
                    }
                }
                for code in &self.extra_rpc_rust {
                    rpc_funcs.extend(Self::extract_rust_function_names(code));
                }

                // Events (click / on:click / onclick / modifiers / arrow callbacks / awaited RPC)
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

                    let formatted_base = if rpc_funcs.contains(raw_trim) {
                        format!("await {}()", raw_trim)
                    } else if let Some(&pass_event) = client_funcs.get(raw_trim) {
                        if pass_event {
                            format!("{}(event)", raw_trim)
                        } else {
                            format!("{}()", raw_trim)
                        }
                    } else {
                        let f = self.format_expr(&event.expression);
                        let is_arrow = raw_trim.starts_with('(') && raw_trim.contains("=>")
                            || raw_trim.split_whitespace().next().is_some_and(|w| raw_trim[w.len()..].trim_start().starts_with("=>"));
                        if is_arrow {
                            let (awaited_arrow, _) = Self::rewrite_rpc_calls_with_await(&f, &rpc_funcs);
                            if awaited_arrow.contains("await ") && !awaited_arrow.trim_start().starts_with("async ") {
                                format!("await (async {})(event)", awaited_arrow)
                            } else if awaited_arrow.contains("await ") {
                                format!("await ({})(event)", awaited_arrow)
                            } else {
                                format!("({})(event)", awaited_arrow)
                            }
                        } else {
                            let (awaited_stmt, _) = Self::rewrite_rpc_calls_with_await(&f, &rpc_funcs);
                            awaited_stmt
                        }
                    };

                    let needs_async = formatted_base.contains("await ");
                    let async_kw = if needs_async { "async " } else { "" };
                    let opts_arg = if is_once { ", { once: true }" } else { "" };
                    self.push_js(
                        sb,
                        &format!(
                            "    {}.addEventListener(\"{}\", {}function(event) {{ {}{}; update(); }}{});\n",
                            el_var, event.event_name, async_kw, mod_prefix, formatted_base, opts_arg
                        ),
                        Some(event.line),
                    );
                }

                // Children
                for child in &node.children {
                    let child_var = self.emit_node(sb, child);
                    self.push_js(
                        sb,
                        &format!("    {}.appendChild({});\n", el_var, child_var),
                        Some(child.line),
                    );
                }

                // Actions (`use:action={param}`)
                for act in &node.actions {
                    let act_var = self.next_var("__act");
                    let param_expr = act
                        .param
                        .as_deref()
                        .map(|p| self.format_expr(p))
                        .unwrap_or_else(|| "undefined".to_string());
                    self.push_js(
                        sb,
                        &format!(
                            "    const {} = typeof {} === \"function\" ? {}({}, {}) : null;\n",
                            act_var, act.name, act.name, el_var, param_expr
                        ),
                        Some(act.line),
                    );
                    if act.param.is_some() {
                        self.push_js(
                            sb,
                            &format!(
                                "    subscribe(function() {{ if ({} && typeof {}.update === \"function\") {}.update({}); }});\n",
                                act_var, act_var, act_var, param_expr
                            ),
                            Some(act.line),
                        );
                    }
                    self.push_js(
                        sb,
                        &format!(
                            "    __on_scope_cleanup(function() {{ if ({} && typeof {}.destroy === \"function\") {}.destroy(); }});\n",
                            act_var, act_var, act_var
                        ),
                        Some(act.line),
                    );
                }

                // Transitions (`transition:fade`, `in:fly`, `out:scale`)
                for tr in &node.transitions {
                    let opts_expr = tr
                        .params
                        .as_deref()
                        .map(|p| self.format_expr(p))
                        .unwrap_or_else(|| "null".to_string());
                    let k_esc = Self::escape_js_string(&tr.kind);
                    let d_esc = Self::escape_js_string(&tr.direction);
                    self.push_js(
                        sb,
                        &format!(
                            "    {}.setAttribute(\"data-zvelte-transition\", \"{}\");\n",
                            el_var, k_esc
                        ),
                        Some(tr.line),
                    );
                    if tr.direction != "out" {
                        self.push_js(
                            sb,
                            &format!(
                                "    __zvelte_transition({}, \"{}\", \"in\", {});\n",
                                el_var, k_esc, opts_expr
                            ),
                            Some(tr.line),
                        );
                    }
                    if tr.direction == "out" || tr.direction == "both" {
                        self.push_js(
                            sb,
                            &format!(
                                "    __on_scope_cleanup(function() {{ __zvelte_transition({}, \"{}\", \"{}\", {}); }});\n",
                                el_var, k_esc, d_esc, opts_expr
                            ),
                            Some(tr.line),
                        );
                    }
                }

                el_var
            }
            NodeType::Text => {
                let txt_var = self.next_var("txt");
                let escaped = Self::escape_js_string(&node.content);
                self.push_js(
                    sb,
                    &format!(
                        "    const {} = document.createTextNode(\"{}\");\n",
                        txt_var, escaped
                    ),
                    Some(node.line),
                );
                txt_var
            }
            NodeType::DynamicText => {
                let dyn_var = self.next_var("txt_dyn");
                self.push_js(
                    sb,
                    &format!(
                        "    const {} = document.createTextNode(\"\");\n",
                        dyn_var
                    ),
                    Some(node.line),
                );
                let formatted = self.format_expr(&node.content);
                self.push_js(
                    sb,
                    &format!("    __setNodeText({}, {});\n", dyn_var, formatted),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!(
                        "    subscribe(() => {{ __setNodeText({}, {}); }});\n",
                        dyn_var, formatted
                    ),
                    Some(node.line),
                );
                dyn_var
            }
            NodeType::IfBlock => {
                let if_container = self.next_var("if_cont");
                let scope_var = self.next_var("__scope");
                self.push_js(
                    sb,
                    &format!(
                        "    const {} = document.createElement(\"span\");\n",
                        if_container
                    ),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!(
                        "    {}.style.display = \"contents\";\n",
                        if_container
                    ),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!(
                        "    const {} = __curr_scope + \"/if_\" + (++__scope_seq);\n",
                        scope_var
                    ),
                    Some(node.line),
                );

                let cond_expr = node.condition.as_deref().unwrap_or("true");
                let formatted_cond = self.format_expr(cond_expr);

                let render_fn = self.next_var("__render_if");
                let prev_scope = self.next_var("__prev_scope");
                self.push_js(sb, &format!("    function {}() {{\n", render_fn), Some(node.line));
                self.push_js(sb, &format!("      __clear_scope({});\n", scope_var), Some(node.line));
                self.push_js(sb, &format!("      const {} = __curr_scope;\n", prev_scope), Some(node.line));
                self.push_js(sb, &format!("      __curr_scope = {};\n", scope_var), Some(node.line));
                self.push_js(sb, "      try {\n", Some(node.line));
                self.push_js(sb, &format!("      {}.innerHTML = \"\";\n", if_container), Some(node.line));
                self.push_js(sb, &format!("      if ({}) {{\n", formatted_cond), Some(node.line));

                for child in &node.consequent {
                    let child_var = self.emit_node(sb, child);
                    self.push_js(
                        sb,
                        &format!("        {}.appendChild({});\n", if_container, child_var),
                        Some(child.line),
                    );
                }

                if !node.alternate.is_empty() {
                    self.push_js(sb, "      } else {\n", Some(node.line));
                    for child in &node.alternate {
                        let child_var = self.emit_node(sb, child);
                        self.push_js(
                            sb,
                            &format!("        {}.appendChild({});\n", if_container, child_var),
                            Some(child.line),
                        );
                    }
                }
                self.push_js(sb, "      }\n", Some(node.line));
                self.push_js(sb, &format!("      }} finally {{ __curr_scope = {}; }}\n", prev_scope), Some(node.line));
                self.push_js(sb, "    }\n", Some(node.line));

                self.push_js(sb, &format!("    {}();\n", render_fn), Some(node.line));
                self.push_js(sb, &format!("    subscribe({});\n", render_fn), Some(node.line));

                if_container
            }
            NodeType::EachBlock => {
                let each_container = self.next_var("each_cont");
                let scope_var = self.next_var("__scope");
                self.push_js(
                    sb,
                    &format!(
                        "    const {} = document.createElement(\"span\");\n",
                        each_container
                    ),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!(
                        "    {}.style.display = \"contents\";\n",
                        each_container
                    ),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!(
                        "    const {} = __curr_scope + \"/each_\" + (++__scope_seq);\n",
                        scope_var
                    ),
                    Some(node.line),
                );

                let col_expr = node.collection.as_deref().unwrap_or("[]");
                let formatted_col = self.format_expr(col_expr);
                let item_name = node.item_name.as_deref().unwrap_or("item");
                let index_name = node.index_name.as_deref();

                let render_fn = self.next_var("__render_each");
                let prev_scope = self.next_var("__prev_scope");
                self.push_js(sb, &format!("    function {}() {{\n", render_fn), Some(node.line));
                self.push_js(sb, &format!("      __clear_scope({});\n", scope_var), Some(node.line));
                self.push_js(sb, &format!("      const {} = __curr_scope;\n", prev_scope), Some(node.line));
                self.push_js(sb, &format!("      __curr_scope = {};\n", scope_var), Some(node.line));
                self.push_js(sb, "      try {\n", Some(node.line));
                self.push_js(sb, &format!("      {}.innerHTML = \"\";\n", each_container), Some(node.line));
                self.push_js(
                    sb,
                    &format!(
                        "      const __list = {} || [];\n",
                        formatted_col
                    ),
                    Some(node.line),
                );
                self.push_js(sb, "      for (let __idx = 0; __idx < __list.length; __idx++) {\n", Some(node.line));
                self.push_js(sb, &format!("        const {} = __list[__idx];\n", item_name), Some(node.line));
                if let Some(idx_name) = index_name {
                    self.push_js(sb, &format!("        const {} = __idx;\n", idx_name), Some(node.line));
                }

                self.local_vars.push(item_name.to_string());
                if let Some(idx_name) = index_name {
                    self.local_vars.push(idx_name.to_string());
                }
                for child in &node.children {
                    let child_var = self.emit_node(sb, child);
                    self.push_js(
                        sb,
                        &format!("        {}.appendChild({});\n", each_container, child_var),
                        Some(child.line),
                    );
                }
                if index_name.is_some() {
                    self.local_vars.pop();
                }
                self.local_vars.pop();
                self.push_js(sb, "      }\n", Some(node.line));
                self.push_js(sb, &format!("      }} finally {{ __curr_scope = {}; }}\n", prev_scope), Some(node.line));
                self.push_js(sb, "    }\n", Some(node.line));

                self.push_js(sb, &format!("    {}();\n", render_fn), Some(node.line));
                self.push_js(sb, &format!("    subscribe({});\n", render_fn), Some(node.line));

                each_container
            }
            NodeType::Slot => {
                let slot_var = self.next_var("slot_cont");
                let sname = if node.content.is_empty() {
                    "default"
                } else {
                    &node.content
                };
                self.push_js(
                    sb,
                    &format!("    const {} = document.createElement(\"span\");\n", slot_var),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!("    {}.style.display = \"contents\";\n", slot_var),
                    Some(node.line),
                );
                let s_esc = Self::escape_js_string(sname);
                self.push_js(
                    sb,
                    &format!("    if (__slots && __slots[\"{}\"]) {{\n", s_esc),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!("      __slots[\"{}\"]({});\n", s_esc, slot_var),
                    Some(node.line),
                );
                if !node.children.is_empty() {
                    self.push_js(sb, "    } else {\n", Some(node.line));
                    for child in &node.children {
                        let child_var = self.emit_node(sb, child);
                        self.push_js(
                            sb,
                            &format!("      {}.appendChild({});\n", slot_var, child_var),
                            Some(child.line),
                        );
                    }
                }
                self.push_js(sb, "    }\n", Some(node.line));
                slot_var
            }
            NodeType::RawHtml => {
                let html_cont = self.next_var("html_cont");
                let formatted = self.format_expr(&node.content);
                self.push_js(
                    sb,
                    &format!("    const {} = document.createElement(\"span\");\n", html_cont),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!("    {}.style.display = \"contents\";\n", html_cont),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!("    {}.innerHTML = __sanitizeHtml({});\n", html_cont, formatted),
                    Some(node.line),
                );
                self.push_js(
                    sb,
                    &format!(
                        "    subscribe(() => {{ {}.innerHTML = __sanitizeHtml({}); }});\n",
                        html_cont, formatted
                    ),
                    Some(node.line),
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

                self.push_js(sb, &format!("    const {} = document.createElement(\"span\");\n", await_cont), Some(node.line));
                self.push_js(sb, &format!("    {}.style.display = \"contents\";\n", await_cont), Some(node.line));
                self.push_js(sb, &format!("    const {} = __curr_scope + \"/await_\" + (++__scope_seq);\n", scope_var), Some(node.line));
                self.push_js(sb, &format!("    let {} = 0;\n", tok_var), Some(node.line));
                self.push_js(sb, &format!("    let {} = false;\n", has_var), Some(node.line));
                self.push_js(sb, &format!("    let {} = undefined;\n", last_var), Some(node.line));

                let await_expr = node.await_expr.as_deref().unwrap_or("Promise.resolve(undefined)");
                let formatted_prom = self.format_expr(await_expr);
                let val_ident = node.then_binding.as_deref().unwrap_or("__await_val");
                let err_ident = node.catch_binding.as_deref().unwrap_or("__await_err");

                self.push_js(sb, &format!("    function {}_render_then(__resolved_val) {{\n", check_fn), Some(node.line));
                self.push_js(sb, &format!("      __clear_scope({});\n", scope_var), Some(node.line));
                self.push_js(sb, &format!("      const {} = __curr_scope;\n", prev_scope), Some(node.line));
                self.push_js(sb, &format!("      __curr_scope = {};\n", scope_var), Some(node.line));
                self.push_js(sb, "      try {\n", Some(node.line));
                self.push_js(sb, &format!("        {}.innerHTML = \"\";\n", await_cont), Some(node.line));
                self.push_js(sb, &format!("        const {} = __resolved_val;\n", val_ident), Some(node.line));
                self.local_vars.push(val_ident.to_string());
                for child in &node.consequent {
                    let cv = self.emit_node(sb, child);
                    self.push_js(sb, &format!("        {}.appendChild({});\n", await_cont, cv), Some(child.line));
                }
                self.local_vars.pop();
                self.push_js(sb, &format!("      }} finally {{ __curr_scope = {}; }}\n", prev_scope), Some(node.line));
                self.push_js(sb, "    }\n", Some(node.line));

                self.push_js(sb, &format!("    function {}_render_catch(__rejected_err) {{\n", check_fn), Some(node.line));
                self.push_js(sb, &format!("      __clear_scope({});\n", scope_var), Some(node.line));
                self.push_js(sb, &format!("      const {} = __curr_scope;\n", prev_scope), Some(node.line));
                self.push_js(sb, &format!("      __curr_scope = {};\n", scope_var), Some(node.line));
                self.push_js(sb, "      try {\n", Some(node.line));
                self.push_js(sb, &format!("        {}.innerHTML = \"\";\n", await_cont), Some(node.line));
                self.push_js(sb, &format!("        const {} = __rejected_err;\n", err_ident), Some(node.line));
                self.local_vars.push(err_ident.to_string());
                for child in &node.alternate {
                    let cv = self.emit_node(sb, child);
                    self.push_js(sb, &format!("        {}.appendChild({});\n", await_cont, cv), Some(child.line));
                }
                self.local_vars.pop();
                self.push_js(sb, &format!("      }} finally {{ __curr_scope = {}; }}\n", prev_scope), Some(node.line));
                self.push_js(sb, "    }\n", Some(node.line));

                self.push_js(sb, &format!("    function {}_render_pending() {{\n", check_fn), Some(node.line));
                self.push_js(sb, &format!("      __clear_scope({});\n", scope_var), Some(node.line));
                self.push_js(sb, &format!("      const {} = __curr_scope;\n", prev_scope), Some(node.line));
                self.push_js(sb, &format!("      __curr_scope = {};\n", scope_var), Some(node.line));
                self.push_js(sb, "      try {\n", Some(node.line));
                self.push_js(sb, &format!("        {}.innerHTML = \"\";\n", await_cont), Some(node.line));
                for child in &node.children {
                    let cv = self.emit_node(sb, child);
                    self.push_js(sb, &format!("        {}.appendChild({});\n", await_cont, cv), Some(child.line));
                }
                self.push_js(sb, &format!("      }} finally {{ __curr_scope = {}; }}\n", prev_scope), Some(node.line));
                self.push_js(sb, "    }\n", Some(node.line));

                self.push_js(
                    sb,
                    &format!(
                        r#"    function {0}() {{
      const __next = {1};
      if ({2} && __next === {3}) return;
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
"#,
                        check_fn, formatted_prom, has_var, last_var, tok_var
                    ),
                    Some(node.line),
                );
                await_cont
            }
        }
    }

    fn emit_component_instance(&mut self, sb: &mut String, node: &Node, comp_id: usize) -> String {
        let inst_var = self.next_var("comp");
        let props_var = self.next_var("props");
        let slots_var = self.next_var("slots");
        let binds_var = self.next_var("binds");

        // Partition children by `slot="name"` attribute into slot builders
        let mut named_slots: HashMap<String, Vec<Node>> = HashMap::new();
        for child in &node.children {
            let slot_name = child
                .attributes
                .iter()
                .find(|a| a.name == "slot")
                .map(|a| a.value.clone())
                .unwrap_or_else(|| "default".to_string());
            named_slots.entry(slot_name).or_default().push(child.clone());
        }

        self.push_js(sb, &format!("    const {} = {{\n", props_var), Some(node.line));
        let mut reactive_props: Vec<(String, String)> = Vec::new();
        for attr in &node.attributes {
            if attr.name == "slot" {
                continue;
            }
            let pname = Self::escape_js_string(&attr.name);
            if attr.value.starts_with('{') && attr.value.ends_with('}') && attr.value.len() >= 2 {
                let expr = &attr.value[1..attr.value.len() - 1];
                let formatted = self.format_expr(expr);
                self.push_js(
                    sb,
                    &format!("      \"{}\": {},\n", pname, formatted),
                    Some(node.line),
                );
                reactive_props.push((pname, formatted));
            } else if attr.value.is_empty() {
                self.push_js(sb, &format!("      \"{}\": true,\n", pname), Some(node.line));
            } else {
                let val_esc = Self::escape_js_string(&attr.value);
                self.push_js(
                    sb,
                    &format!("      \"{}\": \"{}\",\n", pname, val_esc),
                    Some(node.line),
                );
            }
        }
        self.push_js(sb, "    };\n", Some(node.line));

        self.push_js(sb, &format!("    const {} = {{\n", binds_var), Some(node.line));
        let mut bound_props: Vec<(String, String)> = Vec::new();
        for binding in &node.bindings {
            let var_name = &binding.variable;
            let is_state = !self.local_vars.iter().any(|v| v == var_name)
                && (self.component.states.iter().any(|s| s.name == *var_name)
                    || self.component.props.iter().any(|p| p.name == *var_name));
            let target_expr = if is_state {
                format!("state.{}", var_name)
            } else {
                var_name.clone()
            };
            let bprop = Self::escape_js_string(&binding.property);
            self.push_js(
                sb,
                &format!(
                    "      \"{}\": {{ get: function() {{ return {}; }}, set: function(__v) {{ if ({} !== __v) {{ {} = __v; update(); }} }} }},\n",
                    bprop, target_expr, target_expr, target_expr
                ),
                Some(binding.line),
            );
            bound_props.push((bprop, target_expr));
        }
        self.push_js(sb, "    };\n", Some(node.line));

        self.push_js(sb, &format!("    const {} = {{\n", slots_var), Some(node.line));
        let mut slot_keys: Vec<String> = named_slots.keys().cloned().collect();
        slot_keys.sort();
        for sname in slot_keys {
            let children = named_slots.get(&sname).unwrap();
            self.push_js(
                sb,
                &format!("      \"{}\": function(__slot_target) {{\n", Self::escape_js_string(&sname)),
                Some(node.line),
            );
            for c in children {
                let cvar = self.emit_node(sb, c);
                self.push_js(
                    sb,
                    &format!("        __slot_target.appendChild({});\n", cvar),
                    Some(c.line),
                );
            }
            self.push_js(sb, "      },\n", Some(node.line));
        }
        self.push_js(sb, "    };\n", Some(node.line));

        let fn_name = format!("__comp_{}", comp_id);
        self.push_js(
            sb,
            &format!("    const {} = {}({}, {}, {});\n", inst_var, fn_name, props_var, slots_var, binds_var),
            Some(node.line),
        );
        self.push_js(
            sb,
            &format!("    __on_scope_cleanup(function() {{ if ({} && {}.destroy) {}.destroy(); }});\n", inst_var, inst_var, inst_var),
            Some(node.line),
        );

        for (pname, formatted_expr) in reactive_props {
            self.push_js(
                sb,
                &format!("    subscribe(function() {{ {}.setProp(\"{}\", {}); }});\n", inst_var, pname, formatted_expr),
                Some(node.line),
            );
        }
        for (bprop, target_expr) in bound_props {
            self.push_js(
                sb,
                &format!("    subscribe(function() {{ {}.setProp(\"{}\", {}); }});\n", inst_var, bprop, target_expr),
                Some(node.line),
            );
        }

        format!("{}.el", inst_var)
    }

    fn emit_child_component_factory(&mut self, comp_id: usize, scope_attr: Option<String>, src_idx: usize) -> (String, Vec<Option<(usize, usize)>>) {
        self.src_idx = src_idx;
        self.scope_attr = scope_attr;
        self.has_slots_context = true;
        self.line_mappings.clear();
        let mut sb = String::new();

        let fn_name = format!("__comp_{}", comp_id);
        self.push_js(
            &mut sb,
            &format!(
                r#"  function {}(__init_props, __slots, __bindings) {{
    __init_props = __init_props || {{}};
    __bindings = __bindings || {{}};
    function __setNodeText(node, val) {{
      if (val && typeof val.then === "function") {{
        val.then(res => {{ node.data = res != null ? res : ""; }});
      }} else {{
        node.data = val != null ? val : "";
      }}
    }}
    const __comp_root = document.createElement("span");
    __comp_root.style.display = "contents";
    const __cleanups = [];
    const __mount_callbacks = [];
    const __destroy_callbacks = [];
    function onMount(fn) {{ __mount_callbacks.push(fn); }}
    function onDestroy(fn) {{ __destroy_callbacks.push(fn); }}
    function __on_scope_cleanup(fn) {{
      __cleanups.push({{ fn: fn, scope: __curr_scope }});
    }}
    let subscribers = [];
    let __curr_scope = "root";
    let __scope_seq = 0;
    let __updating = false;
    let __syncing_props = false;
    function $effect(fn) {{
      let __c = null;
      let __init_done = false;
      const __run = function() {{
        __init_done = true;
        if (typeof __c === "function") {{ try {{ __c(); }} catch (_) {{}} }}
        __c = fn();
      }};
      __on_scope_cleanup(function() {{
        if (typeof __c === "function") {{ try {{ __c(); }} catch (_) {{}} }}
        __c = null;
      }});
      subscribe(__run);
      if (__root_mounted) __schedule_mount(function() {{ if (!__init_done) __run(); }});
    }}
    const state = {{
"#,
                fn_name
            ),
            None,
        );

        for state in &self.component.states {
            self.push_js(
                &mut sb,
                &format!("      {}: {},\n", state.name, state.initial_value),
                Some(state.line),
            );
        }
        for prop in &self.component.props {
            let def = prop.default_value.as_deref().unwrap_or("undefined");
            self.push_js(
                &mut sb,
                &format!(
                    "      {}: (__bindings[\"{}\"] ? __bindings[\"{}\"].get() : (__init_props[\"{}\"] !== undefined ? __init_props[\"{}\"] : {})),\n",
                    prop.name, prop.name, prop.name, prop.name, prop.name, def
                ),
                Some(prop.line),
            );
        }
        for der in &self.component.derived {
            if !self.component.states.iter().any(|s| s.name == der.name)
                && !self.component.props.iter().any(|p| p.name == der.name)
            {
                self.push_js(&mut sb, &format!("      {}: null,\n", der.name), Some(der.line));
            }
        }

        self.push_js(&mut sb, "    };\n\n    function __recompute_derived() {\n", None);
        for der in &self.component.derived {
            let formatted = self.format_expr(&der.expression);
            self.push_js(
                &mut sb,
                &format!("      state.{} = {};\n", der.name, formatted),
                Some(der.line),
            );
        }
        self.push_js(
            &mut sb,
            r#"    }
    __recompute_derived();

    function subscribe(fn) {
      subscribers.push({ fn: fn, scope: __curr_scope });
    }
    function __clear_scope(prefix) {
      for (let i = __cleanups.length - 1; i >= 0; i--) {
        if (__cleanups[i].scope === prefix || __cleanups[i].scope.startsWith(prefix + "/")) {
          try { __cleanups[i].fn(); } catch (_) {}
          __cleanups.splice(i, 1);
        }
      }
      subscribers = subscribers.filter(function(s) {
        return s.scope !== prefix && !s.scope.startsWith(prefix + "/");
      });
    }
    function update() {
      if (__updating) return;
      __updating = true;
      __recompute_derived();
      try {
        if (!__syncing_props) {
          for (const __bk of Object.keys(__bindings)) {
            if (Object.prototype.hasOwnProperty.call(state, __bk)) {
              __bindings[__bk].set(state[__bk]);
            }
          }
        }
        const snapshot = subscribers.slice();
        for (let i = 0; i < snapshot.length; i++) {
          snapshot[i].fn();
        }
      } finally {
        __updating = false;
      }
    }

"#,
            None,
        );

        for script in &self.component.scripts {
            if script.lang == ScriptLang::Js && script.context == ScriptContext::Client {
                let compiled_client = self.compile_client_script(&script.code);
                if !compiled_client.is_empty() {
                    self.push_js(&mut sb, "    // Component Client Script\n", Some(script.line));
                    for (offset, cline) in compiled_client.lines().enumerate() {
                        self.push_js(&mut sb, &format!("    {}\n", cline), Some(script.line + offset));
                    }
                }
            }
        }

        for eff in &self.component.effects {
            let formatted = self.compile_client_effect_block(&eff.code);
            self.push_js(
                &mut sb,
                &format!("    $effect(function() {{\n{}\n    }});\n", formatted),
                Some(eff.line),
            );
        }

        let root_nodes = self.component.root_nodes.clone();
        for node in &root_nodes {
            let node_var = self.emit_node(&mut sb, node);
            self.push_js(
                &mut sb,
                &format!("    __comp_root.appendChild({});\n", node_var),
                Some(node.line),
            );
        }

        self.push_js(
            &mut sb,
            r#"    __schedule_mount(function() {
      let __ran = false;
      while (__mount_callbacks.length > 0) {
        __ran = true;
        const mf = __mount_callbacks.shift();
        const cleanup = mf();
        if (typeof cleanup === "function") __destroy_callbacks.push(cleanup);
      }
      if (__ran) update();
    });
    return {
      el: __comp_root,
      setProp: function(k, v) {
        if (state[k] === v) return;
        __syncing_props = true;
        try {
          state[k] = v;
          update();
        } finally {
          __syncing_props = false;
        }
      },
      destroy: function() {
        while (__destroy_callbacks.length > 0) {
          const df = __destroy_callbacks.pop();
          try { df(); } catch (_) {}
        }
        __clear_scope("root");
        subscribers = [];
      }
    };
  }

"#,
            None,
        );

        let mappings = std::mem::take(&mut self.line_mappings);
        (sb, mappings)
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
        let expand_groups = unocss_cfg.enabled && unocss_cfg.mode != "off" && unocss_cfg.variant_group;
        let root_loaded = &graph.components[0];

        // Collect all Python/Rust server scripts across the graph so every component shares RPC knowledge
        let mut all_py = Vec::new();
        let mut all_rs = Vec::new();
        for comp_entry in &graph.components {
            for s in &comp_entry.component.scripts {
                if s.lang == ScriptLang::Python && s.context == ScriptContext::Server {
                    all_py.push(s.code.clone());
                } else if s.lang == ScriptLang::Rust && s.context == ScriptContext::Native {
                    all_rs.push(s.code.clone());
                }
            }
        }

        let mut root_gen = JsCodegen::new(&root_loaded.component, project_name);
        root_gen.expand_variant_groups = expand_groups;
        root_gen.component_map = root_loaded.child_imports.clone();
        root_gen.extra_rpc_python = all_py.clone();
        root_gen.extra_rpc_rust = all_rs.clone();
        root_gen.extra_wasm_bridge = wasm_bridge_js.to_string();
        if !root_loaded.component.styles.trim().is_empty() {
            root_gen.scope_attr = Some(root_loaded.scope_attr.clone());
        }

        let html = root_gen.generate_html_with_css(
            Some(&styles.base_css),
            &styles.processed_custom_style,
            Some(&styles.utilities_css),
        );

        let mut full_js = root_gen.generate_js();
        let mut full_mappings = std::mem::take(&mut root_gen.line_mappings);

        // Emit factories for all imported components (1..N) inside the IIFE before closing `})();`
        if graph.components.len() > 1 {
            let closing_marker = "})();\n";
            if let Some(pos) = full_js.rfind(closing_marker) {
                let mut factories_js = String::new();
                let mut factories_map: Vec<Option<(usize, usize)>> = Vec::new();
                let removed_tail_lines = full_js[pos..].matches('\n').count();
                full_js.truncate(pos);
                for _ in 0..removed_tail_lines {
                    full_mappings.pop();
                }

                for (idx, child) in graph.components.iter().enumerate().skip(1) {
                    let mut child_gen = JsCodegen::new(&child.component, project_name);
                    child_gen.expand_variant_groups = expand_groups;
                    child_gen.component_map = child.child_imports.clone();
                    child_gen.extra_rpc_python = all_py.clone();
                    child_gen.extra_rpc_rust = all_rs.clone();
                    let child_scope = if !child.component.styles.trim().is_empty() {
                        Some(child.scope_attr.clone())
                    } else {
                        None
                    };
                    let (cjs, cmap) = child_gen.emit_child_component_factory(
                        idx,
                        child_scope,
                        idx,
                    );
                    factories_js.push_str(&cjs);
                    factories_map.extend(cmap);
                }

                full_js.push_str(&factories_js);
                full_mappings.extend(factories_map);
                full_js.push_str("})();\n");
                full_mappings.push(None);
            }
        }

        let (final_html, final_js, final_mappings) = if minify {
            let min_html = Self::minify_html_and_css(&html);
            let mut m_lines = Vec::new();
            let mut m_maps = Vec::new();
            for (idx, raw_line) in full_js.lines().enumerate() {
                let trimmed = raw_line.trim();
                if trimmed.is_empty()
                    || (trimmed.starts_with("//") && !trimmed.starts_with("//# sourceMappingURL="))
                {
                    continue;
                }
                m_lines.push(trimmed);
                m_maps.push(full_mappings.get(idx).copied().flatten());
            }
            (min_html, m_lines.join("\n"), m_maps)
        } else {
            (html, full_js, full_mappings)
        };

        if emit_source_map {
            let mut js_with_url = final_js;
            if !js_with_url.ends_with('\n') {
                js_with_url.push('\n');
            }
            js_with_url.push_str("//# sourceMappingURL=app.js.map\n");

            let sources: Vec<String> = graph.components.iter().map(|c| c.rel_path.clone()).collect();
            let contents: Vec<String> = graph.components.iter().map(|c| c.source_text.clone()).collect();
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
                .clone()
                .unwrap_or_else(|| compute_scope_attr(self.project_name));
            self.scope_attr = Some(sa.clone());
            scope_component_css(&tw.processed_custom_style, &sa)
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
                .clone()
                .unwrap_or_else(|| compute_scope_attr(self.project_name));
            self.scope_attr = Some(sa.clone());
            scope_component_css(&styles.processed_custom_style, &sa)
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
