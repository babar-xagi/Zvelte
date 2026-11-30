use std::collections::{HashMap, HashSet};
use crate::source::ast::*;
use crate::config::types::*;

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
    )
}

fn extract_script_functions(script: &ScriptBlock, funcs: &mut HashSet<String>) {
    for raw_line in script.code.lines() {
        let line = raw_line.trim();
        if script.lang == ScriptLang::Python {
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
                        funcs.insert(fn_name.to_string());
                        funcs.insert(format!("{}_stream", fn_name));
                    }
                }
            }
        } else if script.lang == ScriptLang::Rust {
            if let Some(fn_idx) = line.find("fn ") {
                let after_fn = &line[fn_idx + 3..];
                if let Some(paren_idx) = after_fn.find('(') {
                    let fn_name = after_fn[..paren_idx].trim();
                    if !fn_name.is_empty() {
                        funcs.insert(fn_name.to_string());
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
                        funcs.insert(fn_name.to_string());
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
                        if !lhs.is_empty() && lhs.chars().all(|c| c.is_alphanumeric() || c == '_') {
                            funcs.insert(lhs.to_string());
                        }
                    }
                }
            }
        }
    }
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
    // 1. Validate script blocks against mode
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

    // 2. Build state + props symbol table
    let mut state_map = HashMap::new();
    for state in &comp.states {
        if state_map.contains_key(&state.name) {
            return Err(SemanticError::DuplicateStateVariable(state.name.clone()));
        }

        let valid_type = matches!(
            state.type_name.as_str(),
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
        ) || state.type_name.starts_with("[]");

        if !valid_type {
            return Err(SemanticError::UnsupportedStateType(state.type_name.clone()));
        }

        state_map.insert(state.name.clone(), state.clone());
    }

    for prop in &comp.props {
        state_map.entry(prop.name.clone()).or_insert(StateVar {
            name: prop.name.clone(),
            type_name: "any".to_string(),
            initial_value: prop.default_value.clone().unwrap_or_else(|| "undefined".to_string()),
            line: prop.line,
        });
    }

    // 3. Extract declared functions & top-level JS client helpers from scripts
    let mut func_set = HashSet::new();
    for script in &comp.scripts {
        extract_script_functions(script, &mut func_set);
    }

    // Also include imported component symbols and `$:` reactive derived variables
    let mut known_imports: HashSet<String> = imported_components.clone();
    for imp in &comp.imports {
        known_imports.insert(imp.name.clone());
    }

    let mut scope_vars = HashSet::new();
    for der in &comp.derived {
        validate_expr_identifiers(&der.expression, &state_map, &func_set, &scope_vars, true)?;
        state_map.entry(der.name.clone()).or_insert(StateVar {
            name: der.name.clone(),
            type_name: "any".to_string(),
            initial_value: "null".to_string(),
            line: der.line,
        });
    }

    for eff in &comp.effects {
        validate_expr_identifiers(&eff.code, &state_map, &func_set, &scope_vars, true)?;
    }

    // 4. Validate events, bindings, conditions, each/await blocks, raw html, actions, transitions, and expressions
    validate_nodes(&comp.root_nodes, &state_map, &func_set, &known_imports, &mut scope_vars)?;

    Ok(SemanticModel {
        component: comp,
        state_names: state_map,
        func_names: func_set,
    })
}

fn validate_nodes(
    nodes: &[Node],
    states: &HashMap<String, StateVar>,
    funcs: &HashSet<String>,
    imports: &HashSet<String>,
    scope_vars: &mut HashSet<String>,
) -> Result<(), SemanticError> {
    for node in nodes {
        let is_component_tag = node.node_type == NodeType::Element
            && node.tag.chars().next().is_some_and(|c| c.is_ascii_uppercase());
        if is_component_tag && !imports.contains(&node.tag) {
            return Err(SemanticError::UnknownComponent(node.tag.clone()));
        }

        // Validate dynamic attribute `{expr}` bindings
        for attr in &node.attributes {
            if attr.value.starts_with('{') && attr.value.ends_with('}') && attr.value.len() >= 2 {
                let expr = &attr.value[1..attr.value.len() - 1];
                validate_expr_identifiers(expr, states, funcs, scope_vars, false)?;
            }
        }

        // Validate `{expr}` dynamic text & `{@html expr}` interpolations
        if matches!(node.node_type, NodeType::DynamicText | NodeType::RawHtml) && !node.content.trim().is_empty() {
            validate_expr_identifiers(&node.content, states, funcs, scope_vars, false)?;
        }

        // Validate bindings
        for binding in &node.bindings {
            if !states.contains_key(&binding.variable) && !scope_vars.contains(&binding.variable) {
                return Err(SemanticError::UnknownStateInBinding(binding.variable.clone()));
            }
        }

        // Validate actions (`use:action={param}`)
        for act in &node.actions {
            if !funcs.contains(&act.name) && !states.contains_key(&act.name) && !is_builtin(&act.name) {
                return Err(SemanticError::UnknownStateInEvent(act.name.clone()));
            }
            if let Some(ref param) = act.param {
                validate_expr_identifiers(param, states, funcs, scope_vars, false)?;
            }
        }

        // Validate transitions (`transition:fade`, `in:fly`, `out:scale`)
        for tr in &node.transitions {
            let builtin_tr = matches!(tr.kind.as_str(), "fade" | "fly" | "scale" | "slide");
            if !builtin_tr && !funcs.contains(&tr.kind) {
                return Err(SemanticError::UnknownStateInEvent(tr.kind.clone()));
            }
            if let Some(ref params) = tr.params {
                validate_expr_identifiers(params, states, funcs, scope_vars, false)?;
            }
        }

        // Validate events
        for event in &node.events {
            validate_expr_identifiers(&event.expression, states, funcs, scope_vars, true)?;
        }

        // Validate if condition
        if let Some(cond) = &node.condition {
            validate_expr_identifiers(cond, states, funcs, scope_vars, false)?;
        }

        // Validate await block (`{#await expr}...{:then v}...{:catch e}...{/await}`)
        if node.node_type == NodeType::AwaitBlock {
            if let Some(ref aexpr) = node.await_expr {
                validate_expr_identifiers(aexpr, states, funcs, scope_vars, false)?;
            }
            validate_nodes(&node.children, states, funcs, imports, scope_vars)?;

            let mut pushed_then = None;
            if let Some(ref tb) = node.then_binding {
                let was_present = scope_vars.contains(tb);
                scope_vars.insert(tb.clone());
                pushed_then = Some((tb.clone(), was_present));
            }
            validate_nodes(&node.consequent, states, funcs, imports, scope_vars)?;
            if let Some((tb, was_present)) = pushed_then {
                if !was_present {
                    scope_vars.remove(&tb);
                }
            }

            let mut pushed_catch = None;
            if let Some(ref cb) = node.catch_binding {
                let was_present = scope_vars.contains(cb);
                scope_vars.insert(cb.clone());
                pushed_catch = Some((cb.clone(), was_present));
            }
            validate_nodes(&node.alternate, states, funcs, imports, scope_vars)?;
            if let Some((cb, was_present)) = pushed_catch {
                if !was_present {
                    scope_vars.remove(&cb);
                }
            }
            continue;
        }

        // Validate each block (preserve any shadowed outer scope vars cleanly)
        let mut pushed_locals: Vec<(String, bool)> = Vec::new();
        if let Some(col) = &node.collection {
            if !states.contains_key(col) && !scope_vars.contains(col) {
                return Err(SemanticError::UnknownCollectionInEach(col.clone()));
            }
            if let Some(item) = &node.item_name {
                let was_present = scope_vars.contains(item);
                scope_vars.insert(item.clone());
                pushed_locals.push((item.clone(), was_present));
            }
            if let Some(idx) = &node.index_name {
                let was_present = scope_vars.contains(idx);
                scope_vars.insert(idx.clone());
                pushed_locals.push((idx.clone(), was_present));
            }
        }

        // Recurse children
        validate_nodes(&node.children, states, funcs, imports, scope_vars)?;
        validate_nodes(&node.consequent, states, funcs, imports, scope_vars)?;
        validate_nodes(&node.alternate, states, funcs, imports, scope_vars)?;

        for (local_name, was_present) in pushed_locals {
            if !was_present {
                scope_vars.remove(&local_name);
            }
        }
    }
    Ok(())
}

fn validate_expr_identifiers(
    expr: &str,
    states: &HashMap<String, StateVar>,
    funcs: &HashSet<String>,
    scope_vars: &HashSet<String>,
    is_event: bool,
) -> Result<(), SemanticError> {
    let chars: Vec<char> = expr.chars().collect();
    let mut i = 0;
    let mut local_vars: HashSet<String> = HashSet::new();
    let mut prev_ident: Option<String> = None;

    while i < chars.len() {
        let c = chars[i];
        if c == '"' || c == '\'' {
            let quote = c;
            i += 1;
            while i < chars.len() && chars[i] != quote {
                if chars[i] == '\\' && i + 1 < chars.len() {
                    i += 1;
                }
                i += 1;
            }
            if i < chars.len() {
                i += 1;
            }
            continue;
        }

        // Handle template literal backticks: skip static text and recursively check `${...}`
        if c == '`' {
            i += 1;
            while i < chars.len() {
                let sc = chars[i];
                if sc == '\\' && i + 1 < chars.len() {
                    i += 2;
                    continue;
                }
                if sc == '$' && i + 1 < chars.len() && chars[i + 1] == '{' {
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
                    let mut combined_scope = scope_vars.clone();
                    combined_scope.extend(local_vars.iter().cloned());
                    validate_expr_identifiers(&inner, states, funcs, &combined_scope, is_event)?;
                    continue;
                }
                i += 1;
                if sc == '`' {
                    break;
                }
            }
            continue;
        }

        if c == '(' {
            // Scan matching ')' to detect `(a, b) =>` multi-parameter arrow closures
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
                            local_vars.insert(name.to_string());
                        }
                    }
                }
            }
            prev_ident = None;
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

            // Track declarations: const x, let x, var x
            if let Some(ref p) = prev_ident {
                if p == "const" || p == "let" || p == "var" {
                    local_vars.insert(ident.clone());
                }
            }

            // Track arrow function parameter: ident => or (a, b) =>
            let mut peek_idx = i;
            while peek_idx < chars.len() && chars[peek_idx].is_whitespace() {
                peek_idx += 1;
            }
            if peek_idx + 1 < chars.len() && chars[peek_idx] == '=' && chars[peek_idx + 1] == '>' {
                local_vars.insert(ident.clone());
            }

            // Skip JS object literal keys (`{ key: val, other: val }`)
            let prev_sig = (0..start)
                .rev()
                .map(|idx| chars[idx])
                .find(|ch| !ch.is_whitespace());
            let is_object_key = peek_idx < chars.len()
                && chars[peek_idx] == ':'
                && matches!(prev_sig, Some('{') | Some(','));

            if !is_prop_access
                && !is_object_key
                && !is_builtin(&ident)
                && !local_vars.contains(&ident)
                && !states.contains_key(&ident)
                && !funcs.contains(&ident)
                && !scope_vars.contains(&ident)
            {
                if !ident.chars().all(|ch| ch.is_ascii_digit()) {
                    return Err(if is_event {
                        SemanticError::UnknownStateInEvent(ident)
                    } else {
                        SemanticError::UnknownStateInExpression(ident)
                    });
                }
            }
            prev_ident = Some(ident);
        } else {
            if !c.is_whitespace() {
                if c == ';' || c == '{' || c == '}' || c == '(' || c == ')' || c == ',' {
                    prev_ident = None;
                }
            }
            i += 1;
        }
    }

    Ok(())
}
