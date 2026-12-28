use super::ast::*;
use crate::fast_hash::{fast_set, is_ident_cont, is_ident_start, is_ws, FastSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    UnexpectedEOF,
    InvalidTag(String),
    MismatchedTag { expected: String, found: String },
    UnterminatedScript,
    PythonClient(String),
    UnterminatedState,
    UnterminatedStyle,
    InvalidStateDeclaration(String),
    MissingScriptAttribute,
    UnterminatedIfBlock,
    UnterminatedEachBlock,
    InvalidEachSyntax(String),
    UnterminatedAwaitBlock,
    InvalidAwaitSyntax(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::UnexpectedEOF => write!(f, "unexpected end of file"),
            ParseError::InvalidTag(tag) => write!(f, "invalid HTML tag '<{}>'", tag),
            ParseError::MismatchedTag { expected, found } => {
                write!(
                    f,
                    "mismatched closing tag: expected '</{}>', found '</{}>'",
                    expected, found
                )
            }
            ParseError::UnterminatedScript => write!(f, "unterminated <script> block"),
            ParseError::PythonClient(message) => write!(f, "Python frontend: {message}"),
            ParseError::UnterminatedState => write!(f, "unterminated <state> block"),
            ParseError::UnterminatedStyle => write!(f, "unterminated <style> block"),
            ParseError::InvalidStateDeclaration(line) => {
                write!(f, "invalid state declaration: '{}'", line)
            }
            ParseError::MissingScriptAttribute => write!(f, "missing script attribute"),
            ParseError::UnterminatedIfBlock => write!(f, "unterminated '{{#if}}' block"),
            ParseError::UnterminatedEachBlock => write!(f, "unterminated '{{#each}}' block"),
            ParseError::InvalidEachSyntax(s) => write!(f, "invalid each block syntax: '{}'", s),
            ParseError::UnterminatedAwaitBlock => write!(f, "unterminated '{{#await}}' block"),
            ParseError::InvalidAwaitSyntax(s) => write!(f, "invalid await block syntax: '{}'", s),
        }
    }
}

impl std::error::Error for ParseError {}

/// Zero-copy UTF-8 byte-slice parser for `.zvelte` Single-File Components.
pub struct Parser<'a> {
    source: &'a str,
    bytes: &'a [u8],
    pos: usize,
    line: usize,
    col: usize,
}

impl<'a> Parser<'a> {
    #[inline]
    pub fn new(source: &'a str) -> Self {
        Self {
            source,
            bytes: source.as_bytes(),
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    #[inline(always)]
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    #[inline(always)]
    fn advance(&mut self) -> Option<u8> {
        let b = *self.bytes.get(self.pos)?;
        self.pos += 1;
        if b == b'\n' {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        Some(b)
    }

    #[inline(always)]
    fn advance_slice_bytes(&mut self, n: usize) {
        let slice = &self.bytes[self.pos..self.pos + n];
        let mut nl_count = 0usize;
        let mut last_nl: Option<usize> = None;
        for (i, &b) in slice.iter().enumerate() {
            if b == b'\n' {
                nl_count += 1;
                last_nl = Some(i);
            }
        }
        self.pos += n;
        if let Some(last) = last_nl {
            self.line += nl_count;
            self.col = n - last;
        } else {
            self.col += n;
        }
    }

    #[inline(always)]
    fn starts_with(&self, prefix: &[u8]) -> bool {
        self.bytes[self.pos..].starts_with(prefix)
    }

    #[inline(always)]
    fn consume_ascii_prefix(&mut self, prefix: &[u8]) -> bool {
        if self.bytes[self.pos..].starts_with(prefix) {
            self.pos += prefix.len();
            self.col += prefix.len();
            true
        } else {
            false
        }
    }

    #[inline(always)]
    fn starts_with_closing_tag(&self, tag: &str) -> bool {
        let rem = &self.bytes[self.pos..];
        let tb = tag.as_bytes();
        rem.len() >= tb.len() + 3
            && rem[0] == b'<'
            && rem[1] == b'/'
            && &rem[2..2 + tb.len()] == tb
            && rem[2 + tb.len()] == b'>'
    }

    #[inline(always)]
    fn skip_whitespace(&mut self) {
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if is_ws(b) {
                self.pos += 1;
                if b == b'\n' {
                    self.line += 1;
                    self.col = 1;
                } else {
                    self.col += 1;
                }
            } else {
                break;
            }
        }
    }

    fn skip_html_comment(&mut self) -> Result<bool, ParseError> {
        if !self.starts_with(b"<!--") {
            return Ok(false);
        }
        self.pos += 4;
        self.col += 4;
        if let Some(rel) = self.source[self.pos..].find("-->") {
            self.advance_slice_bytes(rel + 3);
            Ok(true)
        } else {
            Err(ParseError::UnexpectedEOF)
        }
    }

    pub fn parse(&mut self) -> Result<Component, ParseError> {
        let mut scripts = Vec::new();
        let mut implicit_clients = Vec::new();
        let mut imports = Vec::new();
        let mut props = Vec::new();
        let mut states = Vec::new();
        let mut derived = Vec::new();
        let mut effects = Vec::new();
        let mut root_nodes = Vec::new();
        let mut styles = String::new();

        while self.pos < self.bytes.len() {
            self.skip_whitespace();
            if self.pos >= self.bytes.len() {
                break;
            }

            if self.starts_with(b"<!--") {
                self.skip_html_comment()?;
            } else if self.starts_with(b"<script") {
                let (script, implicit) = self.parse_script_block()?;
                if implicit {
                    implicit_clients.push(scripts.len());
                }
                scripts.push(script);
            } else if self.starts_with(b"<state>") {
                let parsed_states = self.parse_state_block()?;
                states.extend(parsed_states);
            } else if self.starts_with(b"<style>") || self.starts_with(b"<style ") {
                let parsed_style = self.parse_style_block()?;
                if !parsed_style.is_empty() {
                    if !styles.is_empty() {
                        styles.push('\n');
                    }
                    styles.push_str(parsed_style);
                }
            } else if self.starts_with(b"</") {
                return Err(ParseError::InvalidTag("unexpected closing tag".to_string()));
            } else if let Some(node) = self.parse_template_child(ParseError::UnexpectedEOF)? {
                if node.node_type != NodeType::Text || !node.content.trim().is_empty() {
                    root_nodes.push(node);
                }
            }
        }

        // A script-only module can still provide RPCs to its parent.
        if !root_nodes.is_empty() {
            for index in implicit_clients {
                scripts[index].context = ScriptContext::Client;
            }
        }
        let mut seen_states: FastSet<String> = fast_set();
        for s in &states {
            seen_states.insert(s.name.clone());
        }
        let mut seen_props: FastSet<String> = fast_set();
        let mut seen_imports: FastSet<String> = fast_set();

        for script in &scripts {
            if script.lang == ScriptLang::Python && script.context == ScriptContext::Client {
                continue;
            }
            Self::extract_script_declarations(
                &mut imports,
                &mut props,
                &mut states,
                &mut derived,
                &mut effects,
                &mut seen_imports,
                &mut seen_props,
                &mut seen_states,
                script,
            );
        }

        let mut component = Component {
            scripts,
            imports,
            props,
            states,
            derived,
            effects,
            root_nodes,
            styles,
        };
        if component
            .scripts
            .iter()
            .any(|s| s.lang == ScriptLang::Python && s.context == ScriptContext::Client)
        {
            super::python::compile(&mut component).map_err(ParseError::PythonClient)?;
        }
        Ok(component)
    }

    fn parse_script_block(&mut self) -> Result<(ScriptBlock, bool), ParseError> {
        let start_line = self.line;
        let start_col = self.col;
        self.consume_ascii_prefix(b"<script");

        let mut lang = None;
        let mut short_py = false;
        let mut context = None;

        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'>' {
            self.skip_whitespace();
            if self.pos >= self.bytes.len() || self.bytes[self.pos] == b'>' {
                break;
            }

            let name_start = self.pos;
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'=' || is_ws(b) || b == b'>' {
                    break;
                }
                self.advance();
            }
            let attr_name = &self.source[name_start..self.pos];

            self.skip_whitespace();
            if self.peek() == Some(b'=') {
                self.advance();
                self.skip_whitespace();
                if matches!(self.peek(), Some(b'"') | Some(b'\'')) {
                    let quote = self.advance().unwrap();
                    let val_start = self.pos;
                    while self.pos < self.bytes.len() && self.bytes[self.pos] != quote {
                        self.advance();
                    }
                    let val = &self.source[val_start..self.pos];
                    if self.peek() == Some(quote) {
                        self.advance();
                    }

                    if attr_name == "lang" {
                        lang = ScriptLang::from_str(val);
                        short_py = val == "py";
                    } else if attr_name == "context" {
                        context = ScriptContext::from_str(val);
                    }
                }
            }
        }

        if self.peek() == Some(b'>') {
            self.advance();
        }

        if lang.is_none() {
            if let Some(ctx) = context {
                lang = match ctx {
                    ScriptContext::Server => Some(ScriptLang::Python),
                    ScriptContext::Native | ScriptContext::Wasm => Some(ScriptLang::Rust),
                    ScriptContext::Client => Some(ScriptLang::Js),
                };
            } else {
                lang = Some(ScriptLang::Js);
            }
        }

        let lang = lang.unwrap();
        let Some(rel) = self.source[self.pos..].find("</script>") else {
            return Err(ParseError::UnterminatedScript);
        };
        let raw_body = &self.source[self.pos..self.pos + rel];
        let body = raw_body.trim();
        self.advance_slice_bytes(rel + 9);
        if lang == ScriptLang::Python && matches!(context, None | Some(ScriptContext::Client)) {
            if let Some(code) = Self::python_alert_handlers(body) {
                return Ok((
                    ScriptBlock {
                        lang: ScriptLang::Js,
                        compiled_python: true,
                        context: ScriptContext::Client,
                        code,
                        line: start_line,
                        col: start_col,
                    },
                    false,
                ));
            }
        }
        let implicit_client = short_py && context.is_none() && !super::python::server_import(body);
        Ok((
            ScriptBlock {
                lang,
                compiled_python: false,
                context: context.unwrap_or(match lang {
                    ScriptLang::Python => ScriptContext::Server,
                    ScriptLang::Rust => ScriptContext::Native,
                    ScriptLang::Js => ScriptContext::Client,
                }),
                code: if lang == ScriptLang::Python {
                    super::python::dedent(raw_body)
                } else {
                    body.to_owned()
                },
                line: start_line,
                col: start_col,
            },
            implicit_client,
        ))
    }

    // Only lower a whole, self-contained block. Never copy arbitrary Python
    // expressions, imports or captured server values into the browser bundle.
    fn python_alert_handlers(code: &str) -> Option<String> {
        use std::fmt::Write;
        if !code.contains("alert") {
            return None;
        }
        let mut js = String::new();
        let mut lines = code
            .lines()
            .filter(|line| {
                let s = line.trim_start();
                !s.is_empty() && !s.starts_with('#')
            })
            .peekable();
        while let Some(line) = lines.next() {
            let header = line
                .trim()
                .strip_prefix("def ")?
                .strip_suffix(':')?
                .trim_end();
            let (name, args) = header.strip_suffix(')')?.split_once('(')?;
            let (name, param) = (name.trim(), args.trim());
            if !Self::client_binding(name) || (!param.is_empty() && !Self::client_binding(param)) {
                return None;
            }
            writeln!(js, "function {name}({param}) {{").ok()?;
            let mut emitted = false;
            while let Some(raw) = lines.next_if(|s| !s.trim_start().starts_with("def ")) {
                if !raw.starts_with([' ', '\t']) {
                    return None;
                }
                let call = raw.trim();
                let expr = call
                    .strip_suffix(';')
                    .unwrap_or(call)
                    .trim_end()
                    .strip_prefix("alert")?
                    .trim_start()
                    .strip_prefix('(')?
                    .strip_suffix(')')?
                    .trim();
                if !Self::alert_expression(expr, param) {
                    return None;
                }
                writeln!(js, "  window.alert({expr});").ok()?;
                emitted = true;
            }
            if !emitted {
                return None;
            }
            js.push_str("}\n");
        }
        (!js.is_empty()).then_some(js)
    }

    fn client_binding(name: &str) -> bool {
        const RESERVED: &str = "alert window arguments eval await break case catch class const continue debugger default delete do else enum export extends false finally for function if implements import in instanceof interface let new null package private protected public return static super switch this throw true try typeof var void while with yield";
        name.is_ascii()
            && Self::is_valid_ident(name)
            && !RESERVED.split_ascii_whitespace().any(|s| s == name)
    }

    // A sum of quoted strings and the optional parameter is valid in both
    // languages. Scan complete tokens so quoted '+' and ')' stay literal.
    fn alert_expression(mut expr: &str, param: &str) -> bool {
        loop {
            if let Some((end, _)) = Self::scan_quoted_string(expr) {
                let mut chars = expr[1..end].chars();
                while let Some(ch) = chars.next() {
                    if ch == '\\'
                        && !matches!(
                            chars.next(),
                            Some('\\' | '\'' | '"' | 'n' | 'r' | 't' | 'b' | 'f' | 'v')
                        )
                    {
                        return false;
                    }
                }
                expr = &expr[end + 1..];
            } else if !param.is_empty() && expr.starts_with(param) {
                expr = &expr[param.len()..];
            } else {
                return false;
            }
            let rest = expr.trim_start();
            if rest.is_empty() {
                return true;
            }
            let Some(next) = rest.strip_prefix('+') else {
                return false;
            };
            expr = next.trim_start();
        }
    }

    #[inline]
    fn scan_quoted_string(s: &str) -> Option<(usize, u8)> {
        let bytes = s.as_bytes();
        let quote = *bytes.first()?;
        if quote != b'"' && quote != b'\'' {
            return None;
        }
        let mut i = 1usize;
        while i < bytes.len() {
            let b = bytes[i];
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == quote {
                return Some((i, quote));
            }
            i += 1;
        }
        None
    }

    fn normalize_safe_literal(raw: &str, js: bool) -> Option<(String, String)> {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return None;
        }
        if trimmed == "True" || trimmed == "true" {
            return Some(("true".to_string(), "bool".to_string()));
        }
        if trimmed == "False" || trimmed == "false" {
            return Some(("false".to_string(), "bool".to_string()));
        }
        if trimmed == "None" || trimmed == "null" {
            return Some(("null".to_string(), "any".to_string()));
        }
        let tb = trimmed.as_bytes();
        if tb[0] == b'"' || tb[0] == b'\'' {
            if let Some((end_idx, quote)) = Self::scan_quoted_string(trimmed) {
                if end_idx + 1 == trimmed.len() {
                    let inner = &trimmed[1..end_idx];
                    if inner.as_bytes().iter().any(|&b| b == b'\n' || b == b'\r') {
                        return None;
                    }
                    if quote == b'\'' {
                        let mut out = String::with_capacity(inner.len() + 4);
                        out.push('"');
                        let converted = inner.replace("\\'", "'");
                        for ch in converted.chars() {
                            if ch == '"' {
                                out.push_str("\\\"");
                            } else {
                                out.push(ch);
                            }
                        }
                        out.push('"');
                        return Some((out, "string".to_string()));
                    } else {
                        return Some((trimmed.to_string(), "string".to_string()));
                    }
                }
            }
            return None;
        }
        if tb
            .iter()
            .all(|&b| b.is_ascii_digit() || b == b'-' || b == b'.')
            && trimmed.parse::<f64>().ok().is_some_and(|n| n.is_finite())
        {
            let type_name = if tb.contains(&b'.') { "f32" } else { "i32" };
            return Some((trimmed.to_string(), type_name.to_string()));
        }
        if tb[0] == b'[' && tb[tb.len() - 1] == b']' {
            let inner = trimmed[1..trimmed.len() - 1].trim();
            if inner.is_empty() {
                return Some(("[]".to_string(), "list".to_string()));
            }
            let items = Self::split_top_level_comma(inner)?;
            let mut out = String::with_capacity(trimmed.len() + 4);
            out.push('[');
            for (idx, item) in items.iter().enumerate() {
                let (norm, _) = Self::normalize_safe_literal(item, js)?;
                if idx > 0 {
                    out.push_str(", ");
                }
                out.push_str(&norm);
            }
            out.push(']');
            return Some((out, "list".to_string()));
        }
        if tb[0] == b'{' && tb[tb.len() - 1] == b'}' {
            let inner = trimmed[1..trimmed.len() - 1].trim();
            if inner.is_empty() {
                return Some(("{}".to_string(), "dict".to_string()));
            }
            let pairs = Self::split_top_level_comma(inner)?;
            let mut out = String::with_capacity(trimmed.len() + 4);
            out.push('{');
            for (idx, pair) in pairs.iter().enumerate() {
                let colon = Self::find_top_level_colon(pair)?;
                let key = pair[..colon].trim();
                let (k_norm, k_ty) = if js && Self::is_valid_ident(key) {
                    (format!("\"{}\"", key), "string".to_string())
                } else {
                    Self::normalize_safe_literal(key, js)?
                };
                if k_ty != "string" {
                    return None;
                }
                let (v_norm, _) = Self::normalize_safe_literal(&pair[colon + 1..], js)?;
                if idx > 0 {
                    out.push_str(", ");
                }
                out.push_str(&k_norm);
                out.push_str(": ");
                out.push_str(&v_norm);
            }
            out.push('}');
            return Some((out, "dict".to_string()));
        }
        None
    }

    fn split_top_level_comma(s: &str) -> Option<Vec<&str>> {
        let bytes = s.as_bytes();
        let mut parts = Vec::new();
        let mut depth = 0usize;
        let mut in_quote: Option<u8> = None;
        let mut escaped = false;
        let mut start = 0usize;

        for (idx, &b) in bytes.iter().enumerate() {
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == q {
                    in_quote = None;
                }
            } else {
                match b {
                    b'"' | b'\'' => in_quote = Some(b),
                    b'[' | b'{' | b'(' => depth += 1,
                    b']' | b'}' | b')' => depth = depth.checked_sub(1)?,
                    b',' if depth == 0 => {
                        let piece = s[start..idx].trim();
                        if !piece.is_empty() {
                            parts.push(piece);
                        }
                        start = idx + 1;
                    }
                    _ => {}
                }
            }
        }
        if depth != 0 || in_quote.is_some() {
            return None;
        }
        let tail = s[start..].trim();
        if !tail.is_empty() {
            parts.push(tail);
        }
        Some(parts)
    }

    #[inline]
    fn find_top_level_colon(s: &str) -> Option<usize> {
        let bytes = s.as_bytes();
        let mut in_quote: Option<u8> = None;
        let mut escaped = false;
        for (idx, &b) in bytes.iter().enumerate() {
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == q {
                    in_quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                in_quote = Some(b);
            } else if b == b':' {
                return Some(idx);
            }
        }
        None
    }

    #[inline]
    fn is_valid_ident(name: &str) -> bool {
        let bytes = name.as_bytes();
        !bytes.is_empty()
            && is_ident_start(bytes[0])
            && bytes[1..].iter().all(|&b| is_ident_cont(b))
    }

    fn normalize_event_attr(attr_name: &str) -> Option<(String, Vec<String>)> {
        let mut parts = attr_name.split('|');
        let base_raw = parts.next()?;
        let modifiers: Vec<String> = parts
            .filter(|m| !m.is_empty())
            .map(|m| m.to_string())
            .collect();

        let base = if let Some(rest) = base_raw.strip_prefix("on:") {
            rest
        } else if let Some(rest) = base_raw.strip_prefix("on") {
            if matches!(
                rest,
                "click"
                    | "input"
                    | "change"
                    | "submit"
                    | "keydown"
                    | "keyup"
                    | "focus"
                    | "blur"
                    | "mouseenter"
                    | "mouseleave"
            ) {
                rest
            } else {
                return None;
            }
        } else {
            base_raw
        };

        if matches!(
            base,
            "click"
                | "input"
                | "change"
                | "submit"
                | "keydown"
                | "keyup"
                | "focus"
                | "blur"
                | "mouseenter"
                | "mouseleave"
        ) {
            Some((base.to_string(), modifiers))
        } else {
            None
        }
    }

    #[inline]
    fn count_braces_in_line(line: &str) -> i32 {
        let bytes = line.as_bytes();
        if !bytes.iter().any(|&b| b == b'{' || b == b'}') {
            return 0;
        }
        let mut delta = 0i32;
        let mut in_q: Option<u8> = None;
        let mut esc = false;
        for &b in bytes {
            if let Some(q) = in_q {
                if esc {
                    esc = false;
                } else if b == b'\\' {
                    esc = true;
                } else if b == q {
                    in_q = None;
                }
            } else if matches!(b, b'"' | b'\'' | b'`') {
                in_q = Some(b);
            } else if b == b'{' {
                delta += 1;
            } else if b == b'}' {
                delta -= 1;
            }
        }
        delta
    }

    #[allow(clippy::too_many_arguments)]
    fn extract_script_declarations(
        imports: &mut Vec<ComponentImport>,
        props: &mut Vec<PropDecl>,
        states: &mut Vec<StateVar>,
        derived: &mut Vec<DerivedVar>,
        effects: &mut Vec<ReactiveEffect>,
        seen_imports: &mut FastSet<String>,
        seen_props: &mut FastSet<String>,
        seen_states: &mut FastSet<String>,
        script: &ScriptBlock,
    ) {
        let lines: Vec<&str> = script.code.lines().collect();
        let mut idx = 0usize;
        let mut brace_depth = 0i32;

        while idx < lines.len() {
            let line_offset = idx;
            let raw_line = lines[idx];
            idx += 1;

            if brace_depth > 0 {
                brace_depth += Self::count_braces_in_line(raw_line);
                if brace_depth < 0 {
                    brace_depth = 0;
                }
                continue;
            }

            if raw_line.is_empty() || raw_line.starts_with(' ') || raw_line.starts_with('\t') {
                brace_depth += Self::count_braces_in_line(raw_line);
                continue;
            }
            let line = raw_line.trim();

            if script.lang == ScriptLang::Js {
                if let Some(after_imp) = line.strip_prefix("import ") {
                    let clean_imp = after_imp.trim_end_matches(';').trim();
                    if let Some(from_idx) = clean_imp.find(" from ") {
                        let name = clean_imp[..from_idx].trim();
                        let path_raw = clean_imp[from_idx + 6..].trim();
                        let path = path_raw.trim_matches('\'').trim_matches('"');
                        if Self::is_valid_ident(name)
                            && path.ends_with(".zvelte")
                            && !seen_imports.contains(name)
                        {
                            seen_imports.insert(name.to_string());
                            imports.push(ComponentImport {
                                name: name.to_string(),
                                path: path.to_string(),
                                line: script.line + line_offset,
                            });
                        }
                    }
                    continue;
                }

                if let Some(after_exp) = line.strip_prefix("export let ") {
                    let clean_prop = after_exp.trim_end_matches(';').trim();
                    if let Some(eq_idx) = clean_prop.find('=') {
                        let lhs = clean_prop[..eq_idx].split(':').next().unwrap_or("").trim();
                        let rhs = clean_prop[eq_idx + 1..].trim();
                        if Self::is_valid_ident(lhs) && !seen_props.contains(lhs) {
                            seen_props.insert(lhs.to_string());
                            props.push(PropDecl {
                                name: lhs.to_string(),
                                default_value: if rhs.is_empty() {
                                    None
                                } else {
                                    Some(rhs.to_string())
                                },
                                line: script.line + line_offset,
                            });
                        }
                    } else {
                        let lhs = clean_prop.split(':').next().unwrap_or("").trim();
                        if Self::is_valid_ident(lhs) && !seen_props.contains(lhs) {
                            seen_props.insert(lhs.to_string());
                            props.push(PropDecl {
                                name: lhs.to_string(),
                                default_value: None,
                                line: script.line + line_offset,
                            });
                        }
                    }
                    continue;
                }

                if line.contains("$props()") {
                    let clean_p = line.trim_end_matches(';').trim();
                    if let (Some(lb), Some(rb)) = (clean_p.find('{'), clean_p.find('}')) {
                        if lb < rb {
                            let inner = &clean_p[lb + 1..rb];
                            if let Some(items) = Self::split_top_level_comma(inner) {
                                for item in items {
                                    if let Some(eq_idx) = item.find('=') {
                                        let lhs = item[..eq_idx].trim();
                                        let rhs = item[eq_idx + 1..].trim();
                                        if Self::is_valid_ident(lhs) && !seen_props.contains(lhs) {
                                            seen_props.insert(lhs.to_string());
                                            props.push(PropDecl {
                                                name: lhs.to_string(),
                                                default_value: Some(rhs.to_string()),
                                                line: script.line + line_offset,
                                            });
                                        }
                                    } else if Self::is_valid_ident(item)
                                        && !seen_props.contains(item)
                                    {
                                        seen_props.insert(item.to_string());
                                        props.push(PropDecl {
                                            name: item.to_string(),
                                            default_value: None,
                                            line: script.line + line_offset,
                                        });
                                    }
                                }
                            }
                            continue;
                        }
                    }
                }

                if line.starts_with("onMount(")
                    || line.starts_with("onDestroy(")
                    || line.starts_with("$effect(")
                {
                    brace_depth += Self::count_braces_in_line(raw_line);
                    continue;
                }
            }

            if line.is_empty()
                || line.starts_with('#')
                || line.starts_with("//")
                || line.starts_with("/*")
                || line.starts_with("import ")
                || line.starts_with("from ")
                || line.starts_with("def ")
                || line.starts_with("async def ")
                || line.starts_with("class ")
                || line.starts_with("pub ")
                || line.starts_with("fn ")
                || line.starts_with("return ")
                || line.starts_with("use ")
                || line.starts_with("extern ")
            {
                brace_depth += Self::count_braces_in_line(raw_line);
                continue;
            }

            if script.lang == ScriptLang::Js {
                if let Some(after_label) = line.strip_prefix("$:") {
                    let after_trim = after_label.trim();
                    let mut is_derived_assign = false;
                    let clean_stmt = after_trim.trim_end_matches(';').trim();
                    if !after_trim.starts_with('{')
                        && !after_trim.starts_with("if")
                        && !after_trim.starts_with("for")
                    {
                        if let Some(eq_idx) = clean_stmt.find('=') {
                            let prev = eq_idx
                                .checked_sub(1)
                                .and_then(|i| clean_stmt.as_bytes().get(i).copied());
                            let next = clean_stmt.as_bytes().get(eq_idx + 1).copied();
                            if !prev.is_some_and(|p| {
                                matches!(
                                    p,
                                    b'=' | b'+' | b'-' | b'*' | b'/' | b'<' | b'>' | b'!'
                                )
                            }) && next != Some(b'=')
                            {
                                let lhs = clean_stmt[..eq_idx].trim();
                                let rhs = clean_stmt[eq_idx + 1..].trim();
                                if Self::is_valid_ident(lhs) && !rhs.is_empty() {
                                    is_derived_assign = true;
                                    if let Some(existing) =
                                        derived.iter_mut().find(|d| d.name == lhs)
                                    {
                                        existing.expression = rhs.to_string();
                                    } else {
                                        derived.push(DerivedVar {
                                            name: lhs.to_string(),
                                            expression: rhs.to_string(),
                                            line: script.line + line_offset,
                                        });
                                    }
                                }
                            }
                        }
                    }

                    if !is_derived_assign && !after_trim.is_empty() {
                        let mut eff_code = after_trim.to_string();
                        let mut eff_depth = Self::count_braces_in_line(after_trim);
                        while eff_depth > 0 && idx < lines.len() {
                            let next_line = lines[idx];
                            idx += 1;
                            eff_code.push('\n');
                            eff_code.push_str(next_line);
                            eff_depth += Self::count_braces_in_line(next_line);
                        }
                        effects.push(ReactiveEffect {
                            code: eff_code,
                            line: script.line + line_offset,
                        });
                    }
                    continue;
                }
            }

            brace_depth += Self::count_braces_in_line(raw_line);
            if brace_depth > 0 {
                continue;
            }

            let mut clean_line = line;
            if script.lang == ScriptLang::Js {
                if let Some(stripped) = clean_line.strip_prefix("let ") {
                    clean_line = stripped.trim();
                } else if let Some(stripped) = clean_line.strip_prefix("var ") {
                    clean_line = stripped.trim();
                } else if let Some(stripped) = clean_line.strip_prefix("const ") {
                    clean_line = stripped.trim();
                }
            } else if script.lang == ScriptLang::Rust {
                if let Some(stripped) = clean_line.strip_prefix("let mut ") {
                    clean_line = stripped.trim();
                } else if let Some(stripped) = clean_line.strip_prefix("let ") {
                    clean_line = stripped.trim();
                } else if let Some(stripped) = clean_line.strip_prefix("const ") {
                    clean_line = stripped.trim();
                } else if let Some(stripped) = clean_line.strip_prefix("static ") {
                    clean_line = stripped.trim();
                }
            }

            let eq_idx = match clean_line.find('=') {
                Some(idx) => idx,
                None => continue,
            };

            let clb = clean_line.as_bytes();
            if eq_idx > 0
                && matches!(
                    clb[eq_idx - 1],
                    b'=' | b'+' | b'-' | b'*' | b'/' | b'<' | b'>' | b'!'
                )
            {
                continue;
            }
            if eq_idx + 1 < clb.len() && clb[eq_idx + 1] == b'=' {
                continue;
            }

            let mut raw_lhs = clean_line[..eq_idx].trim();
            let raw_rhs = clean_line[eq_idx + 1..]
                .trim()
                .trim_end_matches(';')
                .trim();

            if let Some(colon_idx) = raw_lhs.find(':') {
                raw_lhs = raw_lhs[..colon_idx].trim();
            }

            if !Self::is_valid_ident(raw_lhs) {
                continue;
            }

            let (initial_val, type_name) = match Self::normalize_safe_literal(raw_rhs, script.lang == ScriptLang::Js) {
                Some(pair) => pair,
                None => continue,
            };

            if !seen_states.contains(raw_lhs) {
                seen_states.insert(raw_lhs.to_string());
                states.push(StateVar {
                    name: raw_lhs.to_string(),
                    type_name,
                    initial_value: initial_val,
                    line: script.line,
                });
            }
        }
    }

    fn parse_state_block(&mut self) -> Result<Vec<StateVar>, ParseError> {
        self.consume_ascii_prefix(b"<state>");
        if let Some(rel) = self.source[self.pos..].find("</state>") {
            let body = &self.source[self.pos..self.pos + rel];
            self.advance_slice_bytes(rel + 8);
            let end_line = self.line;
            let mut states = Vec::new();
            for line in body.lines() {
                let trimmed = line.trim();
                if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                    continue;
                }
                let colon_idx = trimmed
                    .find(':')
                    .ok_or_else(|| ParseError::InvalidStateDeclaration(trimmed.to_string()))?;
                let eq_idx = trimmed
                    .find('=')
                    .ok_or_else(|| ParseError::InvalidStateDeclaration(trimmed.to_string()))?;
                if colon_idx >= eq_idx {
                    return Err(ParseError::InvalidStateDeclaration(trimmed.to_string()));
                }

                let name = trimmed[..colon_idx].trim().to_string();
                let type_name = trimmed[colon_idx + 1..eq_idx].trim().to_string();
                let initial_value = trimmed[eq_idx + 1..]
                    .trim()
                    .trim_end_matches(';')
                    .trim()
                    .to_string();

                states.push(StateVar {
                    name,
                    type_name,
                    initial_value,
                    line: end_line,
                });
            }
            Ok(states)
        } else {
            Err(ParseError::UnterminatedState)
        }
    }

    fn parse_style_block(&mut self) -> Result<&'a str, ParseError> {
        self.consume_ascii_prefix(b"<style");
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.advance();
            if b == b'>' {
                break;
            }
        }
        if let Some(rel) = self.source[self.pos..].find("</style>") {
            let body = self.source[self.pos..self.pos + rel].trim();
            self.advance_slice_bytes(rel + 8);
            Ok(body)
        } else {
            Err(ParseError::UnterminatedStyle)
        }
    }

    fn parse_element(&mut self) -> Result<Node, ParseError> {
        let start_line = self.line;
        self.advance(); // consume '<'

        let tag_start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if is_ws(b) || b == b'>' || b == b'/' {
                break;
            }
            self.advance();
        }
        let tag_str = &self.source[tag_start..self.pos];
        if tag_str.is_empty() {
            return Err(ParseError::InvalidTag(String::new()));
        }

        let mut attributes = Vec::new();
        let mut events = Vec::new();
        let mut bindings = Vec::new();
        let mut actions = Vec::new();
        let mut transitions = Vec::new();

        while self.pos < self.bytes.len()
            && self.bytes[self.pos] != b'>'
            && !self.starts_with(b"/>")
        {
            self.skip_whitespace();
            if self.pos >= self.bytes.len()
                || self.bytes[self.pos] == b'>'
                || self.starts_with(b"/>")
            {
                break;
            }

            let an_start = self.pos;
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'=' || is_ws(b) || b == b'>' || (b == b'/' && self.starts_with(b"/>")) {
                    break;
                }
                self.advance();
            }
            let attr_name = &self.source[an_start..self.pos];

            self.skip_whitespace();
            if self.peek() == Some(b'=') {
                self.advance();
                self.skip_whitespace();

                if self.peek() == Some(b'{') {
                    let expr = self.read_braced_expression()?;

                    if let Some(prop) = attr_name.strip_prefix("bind:") {
                        bindings.push(Binding {
                            property: prop.to_string(),
                            variable: expr.to_string(),
                            line: start_line,
                        });
                    } else if let Some(act_raw) = attr_name.strip_prefix("use:") {
                        let act_name = act_raw.split('|').next().unwrap_or(act_raw).trim();
                        actions.push(ActionBinding {
                            name: act_name.to_string(),
                            param: if expr.is_empty() {
                                None
                            } else {
                                Some(expr.to_string())
                            },
                            line: start_line,
                        });
                    } else if let Some((dir, kind)) = Self::parse_transition_attr(attr_name) {
                        transitions.push(TransitionBinding {
                            kind,
                            direction: dir.to_string(),
                            params: if expr.is_empty() {
                                None
                            } else {
                                Some(expr.to_string())
                            },
                            line: start_line,
                        });
                    } else if let Some((event_name, modifiers)) =
                        Self::normalize_event_attr(attr_name)
                    {
                        events.push(EventBinding {
                            event_name,
                            expression: expr.to_string(),
                            modifiers,
                            line: start_line,
                        });
                    } else {
                        let mut val = String::with_capacity(expr.len() + 2);
                        val.push('{');
                        val.push_str(expr);
                        val.push('}');
                        attributes.push(Attribute {
                            name: attr_name.to_string(),
                            value: val,
                        });
                    }
                } else if matches!(self.peek(), Some(b'"') | Some(b'\'')) {
                    let quote = self.advance().unwrap();
                    let val_start = self.pos;
                    while self.pos < self.bytes.len() && self.bytes[self.pos] != quote {
                        self.advance();
                    }
                    let val = &self.source[val_start..self.pos];
                    if self.peek() == Some(quote) {
                        self.advance();
                    }
                    attributes.push(Attribute {
                        name: attr_name.to_string(),
                        value: val.to_string(),
                    });
                }
            } else if let Some(act_raw) = attr_name.strip_prefix("use:") {
                let act_name = act_raw.split('|').next().unwrap_or(act_raw).trim();
                actions.push(ActionBinding {
                    name: act_name.to_string(),
                    param: None,
                    line: start_line,
                });
            } else if let Some((dir, kind)) = Self::parse_transition_attr(attr_name) {
                transitions.push(TransitionBinding {
                    kind,
                    direction: dir.to_string(),
                    params: None,
                    line: start_line,
                });
            } else {
                attributes.push(Attribute {
                    name: attr_name.to_string(),
                    value: String::new(),
                });
            }
        }

        let is_self_closing = if self.starts_with(b"/>") {
            self.consume_ascii_prefix(b"/>");
            true
        } else if self.peek() == Some(b'>') {
            self.advance();
            matches!(
                tag_str,
                "input"
                    | "img"
                    | "br"
                    | "hr"
                    | "meta"
                    | "link"
                    | "source"
                    | "track"
                    | "wbr"
                    | "col"
                    | "embed"
                    | "param"
                    | "area"
                    | "base"
            )
        } else {
            false
        };

        let node_type = if tag_str == "slot" {
            NodeType::Slot
        } else {
            NodeType::Element
        };
        let slot_name = if node_type == NodeType::Slot {
            attributes
                .iter()
                .find(|a| a.name == "name")
                .map(|a| a.value.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };

        if is_self_closing {
            return Ok(Node {
                node_type,
                tag: tag_str.to_string(),
                attributes,
                events,
                bindings,
                actions,
                transitions,
                children: Vec::new(),
                content: slot_name,
                line: start_line,
                ..Default::default()
            });
        }

        let mut children = Vec::new();
        while self.pos < self.bytes.len() {
            if self.starts_with_closing_tag(tag_str) {
                self.pos += tag_str.len() + 3;
                self.col += tag_str.len() + 3;
                return Ok(Node {
                    node_type,
                    tag: tag_str.to_string(),
                    attributes,
                    events,
                    bindings,
                    actions,
                    transitions,
                    children,
                    content: slot_name,
                    line: start_line,
                    ..Default::default()
                });
            } else if self.starts_with(b"</") {
                self.pos += 2;
                self.col += 2;
                let found_start = self.pos;
                while self.pos < self.bytes.len() && self.bytes[self.pos] != b'>' {
                    self.advance();
                }
                let found = self.source[found_start..self.pos].to_string();
                if self.peek() == Some(b'>') {
                    self.advance();
                }
                return Err(ParseError::MismatchedTag {
                    expected: tag_str.to_string(),
                    found,
                });
            } else if let Some(node) = self.parse_template_child(ParseError::UnexpectedEOF)? {
                children.push(node);
            }
        }

        Err(ParseError::UnexpectedEOF)
    }

    fn parse_transition_attr(attr_name: &str) -> Option<(&'static str, String)> {
        let (dir, rest) = if let Some(r) = attr_name.strip_prefix("transition:") {
            ("both", r)
        } else if let Some(r) = attr_name.strip_prefix("in:") {
            ("in", r)
        } else if let Some(r) = attr_name.strip_prefix("out:") {
            ("out", r)
        } else {
            return None;
        };
        let kind = rest.split('|').next().unwrap_or(rest).trim();
        if kind.is_empty() {
            None
        } else {
            Some((dir, kind.to_string()))
        }
    }

    fn parse_template_child(
        &mut self,
        block_close_err: ParseError,
    ) -> Result<Option<Node>, ParseError> {
        if self.starts_with(b"<!--") {
            self.skip_html_comment()?;
            Ok(None)
        } else if self.starts_with(b"{#if") {
            Ok(Some(self.parse_if_block()?))
        } else if self.starts_with(b"{#each") {
            Ok(Some(self.parse_each_block()?))
        } else if self.starts_with(b"{#await") {
            Ok(Some(self.parse_await_block()?))
        } else if self.starts_with(b"{@html") {
            Ok(Some(self.parse_raw_html()?))
        } else if self.peek() == Some(b'<') {
            Ok(Some(self.parse_element()?))
        } else if self.peek() == Some(b'{')
            && !self.starts_with(b"{/")
            && !self.starts_with(b"{:")
        {
            Ok(Some(self.parse_interpolation()?))
        } else if self.peek() == Some(b'{') {
            Err(block_close_err)
        } else {
            let text = self.parse_text();
            if text.is_empty() {
                Ok(None)
            } else {
                Ok(Some(Node {
                    node_type: NodeType::Text,
                    content: text.to_string(),
                    line: self.line,
                    ..Default::default()
                }))
            }
        }
    }

    fn parse_raw_html(&mut self) -> Result<Node, ParseError> {
        let line = self.line;
        let full = self.read_braced_expression()?;
        let expr = full
            .strip_prefix("@html")
            .unwrap_or(full)
            .trim()
            .to_string();
        Ok(Node {
            node_type: NodeType::RawHtml,
            content: expr,
            line,
            ..Default::default()
        })
    }

    fn read_braced_expression(&mut self) -> Result<&'a str, ParseError> {
        self.advance(); // consume opening '{'
        let start = self.pos;
        let mut depth = 1usize;
        let mut in_quote: Option<u8> = None;
        let mut escaped = false;

        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if b == b'\\' {
                    escaped = true;
                } else if b == q {
                    in_quote = None;
                }
            } else {
                match b {
                    b'"' | b'\'' | b'`' => in_quote = Some(b),
                    b'{' => depth += 1,
                    b'}' => {
                        depth -= 1;
                        if depth == 0 {
                            let end = self.pos;
                            self.advance();
                            return Ok(self.source[start..end].trim());
                        }
                    }
                    _ => {}
                }
            }
            self.advance();
        }

        Err(ParseError::UnexpectedEOF)
    }

    fn parse_interpolation(&mut self) -> Result<Node, ParseError> {
        let line = self.line;
        let expr = self.read_braced_expression()?;
        Ok(Node {
            node_type: NodeType::DynamicText,
            content: expr.to_string(),
            line,
            ..Default::default()
        })
    }

    fn parse_if_block(&mut self) -> Result<Node, ParseError> {
        let start_line = self.line;
        self.consume_ascii_prefix(b"{#if");
        self.parse_if_branch(start_line)
    }

    fn parse_if_branch(&mut self, start_line: usize) -> Result<Node, ParseError> {
        self.skip_whitespace();

        let cond_start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'}' {
            self.advance();
        }
        let condition = self.source[cond_start..self.pos].trim().to_string();
        if self.peek() == Some(b'}') {
            self.advance();
        }

        let mut consequent = Vec::new();
        let mut alternate = Vec::new();
        let mut in_else = false;

        while self.pos < self.bytes.len() {
            if self.starts_with(b"{/if}") {
                self.consume_ascii_prefix(b"{/if}");
                return Ok(Node {
                    node_type: NodeType::IfBlock,
                    condition: Some(condition),
                    consequent,
                    alternate,
                    line: start_line,
                    ..Default::default()
                });
            } else if self.starts_with(b"{:else if") {
                if in_else {
                    return Err(ParseError::UnterminatedIfBlock);
                }
                let branch_line = self.line;
                self.consume_ascii_prefix(b"{:else if");
                let nested_if = self.parse_if_branch(branch_line)?;
                alternate.push(nested_if);
                return Ok(Node {
                    node_type: NodeType::IfBlock,
                    condition: Some(condition),
                    consequent,
                    alternate,
                    line: start_line,
                    ..Default::default()
                });
            } else if self.starts_with(b"{:else}") {
                self.consume_ascii_prefix(b"{:else}");
                in_else = true;
            } else if self.starts_with(b"</") {
                return Err(ParseError::UnterminatedIfBlock);
            } else if let Some(sub) = self.parse_template_child(ParseError::UnterminatedIfBlock)? {
                if in_else {
                    alternate.push(sub);
                } else {
                    consequent.push(sub);
                }
            }
        }

        Err(ParseError::UnterminatedIfBlock)
    }

    fn parse_each_block(&mut self) -> Result<Node, ParseError> {
        let start_line = self.line;
        self.consume_ascii_prefix(b"{#each");
        self.skip_whitespace();

        let header_start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos] != b'}' {
            self.advance();
        }
        let header = &self.source[header_start..self.pos];
        if self.peek() == Some(b'}') {
            self.advance();
        }

        let as_idx = header
            .find(" as ")
            .ok_or_else(|| ParseError::InvalidEachSyntax(header.to_string()))?;
        let collection = header[..as_idx].trim().to_string();
        let rest = header[as_idx + 4..].trim();

        let (binding_part, key_name) = if let Some(paren_idx) = rest.find('(') {
            let b = rest[..paren_idx].trim();
            let key = rest[paren_idx + 1..].trim_end().strip_suffix(')')
                .map(str::trim).filter(|k| !k.is_empty())
                .ok_or_else(|| ParseError::InvalidEachSyntax(header.to_string()))?.to_string();
            (b, Some(key))
        } else {
            (rest, None)
        };

        let (item_name, index_name) = if let Some(comma_idx) = binding_part.find(',') {
            let item = binding_part[..comma_idx].trim().to_string();
            let idx = binding_part[comma_idx + 1..].trim();
            (
                item,
                if idx.is_empty() {
                    None
                } else {
                    Some(idx.to_string())
                },
            )
        } else {
            (binding_part.to_string(), None)
        };

        let mut children = Vec::new();
        while self.pos < self.bytes.len() {
            if self.starts_with(b"{/each}") {
                self.consume_ascii_prefix(b"{/each}");
                return Ok(Node {
                    node_type: NodeType::EachBlock,
                    collection: Some(collection),
                    item_name: Some(item_name),
                    index_name,
                    key_name,
                    children,
                    line: start_line,
                    ..Default::default()
                });
            } else if self.starts_with(b"</") {
                return Err(ParseError::UnterminatedEachBlock);
            } else if let Some(sub) =
                self.parse_template_child(ParseError::UnterminatedEachBlock)?
            {
                children.push(sub);
            }
        }

        Err(ParseError::UnterminatedEachBlock)
    }

    fn read_tag_header(&mut self) -> Result<&'a str, ParseError> {
        let start = self.pos;
        let mut depth = 1usize;
        let mut in_q: Option<u8> = None;
        let mut esc = false;

        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if let Some(q) = in_q {
                if esc {
                    esc = false;
                } else if b == b'\\' {
                    esc = true;
                } else if b == q {
                    in_q = None;
                }
            } else if matches!(b, b'"' | b'\'' | b'`') {
                in_q = Some(b);
            } else if b == b'{' {
                depth += 1;
            } else if b == b'}' {
                depth -= 1;
                if depth == 0 {
                    let end = self.pos;
                    self.advance();
                    return Ok(&self.source[start..end]);
                }
            }
            self.advance();
        }
        Err(ParseError::UnterminatedAwaitBlock)
    }

    fn parse_await_block(&mut self) -> Result<Node, ParseError> {
        #[derive(PartialEq)]
        enum AwaitSection {
            Pending,
            Then,
            Catch,
        }

        let start_line = self.line;
        self.consume_ascii_prefix(b"{#await");
        let header_raw = self.read_tag_header()?;
        let header = header_raw.trim();
        if header.is_empty() {
            return Err(ParseError::InvalidAwaitSyntax(header_raw.to_string()));
        }

        let (await_expr, mut then_binding, mut section) =
            if let Some(t_idx) = header.rfind(" then ") {
                let lhs = header[..t_idx].trim().to_string();
                let rhs = header[t_idx + 6..].trim().to_string();
                if lhs.is_empty() || !Self::is_valid_ident(&rhs) {
                    return Err(ParseError::InvalidAwaitSyntax(header_raw.to_string()));
                }
                (lhs, Some(rhs), AwaitSection::Then)
            } else {
                (header.to_string(), None, AwaitSection::Pending)
            };

        let mut catch_binding: Option<String> = None;
        let mut pending = Vec::new();
        let mut then_nodes = Vec::new();
        let mut catch_nodes = Vec::new();

        while self.pos < self.bytes.len() {
            if self.starts_with(b"{/await}") {
                self.consume_ascii_prefix(b"{/await}");
                return Ok(Node {
                    node_type: NodeType::AwaitBlock,
                    await_expr: Some(await_expr),
                    then_binding,
                    catch_binding,
                    children: pending,
                    consequent: then_nodes,
                    alternate: catch_nodes,
                    line: start_line,
                    ..Default::default()
                });
            } else if self.starts_with(b"{:then") {
                if section == AwaitSection::Catch {
                    return Err(ParseError::InvalidAwaitSyntax(
                        "unexpected {:then} after {:catch}".to_string(),
                    ));
                }
                self.consume_ascii_prefix(b"{:then");
                let h = self.read_tag_header()?;
                let b = h.trim();
                if !b.is_empty() {
                    if !Self::is_valid_ident(b) {
                        return Err(ParseError::InvalidAwaitSyntax(b.to_string()));
                    }
                    then_binding = Some(b.to_string());
                }
                section = AwaitSection::Then;
            } else if self.starts_with(b"{:catch") {
                self.consume_ascii_prefix(b"{:catch");
                let h = self.read_tag_header()?;
                let b = h.trim();
                if !b.is_empty() {
                    if !Self::is_valid_ident(b) {
                        return Err(ParseError::InvalidAwaitSyntax(b.to_string()));
                    }
                    catch_binding = Some(b.to_string());
                }
                section = AwaitSection::Catch;
            } else if self.starts_with(b"</") {
                return Err(ParseError::UnterminatedAwaitBlock);
            } else if let Some(sub) =
                self.parse_template_child(ParseError::UnterminatedAwaitBlock)?
            {
                match section {
                    AwaitSection::Pending => pending.push(sub),
                    AwaitSection::Then => then_nodes.push(sub),
                    AwaitSection::Catch => catch_nodes.push(sub),
                }
            }
        }

        Err(ParseError::UnterminatedAwaitBlock)
    }

    #[inline]
    fn parse_text(&mut self) -> &'a str {
        let start = self.pos;
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'<' || b == b'{' {
                break;
            }
            self.advance();
        }
        &self.source[start..self.pos]
    }
}

pub fn parse_component(source: &str) -> Result<Component, ParseError> {
    let mut parser = Parser::new(source);
    parser.parse()
}
