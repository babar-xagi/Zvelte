use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use crate::config::types::*;
use crate::fast_hash::{
    fast_set, fast_set_cap, is_ident_cont, is_ident_start, is_ws, FastMap, FastSet,
};
use crate::source::ast::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SemanticError {
    RustBlockNotAllowedInPythonMode,
    PythonBlockNotAllowedInRustMode,
    DuplicateStateVariable(String),
    UnsupportedStateType(String),
    UnknownStateInEvent(String),
    UnknownStateInBinding(String),
    UnknownCollectionInEach(String),
    UnknownStateInExpression(String),
    UnknownComponent(String),
}

impl std::fmt::Display for SemanticError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            SemanticError::RustBlockNotAllowedInPythonMode => {
                write!(f, "Rust script block not allowed when app.mode is 'python'")
            }
            SemanticError::PythonBlockNotAllowedInRustMode => {
                write!(f, "Python script block not allowed when app.mode is 'rust'")
            }
            SemanticError::DuplicateStateVariable(name) => {
                write!(f, "duplicate state variable: '{}'", name)
            }
            SemanticError::UnsupportedStateType(t) => {
                write!(f, "unsupported state type: '{}'", t)
            }
            SemanticError::UnknownStateInEvent(id) => {
                write!(f, "unknown state variable or function in event handler: '{}'", id)
            }
            SemanticError::UnknownStateInBinding(id) => {
                write!(f, "unknown state variable in two-way binding: '{}'", id)
            }
            SemanticError::UnknownCollectionInEach(id) => {
                write!(f, "unknown collection variable in each block: '{}'", id)
            }
            SemanticError::UnknownStateInExpression(id) => {
                write!(f, "unknown state variable or function in template expression: '{}'", id)
            }
            SemanticError::UnknownComponent(name) => {
                write!(f, "component '<{}>' is not imported", name)
            }
        }
    }
}

impl std::error::Error for SemanticError {}

#[derive(Debug, Clone)]
pub struct SemanticModel {
    pub component: Component,
    pub state_names: HashMap<String, StateVar>,
    pub func_names: HashSet<String>,
}

#[inline]
fn is_builtin(name: &str) -> bool {
    matches!(
        name,
        "update"
            | "console"
            | "alert"
            | "fetch"
            | "window"
            | "document"
            | "setTimeout"
            | "setInterval"
            | "clearTimeout"
            | "clearInterval"
            | "true"
            | "false"
            | "null"
            | "undefined"
            | "this"
            | "event"
            | "Math"
            | "JSON"
            | "Array"
            | "Object"
            | "String"
            | "Number"
            | "Boolean"
            | "Date"
            | "Promise"
            | "Error"
            | "Map"
            | "Set"
            | "Intl"
            | "URL"
            | "parseInt"
            | "parseFloat"
            | "isNaN"
            | "isFinite"
            | "encodeURIComponent"
            | "decodeURIComponent"
            | "Infinity"
            | "NaN"
            | "const"
            | "let"
            | "var"
            | "function"
            | "return"
            | "new"
            | "typeof"
            | "instanceof"
            | "void"
            | "delete"
            | "async"
            | "await"
            | "if"
            | "else"
            | "for"
            | "while"
            | "do"
            | "switch"
            | "case"
            | "break"
            | "continue"
            | "default"
            | "try"
            | "catch"
            | "finally"
            | "throw"
            | "in"
            | "of"
            | "onMount"
            | "onDestroy"
            | "WebAssembly"
            | "WebSocket"
            | "BigInt"
            | "TextEncoder"
            | "TextDecoder"
            | "Uint8Array"
            | "DataView"
            | "navigate"
            | "$route"
            | "$params"
            | "$effect"
            | "__zvelte_rpc"
            | "__zvelte_rpc_stream"
            | "__zvelte_ws_rpc"
            | "__zvelte_ws_stream"
            | "__zvelte_wasm"
            | "__zvelte_wasm_memory"
            | "__zvelte_wasi_stdout"
    )
}

#[inline]
fn is_valid_state_type(t: &str) -> bool {
    matches!(
        t,
        "i32"
            | "i64"
            | "u32"
            | "u64"
            | "f32"
            | "f64"
            | "bool"
            | "string"
            | "any"
            | "list"
            | "dict"
            | "object"
            | "array"
    ) || t.starts_with("[]")
}

fn extract_script_functions_cow<'a>(script: &'a ScriptBlock, funcs: &mut FastSet<Cow<'a, str>>) {
    for raw_line in script.code.lines() {
        let line = raw_line.trim();
        if script.lang == ScriptLang::Python {
            // Keep indentation for Python, matching RPC wrapper generation.
            let rest = raw_line
                .strip_prefix("def ")
                .or_else(|| raw_line.strip_prefix("async def "));
            if let Some(r) = rest {
                if let Some(paren_idx) = r.find('(') {
                    let fn_name = r[..paren_idx].trim();
                    if !fn_name.is_empty() {
                        funcs.insert(Cow::Borrowed(fn_name));
                        let mut s = String::with_capacity(fn_name.len() + 10);
                        s.push_str(fn_name);
                        s.push_str("_stream");
                        funcs.insert(Cow::Owned(s));
                        let mut ws = String::with_capacity(fn_name.len() + 3);
                        ws.push_str(fn_name);
                        ws.push_str("_ws");
                        funcs.insert(Cow::Owned(ws));
                        let mut wss = String::with_capacity(fn_name.len() + 10);
                        wss.push_str(fn_name);
                        wss.push_str("_ws_stream");
                        funcs.insert(Cow::Owned(wss));
                    }
                }
            }
        } else if script.lang == ScriptLang::Rust {
            if let Some(fn_idx) = line.find("fn ") {
                let after_fn = &line[fn_idx + 3..];
                if let Some(paren_idx) = after_fn.find('(') {
                    let fn_name = after_fn[..paren_idx].trim();
                    if !fn_name.is_empty() {
                        funcs.insert(Cow::Borrowed(fn_name));
                    }
                }
            }
        } else if script.lang == ScriptLang::Js {
            if let Some(after_kw) = line
                .strip_prefix("function ")
                .or_else(|| line.strip_prefix("async function "))
            {
                if let Some(paren_idx) = after_kw.find('(') {
                    let fn_name = after_kw[..paren_idx].trim();
                    if !fn_name.is_empty() {
                        funcs.insert(Cow::Borrowed(fn_name));
                    }
                }
            } else if !raw_line.starts_with(' ')
                && !raw_line.starts_with('\t')
                && !line.contains("$props()")
            {
                if let Some(r) = line
                    .strip_prefix("const ")
                    .or_else(|| line.strip_prefix("let "))
                    .or_else(|| line.strip_prefix("var "))
                {
                    if let Some(eq_idx) = r.find('=') {
                        let lhs = r[..eq_idx].split(':').next().unwrap_or("").trim();
                        if !lhs.is_empty() && lhs.bytes().all(is_ident_cont) {
                            funcs.insert(Cow::Borrowed(lhs));
                        }
                    }
                }
            }
        }
    }
}

/// Zero-clone, FxHash-accelerated semantic validator used by CLI `check` and `build`.
pub fn validate_component(
    comp: &Component,
    cfg: &AppConfig,
    imported_components: &FastMap<String, usize>,
) -> Result<(), SemanticError> {
    let mut known_imports: FastSet<&str> =
        fast_set_cap(imported_components.len() + comp.imports.len());
    for k in imported_components.keys() {
        known_imports.insert(k.as_str());
    }
    validate_component_core(comp, cfg, &mut known_imports)?;
    Ok(())
}

fn validate_component_core<'a>(
    comp: &'a Component,
    cfg: &AppConfig,
    known_imports: &mut FastSet<&'a str>,
) -> Result<(FastSet<&'a str>, FastSet<Cow<'a, str>>), SemanticError> {
    for script in &comp.scripts {
        match cfg.app.mode {
            AppMode::Python => {
                if script.lang != ScriptLang::Python && script.lang != ScriptLang::Js {
                    return Err(SemanticError::RustBlockNotAllowedInPythonMode);
                }
            }
            AppMode::Rust => {
                if script.lang != ScriptLang::Rust && script.lang != ScriptLang::Js {
                    return Err(SemanticError::PythonBlockNotAllowedInRustMode);
                }
            }
            AppMode::Hybrid => {}
        }
    }

    let mut state_names: FastSet<&'a str> =
        fast_set_cap(comp.states.len() + comp.props.len() + comp.derived.len());
    for state in &comp.states {
        if !state_names.insert(state.name.as_str()) {
            return Err(SemanticError::DuplicateStateVariable(state.name.clone()));
        }
        if !is_valid_state_type(state.type_name.as_str()) {
            return Err(SemanticError::UnsupportedStateType(state.type_name.clone()));
        }
    }

    for prop in &comp.props {
        state_names.insert(prop.name.as_str());
    }

    let mut func_set: FastSet<Cow<'a, str>> = fast_set();
    for script in &comp.scripts {
        extract_script_functions_cow(script, &mut func_set);
    }

    for imp in &comp.imports {
        known_imports.insert(imp.name.as_str());
    }

    let mut scope_vars: FastSet<&'a str> = fast_set();
    for der in &comp.derived {
        validate_expr_identifiers(&der.expression, &state_names, &func_set, &scope_vars, None, true)?;
        state_names.insert(der.name.as_str());
    }

    for eff in &comp.effects {
        validate_expr_identifiers(&eff.code, &state_names, &func_set, &scope_vars, None, true)?;
    }

    validate_nodes(
        &comp.root_nodes,
        &state_names,
        &func_set,
        known_imports,
        &mut scope_vars,
    )?;

    Ok((state_names, func_set))
}

pub fn analyze(comp: Component, cfg: &AppConfig) -> Result<SemanticModel, SemanticError> {
    let empty_imports = HashSet::new();
    analyze_with_imports(comp, cfg, &empty_imports)
}

pub fn analyze_with_imports(
    comp: Component,
    cfg: &AppConfig,
    imported_components: &HashSet<String>,
) -> Result<SemanticModel, SemanticError> {
    let func_names_owned: HashSet<String>;
    {
        let mut known_imports: FastSet<&str> =
            fast_set_cap(imported_components.len() + comp.imports.len());
        for k in imported_components {
            known_imports.insert(k.as_str());
        }
        let (_, func_set) = validate_component_core(&comp, cfg, &mut known_imports)?;
        func_names_owned = func_set.into_iter().map(|c| c.into_owned()).collect();
    }

    let mut state_map = HashMap::with_capacity(comp.states.len() + comp.props.len() + comp.derived.len());
    for state in &comp.states {
        state_map.insert(state.name.clone(), state.clone());
    }
    for prop in &comp.props {
        state_map.entry(prop.name.clone()).or_insert_with(|| StateVar {
            name: prop.name.clone(),
            type_name: "any".to_string(),
            initial_value: prop.default_value.clone().unwrap_or_else(|| "undefined".to_string()),
            line: prop.line,
        });
    }
    for der in &comp.derived {
        state_map.entry(der.name.clone()).or_insert_with(|| StateVar {
            name: der.name.clone(),
            type_name: "any".to_string(),
            initial_value: "null".to_string(),
            line: der.line,
        });
    }

    Ok(SemanticModel {
        component: comp,
        state_names: state_map,
        func_names: func_names_owned,
    })
}

fn validate_nodes<'a>(
    nodes: &'a [Node],
    states: &FastSet<&'a str>,
    funcs: &FastSet<Cow<'a, str>>,
    imports: &FastSet<&'a str>,
    scope_vars: &mut FastSet<&'a str>,
) -> Result<(), SemanticError> {
    for node in nodes {
        let is_builtin_tag = matches!(node.tag.as_str(), "Router" | "Route" | "Link");
        let is_component_tag = node.node_type == NodeType::Element
            && !is_builtin_tag
            && node.tag.as_bytes().first().is_some_and(|b| b.is_ascii_uppercase());
        if is_component_tag && !imports.contains(node.tag.as_str()) {
            return Err(SemanticError::UnknownComponent(node.tag.clone()));
        }

        for attr in &node.attributes {
            let ab = attr.value.as_bytes();
            if ab.len() >= 2 && ab[0] == b'{' && ab[ab.len() - 1] == b'}' {
                let expr = &attr.value[1..attr.value.len() - 1];
                validate_expr_identifiers(expr, states, funcs, scope_vars, None, false)?;
            }
        }

        if matches!(node.node_type, NodeType::DynamicText | NodeType::RawHtml)
            && !node.content.trim().is_empty()
        {
            validate_expr_identifiers(&node.content, states, funcs, scope_vars, None, false)?;
        }

        for binding in &node.bindings {
            let v = binding.variable.as_str();
            if !states.contains(v) && !scope_vars.contains(v) {
                return Err(SemanticError::UnknownStateInBinding(binding.variable.clone()));
            }
        }

        for act in &node.actions {
            let an = act.name.as_str();
            if !funcs.contains(an) && !states.contains(an) && !is_builtin(an) {
                return Err(SemanticError::UnknownStateInEvent(act.name.clone()));
            }
            if let Some(ref param) = act.param {
                validate_expr_identifiers(param, states, funcs, scope_vars, None, false)?;
            }
        }

        for tr in &node.transitions {
            let builtin_tr = matches!(tr.kind.as_str(), "fade" | "fly" | "scale" | "slide");
            if !builtin_tr && !funcs.contains(tr.kind.as_str()) {
                return Err(SemanticError::UnknownStateInEvent(tr.kind.clone()));
            }
            if let Some(ref params) = tr.params {
                validate_expr_identifiers(params, states, funcs, scope_vars, None, false)?;
            }
        }

        for event in &node.events {
            validate_expr_identifiers(&event.expression, states, funcs, scope_vars, None, true)?;
        }

        if let Some(cond) = &node.condition {
            validate_expr_identifiers(cond, states, funcs, scope_vars, None, false)?;
        }

        if node.node_type == NodeType::AwaitBlock {
            if let Some(ref aexpr) = node.await_expr {
                validate_expr_identifiers(aexpr, states, funcs, scope_vars, None, false)?;
            }
            validate_nodes(&node.children, states, funcs, imports, scope_vars)?;

            let pushed_then = node.then_binding.as_deref().map(|tb| {
                let was_present = !scope_vars.insert(tb);
                (tb, was_present)
            });
            validate_nodes(&node.consequent, states, funcs, imports, scope_vars)?;
            if let Some((tb, was_present)) = pushed_then {
                if !was_present {
                    scope_vars.remove(tb);
                }
            }

            let pushed_catch = node.catch_binding.as_deref().map(|cb| {
                let was_present = !scope_vars.insert(cb);
                (cb, was_present)
            });
            validate_nodes(&node.alternate, states, funcs, imports, scope_vars)?;
            if let Some((cb, was_present)) = pushed_catch {
                if !was_present {
                    scope_vars.remove(cb);
                }
            }
            continue;
        }

        let mut pushed_item: Option<(&'a str, bool)> = None;
        let mut pushed_idx: Option<(&'a str, bool)> = None;
        if let Some(col) = &node.collection {
            let cs = col.as_str();
            if !states.contains(cs) && !scope_vars.contains(cs) {
                return Err(SemanticError::UnknownCollectionInEach(col.clone()));
            }
            if let Some(item) = &node.item_name {
                let was_present = !scope_vars.insert(item.as_str());
                pushed_item = Some((item.as_str(), was_present));
            }
            if let Some(idx) = &node.index_name {
                let was_present = !scope_vars.insert(idx.as_str());
                pushed_idx = Some((idx.as_str(), was_present));
            }
            if let Some(key) = &node.key_name {
                validate_expr_identifiers(key, states, funcs, scope_vars, None, false)?;
            }
        }

        validate_nodes(&node.children, states, funcs, imports, scope_vars)?;
        validate_nodes(&node.consequent, states, funcs, imports, scope_vars)?;
        validate_nodes(&node.alternate, states, funcs, imports, scope_vars)?;

        if let Some((idx, was_present)) = pushed_idx {
            if !was_present {
                scope_vars.remove(idx);
            }
        }
        if let Some((item, was_present)) = pushed_item {
            if !was_present {
                scope_vars.remove(item);
            }
        }
    }
    Ok(())
}

/// Zero-allocation `&[u8]` identifier validation with lazy local binding tracking.
fn validate_expr_identifiers<'a>(
    expr: &'a str,
    states: &FastSet<&str>,
    funcs: &FastSet<Cow<'_, str>>,
    scope_vars: &FastSet<&str>,
    outer_locals: Option<&FastSet<&str>>,
    is_event: bool,
) -> Result<(), SemanticError> {
    let bytes = expr.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut local_vars: Option<FastSet<&'a str>> = None;
    let mut prev_ident: Option<&'a str> = None;

    while i < len {
        let c = bytes[i];
        if c == b'"' || c == b'\'' {
            let quote = c;
            i += 1;
            while i < len && bytes[i] != quote {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
                } else {
                    i += 1;
                }
            }
            if i < len {
                i += 1;
            }
            continue;
        }

        if c == b'`' {
            i += 1;
            while i < len {
                let sc = bytes[i];
                if sc == b'\\' && i + 1 < len {
                    i += 2;
                    continue;
                }
                if sc == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
                    i += 2;
                    let inner_start = i;
                    let mut inner_end = i;
                    let mut depth = 1usize;
                    let mut in_q: Option<u8> = None;
                    let mut esc = false;
                    while i < len {
                        let ic = bytes[i];
                        if let Some(iq) = in_q {
                            if esc {
                                esc = false;
                            } else if ic == b'\\' {
                                esc = true;
                            } else if ic == iq {
                                in_q = None;
                            }
                        } else if ic == b'"' || ic == b'\'' || ic == b'`' {
                            in_q = Some(ic);
                        } else if ic == b'{' {
                            depth += 1;
                        } else if ic == b'}' {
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
                    let sub_expr = &expr[inner_start..inner_end];
                    if local_vars.is_some() && outer_locals.is_some() {
                        let mut merged = outer_locals.unwrap().clone();
                        if let Some(ref lv) = local_vars {
                            for &k in lv {
                                merged.insert(k);
                            }
                        }
                        validate_expr_identifiers(
                            sub_expr,
                            states,
                            funcs,
                            scope_vars,
                            Some(&merged),
                            is_event,
                        )?;
                    } else {
                        let pass_locals = local_vars.as_ref().or(outer_locals);
                        validate_expr_identifiers(
                            sub_expr,
                            states,
                            funcs,
                            scope_vars,
                            pass_locals,
                            is_event,
                        )?;
                    }
                    continue;
                }
                i += 1;
                if sc == b'`' {
                    break;
                }
            }
            continue;
        }

        if c == b'(' {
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
                let mut after = p;
                while after < len && is_ws(bytes[after]) {
                    after += 1;
                }
                if after + 1 < len && bytes[after] == b'=' && bytes[after + 1] == b'>' {
                    let inner = &expr[i + 1..p - 1];
                    for param in inner.split(',') {
                        let name = param.split('=').next().unwrap_or("").trim();
                        if !name.is_empty() && name.bytes().all(is_ident_cont) {
                            local_vars.get_or_insert_with(fast_set).insert(name);
                        }
                    }
                }
            }
            prev_ident = None;
            i += 1;
            continue;
        }

        if is_ident_start(c) || c == b'$' {
            let start = i;
            i += 1;
            while i < len && (is_ident_cont(bytes[i]) || bytes[i] == b'$') {
                i += 1;
            }
            let ident = &expr[start..i];
            let is_prop_access = start > 0 && bytes[start - 1] == b'.';

            if let Some(p) = prev_ident {
                if p == "const" || p == "let" || p == "var" {
                    local_vars.get_or_insert_with(fast_set).insert(ident);
                }
            }

            let mut peek_idx = i;
            while peek_idx < len && is_ws(bytes[peek_idx]) {
                peek_idx += 1;
            }
            if peek_idx + 1 < len && bytes[peek_idx] == b'=' && bytes[peek_idx + 1] == b'>' {
                local_vars.get_or_insert_with(fast_set).insert(ident);
            }

            let mut prev_sig: Option<u8> = None;
            let mut bi = start;
            while bi > 0 {
                bi -= 1;
                if !is_ws(bytes[bi]) {
                    prev_sig = Some(bytes[bi]);
                    break;
                }
            }
            let is_object_key = peek_idx < len
                && bytes[peek_idx] == b':'
                && matches!(prev_sig, Some(b'{') | Some(b','));

            if !is_prop_access
                && !is_object_key
                && !is_builtin(ident)
                && !local_vars.as_ref().is_some_and(|lv| lv.contains(ident))
                && !outer_locals.is_some_and(|ol| ol.contains(ident))
                && !states.contains(ident)
                && !funcs.contains(ident)
                && !scope_vars.contains(ident)
            {
                if !ident.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(if is_event {
                        SemanticError::UnknownStateInEvent(ident.to_string())
                    } else {
                        SemanticError::UnknownStateInExpression(ident.to_string())
                    });
                }
            }
            prev_ident = Some(ident);
        } else {
            if matches!(c, b';' | b'{' | b'}' | b'(' | b')' | b',') {
                prev_ident = None;
            }
            i += 1;
        }
    }

    Ok(())
}
