use super::ast::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParseError {
    UnexpectedEOF,
    InvalidTag(String),
    MismatchedTag { expected: String, found: String },
    UnterminatedScript,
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
                write!(f, "mismatched closing tag: expected '</{}>', found '</{}>'", expected, found)
            }
            ParseError::UnterminatedScript => write!(f, "unterminated <script> block"),
            ParseError::UnterminatedState => write!(f, "unterminated <state> block"),
            ParseError::UnterminatedStyle => write!(f, "unterminated <style> block"),
            ParseError::InvalidStateDeclaration(line) => write!(f, "invalid state declaration: '{}'", line),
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

pub struct Parser<'a> {
    _source: &'a str,
    chars: Vec<char>,
    pos: usize,
    line: usize,
    col: usize,
}

impl<'a> Parser<'a> {
    pub fn new(source: &'a str) -> Self {
        Self {
            _source: source,
            chars: source.chars().collect(),
            pos: 0,
            line: 1,
            col: 1,
        }
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn advance(&mut self) -> Option<char> {
        if let Some(c) = self.peek() {
            self.pos += 1;
            if c == '\n' {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
            Some(c)
        } else {
            None
        }
    }

    fn starts_with(&self, prefix: &str) -> bool {
        let prefix_chars: Vec<char> = prefix.chars().collect();
        if self.pos + prefix_chars.len() > self.chars.len() {
            return false;
        }
        for (i, &c) in prefix_chars.iter().enumerate() {
            if self.chars[self.pos + i] != c {
                return false;
            }
        }
        true
    }

    fn consume_prefix(&mut self, prefix: &str) -> bool {
        if self.starts_with(prefix) {
            for _ in 0..prefix.chars().count() {
                self.advance();
            }
            true
        } else {
            false
        }
    }

    fn skip_whitespace(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn skip_html_comment(&mut self) -> Result<bool, ParseError> {
        if !self.starts_with("<!--") {
            return Ok(false);
        }
        self.consume_prefix("<!--");
        while self.pos < self.chars.len() {
            if self.starts_with("-->") {
                self.consume_prefix("-->");
                return Ok(true);
            }
            self.advance();
        }
        Err(ParseError::UnexpectedEOF)
    }

    pub fn parse(&mut self) -> Result<Component, ParseError> {
        let mut scripts = Vec::new();
        let mut imports = Vec::new();
        let mut props = Vec::new();
        let mut states = Vec::new();
        let mut derived = Vec::new();
        let mut effects = Vec::new();
        let mut root_nodes = Vec::new();
        let mut styles = String::new();

        while self.pos < self.chars.len() {
            self.skip_whitespace();
            if self.pos >= self.chars.len() {
                break;
            }

            if self.starts_with("<!--") {
                self.skip_html_comment()?;
            } else if self.starts_with("<script") {
                let script = self.parse_script_block()?;
                scripts.push(script);
            } else if self.starts_with("<state>") {
                let parsed_states = self.parse_state_block()?;
                states.extend(parsed_states);
            } else if self.starts_with("<style>") || self.starts_with("<style ") {
                let parsed_style = self.parse_style_block()?;
                if !parsed_style.is_empty() {
                    if !styles.is_empty() {
                        styles.push('\n');
                    }
                    styles.push_str(&parsed_style);
                }
            } else if self.starts_with("</") {
                return Err(ParseError::InvalidTag("unexpected closing tag".to_string()));
            } else if let Some(node) = self.parse_template_child(ParseError::UnexpectedEOF)? {
                if node.node_type != NodeType::Text || !node.content.trim().is_empty() {
                    root_nodes.push(node);
                }
            }
        }

        // Auto-extract imports, props, state variables, `$:` derived expressions & effects
        for script in &scripts {
            Self::extract_script_declarations(
                &mut imports,
                &mut props,
                &mut states,
                &mut derived,
                &mut effects,
                script,
            );
        }

        Ok(Component {
            scripts,
            imports,
            props,
            states,
            derived,
            effects,
            root_nodes,
            styles,
        })
    }

    fn parse_script_block(&mut self) -> Result<ScriptBlock, ParseError> {
        let start_line = self.line;
        let start_col = self.col;
        self.consume_prefix("<script");

        let mut lang = None;
        let mut context = None;

        while self.pos < self.chars.len() && self.peek() != Some('>') {
            self.skip_whitespace();
            if self.peek() == Some('>') {
                break;
            }

            let mut attr_name = String::new();
            while let Some(c) = self.peek() {
                if c == '=' || c.is_whitespace() || c == '>' {
                    break;
                }
                attr_name.push(c);
                self.advance();
            }

            self.skip_whitespace();
            if self.peek() == Some('=') {
                self.advance();
                self.skip_whitespace();
                if matches!(self.peek(), Some('"') | Some('\'')) {
                    let quote = self.advance().unwrap();
                    let mut val = String::new();
                    while let Some(c) = self.peek() {
                        if c == quote {
                            break;
                        }
                        val.push(c);
                        self.advance();
                    }
                    if self.peek() == Some(quote) {
                        self.advance();
                    }

                    if attr_name == "lang" {
                        lang = ScriptLang::from_str(&val);
                    } else if attr_name == "context" {
                        context = ScriptContext::from_str(&val);
                    }
                }
            }
        }

        if self.peek() == Some('>') {
            self.advance();
        }

        // Apply sensible Svelte-style defaults if attributes are omitted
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

        if context.is_none() {
            context = match lang.unwrap() {
                ScriptLang::Python => Some(ScriptContext::Server),
                ScriptLang::Rust => Some(ScriptContext::Native),
                ScriptLang::Js => Some(ScriptContext::Client),
            };
        }

        let mut body = String::new();
        while self.pos < self.chars.len() {
            if self.starts_with("</script>") {
                self.consume_prefix("</script>");
                return Ok(ScriptBlock {
                    lang: lang.unwrap(),
                    context: context.unwrap(),
                    code: body.trim().to_string(),
                    line: start_line,
                    col: start_col,
                });
            }
            if let Some(c) = self.advance() {
                body.push(c);
            }
        }

        Err(ParseError::UnterminatedScript)
    }

    fn scan_quoted_string(s: &str) -> Option<(usize, char)> {
        let mut chars = s.char_indices();
        let (_, quote) = chars.next()?;
        if quote != '"' && quote != '\'' {
            return None;
        }
        let mut escaped = false;
        for (idx, c) in chars {
            if escaped {
                escaped = false;
            } else if c == '\\' {
                escaped = true;
            } else if c == quote {
                return Some((idx, quote));
            }
        }
        None
    }

    fn normalize_safe_literal(raw: &str) -> Option<(String, String)> {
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
        // Quoted string literal covering entire trimmed slice (no trailing + / method calls)
        if let Some((end_idx, quote)) = Self::scan_quoted_string(trimmed) {
            if end_idx + quote.len_utf8() == trimmed.len() {
                let inner = &trimmed[1..end_idx];
                if inner.contains('\n') || inner.contains('\r') {
                    return None;
                }
                if quote == '\'' {
                    let converted = inner.replace("\\'", "'").replace('"', "\\\"");
                    return Some((format!("\"{}\"", converted), "string".to_string()));
                } else {
                    return Some((trimmed.to_string(), "string".to_string()));
                }
            }
            return None;
        }
        // Safe ASCII numeric literal
        if !trimmed.is_empty()
            && trimmed
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'-' || b == b'.')
            && trimmed.parse::<f64>().ok().is_some_and(|n| n.is_finite())
        {
            let type_name = if trimmed.contains('.') { "f32" } else { "i32" };
            return Some((trimmed.to_string(), type_name.to_string()));
        }
        // Simple literal array or object literal on single line (skip comprehensions or fn calls)
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            let inner = trimmed[1..trimmed.len() - 1].trim();
            if inner.is_empty() {
                return Some(("[]".to_string(), "list".to_string()));
            }
            let items = Self::split_top_level_comma(inner)?;
            let mut normalized = Vec::with_capacity(items.len());
            for item in items {
                let (norm, _) = Self::normalize_safe_literal(item)?;
                normalized.push(norm);
            }
            return Some((format!("[{}]", normalized.join(", ")), "list".to_string()));
        }
        if trimmed.starts_with('{') && trimmed.ends_with('}') {
            let inner = trimmed[1..trimmed.len() - 1].trim();
            if inner.is_empty() {
                return Some(("{}".to_string(), "dict".to_string()));
            }
            let pairs = Self::split_top_level_comma(inner)?;
            let mut normalized = Vec::with_capacity(pairs.len());
            for pair in pairs {
                let colon = Self::find_top_level_colon(pair)?;
                let (k_norm, k_ty) = Self::normalize_safe_literal(&pair[..colon])?;
                if k_ty != "string" {
                    return None;
                }
                let (v_norm, _) = Self::normalize_safe_literal(&pair[colon + 1..])?;
                normalized.push(format!("{}: {}", k_norm, v_norm));
            }
            return Some((format!("{{{}}}", normalized.join(", ")), "dict".to_string()));
        }
        None
    }

    fn split_top_level_comma(s: &str) -> Option<Vec<&str>> {
        let mut parts = Vec::new();
        let mut depth = 0usize;
        let mut in_quote: Option<char> = None;
        let mut escaped = false;
        let mut start = 0usize;

        for (idx, c) in s.char_indices() {
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    in_quote = None;
                }
            } else {
                match c {
                    '"' | '\'' => in_quote = Some(c),
                    '[' | '{' | '(' => depth += 1,
                    ']' | '}' | ')' => depth = depth.checked_sub(1)?,
                    ',' if depth == 0 => {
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

    fn find_top_level_colon(s: &str) -> Option<usize> {
        let mut in_quote: Option<char> = None;
        let mut escaped = false;
        for (idx, c) in s.char_indices() {
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    in_quote = None;
                }
            } else if c == '"' || c == '\'' {
                in_quote = Some(c);
            } else if c == ':' {
                return Some(idx);
            }
        }
        None
    }

    fn is_valid_ident(name: &str) -> bool {
        if name.is_empty() {
            return false;
        }
        name.chars().enumerate().all(|(i, c)| {
            if i == 0 {
                c.is_alphabetic() || c == '_'
            } else {
                c.is_alphanumeric() || c == '_'
            }
        })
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

    fn count_braces_in_line(line: &str) -> i32 {
        let mut delta = 0i32;
        let mut in_q: Option<char> = None;
        let mut esc = false;
        for c in line.chars() {
            if let Some(q) = in_q {
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == q {
                    in_q = None;
                }
            } else if matches!(c, '"' | '\'' | '`') {
                in_q = Some(c);
            } else if c == '{' {
                delta += 1;
            } else if c == '}' {
                delta -= 1;
            }
        }
        delta
    }

    fn extract_script_declarations(
        imports: &mut Vec<ComponentImport>,
        props: &mut Vec<PropDecl>,
        states: &mut Vec<StateVar>,
        derived: &mut Vec<DerivedVar>,
        effects: &mut Vec<ReactiveEffect>,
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

            // Component imports: `import Card from './Card.zvelte';` and lifecycle imports
            if script.lang == ScriptLang::Js {
                if let Some(after_imp) = line.strip_prefix("import ") {
                    let clean_imp = after_imp.trim_end_matches(';').trim();
                    if let Some(from_idx) = clean_imp.find(" from ") {
                        let name = clean_imp[..from_idx].trim();
                        let path_raw = clean_imp[from_idx + 6..].trim();
                        let path = path_raw.trim_matches('\'').trim_matches('"');
                        if Self::is_valid_ident(name) && path.ends_with(".zvelte") {
                            if !imports.iter().any(|i| i.name == name) {
                                imports.push(ComponentImport {
                                    name: name.to_string(),
                                    path: path.to_string(),
                                    line: script.line + line_offset,
                                });
                            }
                        }
                    }
                    continue;
                }

                // Svelte 3/4 props: `export let title = "Untitled";` or `export let title;`
                if let Some(after_exp) = line.strip_prefix("export let ") {
                    let clean_prop = after_exp.trim_end_matches(';').trim();
                    if let Some(eq_idx) = clean_prop.find('=') {
                        let lhs = clean_prop[..eq_idx].split(':').next().unwrap_or("").trim();
                        let rhs = clean_prop[eq_idx + 1..].trim();
                        if Self::is_valid_ident(lhs) && !props.iter().any(|p| p.name == lhs) {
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
                        if Self::is_valid_ident(lhs) && !props.iter().any(|p| p.name == lhs) {
                            props.push(PropDecl {
                                name: lhs.to_string(),
                                default_value: None,
                                line: script.line + line_offset,
                            });
                        }
                    }
                    continue;
                }

                // Svelte 5 `$props()`: `let { title = "Hi", count = 0 } = $props();`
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
                                        if Self::is_valid_ident(lhs) && !props.iter().any(|p| p.name == lhs) {
                                            props.push(PropDecl {
                                                name: lhs.to_string(),
                                                default_value: Some(rhs.to_string()),
                                                line: script.line + line_offset,
                                            });
                                        }
                                    } else if Self::is_valid_ident(item) && !props.iter().any(|p| p.name == item) {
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

                // Lifecycle hooks / effect calls (`onMount(...)`, `onDestroy(...)`, `$effect(...)`)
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

            // Support `$: derived = expr;` AND statement-level reactive effects `$: { ... }` / `$: stmt;`
            if script.lang == ScriptLang::Js {
                if let Some(after_label) = line.strip_prefix("$:") {
                    let after_trim = after_label.trim();
                    let mut is_derived_assign = false;
                    let clean_stmt = after_trim.trim_end_matches(';').trim();
                    if !after_trim.starts_with('{') && !after_trim.starts_with("if") && !after_trim.starts_with("for") {
                        if let Some(eq_idx) = clean_stmt.find('=') {
                            let prev = eq_idx
                                .checked_sub(1)
                                .and_then(|i| clean_stmt.as_bytes().get(i).copied())
                                .map(|b| b as char);
                            let next = clean_stmt.as_bytes().get(eq_idx + 1).copied().map(|b| b as char);
                            if !prev.is_some_and(|p| matches!(p, '=' | '+' | '-' | '*' | '/' | '<' | '>' | '!'))
                                && next != Some('=')
                            {
                                let lhs = clean_stmt[..eq_idx].trim();
                                let rhs = clean_stmt[eq_idx + 1..].trim();
                                if Self::is_valid_ident(lhs) && !rhs.is_empty() {
                                    is_derived_assign = true;
                                    if let Some(existing) = derived.iter_mut().find(|d| d.name == lhs) {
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

            // Prevent comparison operators ==, +=, -=, <=, >=, !=
            if eq_idx > 0 {
                let prev = clean_line.as_bytes()[eq_idx - 1] as char;
                if matches!(prev, '=' | '+' | '-' | '*' | '/' | '<' | '>' | '!') {
                    continue;
                }
            }
            if eq_idx + 1 < clean_line.len() && clean_line.as_bytes()[eq_idx + 1] as char == '=' {
                continue;
            }

            let mut raw_lhs = clean_line[..eq_idx].trim();
            let raw_rhs = clean_line[eq_idx + 1..].trim().trim_end_matches(';').trim();

            if let Some(colon_idx) = raw_lhs.find(':') {
                raw_lhs = raw_lhs[..colon_idx].trim();
            }

            if !Self::is_valid_ident(raw_lhs) {
                continue;
            }

            // Strictly auto-extract ONLY safe JSON/JS literals for server/native/client scripts
            // (so Python runtime expressions like os.getenv(...) NEVER leak or crash browser JS!)
            let (initial_val, type_name) = match Self::normalize_safe_literal(raw_rhs) {
                Some(pair) => pair,
                None => continue,
            };

            if !states.iter().any(|s| s.name == raw_lhs) {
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
        self.consume_prefix("<state>");
        let mut states = Vec::new();
        let mut body = String::new();

        while self.pos < self.chars.len() {
            if self.starts_with("</state>") {
                self.consume_prefix("</state>");
                for line in body.lines() {
                    let trimmed = line.trim();
                    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
                        continue;
                    }
                    let colon_idx = trimmed.find(':').ok_or_else(|| ParseError::InvalidStateDeclaration(trimmed.to_string()))?;
                    let eq_idx = trimmed.find('=').ok_or_else(|| ParseError::InvalidStateDeclaration(trimmed.to_string()))?;
                    if colon_idx >= eq_idx {
                        return Err(ParseError::InvalidStateDeclaration(trimmed.to_string()));
                    }

                    let name = trimmed[..colon_idx].trim().to_string();
                    let type_name = trimmed[colon_idx + 1..eq_idx].trim().to_string();
                    let initial_value = trimmed[eq_idx + 1..].trim().trim_end_matches(';').trim().to_string();

                    states.push(StateVar {
                        name,
                        type_name,
                        initial_value,
                        line: self.line,
                    });
                }
                return Ok(states);
            }
            if let Some(c) = self.advance() {
                body.push(c);
            }
        }

        Err(ParseError::UnterminatedState)
    }

    fn parse_style_block(&mut self) -> Result<String, ParseError> {
        self.consume_prefix("<style");
        while let Some(c) = self.peek() {
            if c == '>' {
                self.advance();
                break;
            }
            self.advance();
        }
        let mut styles = String::new();

        while self.pos < self.chars.len() {
            if self.starts_with("</style>") {
                self.consume_prefix("</style>");
                return Ok(styles.trim().to_string());
            }
            if let Some(c) = self.advance() {
                styles.push(c);
            }
        }

        Err(ParseError::UnterminatedStyle)
    }

    fn parse_element(&mut self) -> Result<Node, ParseError> {
        let start_line = self.line;
        self.advance(); // consume '<'

        let mut tag = String::new();
        while let Some(c) = self.peek() {
            if c.is_whitespace() || c == '>' || c == '/' {
                break;
            }
            tag.push(c);
            self.advance();
        }

        if tag.is_empty() {
            return Err(ParseError::InvalidTag(tag));
        }

        let mut attributes = Vec::new();
        let mut events = Vec::new();
        let mut bindings = Vec::new();
        let mut actions = Vec::new();
        let mut transitions = Vec::new();

        while self.pos < self.chars.len() && self.peek() != Some('>') && !self.starts_with("/>") {
            self.skip_whitespace();
            if self.peek() == Some('>') || self.starts_with("/>") {
                break;
            }

            let mut attr_name = String::new();
            while let Some(c) = self.peek() {
                if c == '=' || c.is_whitespace() || c == '>' || (c == '/' && self.starts_with("/>")) {
                    break;
                }
                attr_name.push(c);
                self.advance();
            }

            self.skip_whitespace();
            if self.peek() == Some('=') {
                self.advance();
                self.skip_whitespace();

                if self.peek() == Some('{') {
                    let expr = self.read_braced_expression()?;

                    if let Some(prop) = attr_name.strip_prefix("bind:") {
                        bindings.push(Binding {
                            property: prop.to_string(),
                            variable: expr,
                            line: start_line,
                        });
                    } else if let Some(act_raw) = attr_name.strip_prefix("use:") {
                        let act_name = act_raw.split('|').next().unwrap_or(act_raw).trim();
                        actions.push(ActionBinding {
                            name: act_name.to_string(),
                            param: if expr.is_empty() { None } else { Some(expr) },
                            line: start_line,
                        });
                    } else if let Some((dir, kind)) = Self::parse_transition_attr(&attr_name) {
                        transitions.push(TransitionBinding {
                            kind,
                            direction: dir.to_string(),
                            params: if expr.is_empty() { None } else { Some(expr) },
                            line: start_line,
                        });
                    } else if let Some((event_name, modifiers)) = Self::normalize_event_attr(&attr_name) {
                        events.push(EventBinding {
                            event_name,
                            expression: expr,
                            modifiers,
                            line: start_line,
                        });
                    } else {
                        attributes.push(Attribute {
                            name: attr_name,
                            value: format!("{{{}}}", expr),
                        });
                    }
                } else if matches!(self.peek(), Some('"') | Some('\'')) {
                    let quote = self.advance().unwrap();
                    let mut val = String::new();
                    while let Some(c) = self.peek() {
                        if c == quote {
                            self.advance();
                            break;
                        }
                        val.push(c);
                        self.advance();
                    }
                    attributes.push(Attribute {
                        name: attr_name,
                        value: val,
                    });
                }
            } else if let Some(act_raw) = attr_name.strip_prefix("use:") {
                let act_name = act_raw.split('|').next().unwrap_or(act_raw).trim();
                actions.push(ActionBinding {
                    name: act_name.to_string(),
                    param: None,
                    line: start_line,
                });
            } else if let Some((dir, kind)) = Self::parse_transition_attr(&attr_name) {
                transitions.push(TransitionBinding {
                    kind,
                    direction: dir.to_string(),
                    params: None,
                    line: start_line,
                });
            } else {
                attributes.push(Attribute {
                    name: attr_name,
                    value: String::new(),
                });
            }
        }

        let is_self_closing = if self.starts_with("/>") {
            self.consume_prefix("/>");
            true
        } else if self.peek() == Some('>') {
            self.advance();
            // Standard HTML void elements
            matches!(
                tag.as_str(),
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

        let node_type = if tag == "slot" {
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
                tag,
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
        let closing_tag = format!("</{}>", tag);

        while self.pos < self.chars.len() {
            if self.starts_with(&closing_tag) {
                self.consume_prefix(&closing_tag);
                return Ok(Node {
                    node_type,
                    tag,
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
            } else if self.starts_with("</") {
                // Mismatched closing tag
                let mut found = String::new();
                for _ in 0..2 { self.advance(); }
                while let Some(c) = self.peek() {
                    if c == '>' { self.advance(); break; }
                    found.push(c);
                    self.advance();
                }
                return Err(ParseError::MismatchedTag {
                    expected: tag,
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

    /// Parses one template child node uniformly across root, elements, `{#if}`, `{#each}`, and `{#await}`.
    fn parse_template_child(&mut self, block_close_err: ParseError) -> Result<Option<Node>, ParseError> {
        if self.starts_with("<!--") {
            self.skip_html_comment()?;
            Ok(None)
        } else if self.starts_with("{#if") {
            Ok(Some(self.parse_if_block()?))
        } else if self.starts_with("{#each") {
            Ok(Some(self.parse_each_block()?))
        } else if self.starts_with("{#await") {
            Ok(Some(self.parse_await_block()?))
        } else if self.starts_with("{@html") {
            Ok(Some(self.parse_raw_html()?))
        } else if self.peek() == Some('<') {
            Ok(Some(self.parse_element()?))
        } else if self.peek() == Some('{') && !self.starts_with("{/") && !self.starts_with("{:") {
            Ok(Some(self.parse_interpolation()?))
        } else if self.peek() == Some('{') {
            Err(block_close_err)
        } else {
            let text = self.parse_text();
            if text.is_empty() {
                Ok(None)
            } else {
                Ok(Some(Node {
                    node_type: NodeType::Text,
                    content: text,
                    line: self.line,
                    ..Default::default()
                }))
            }
        }
    }

    fn parse_raw_html(&mut self) -> Result<Node, ParseError> {
        let line = self.line;
        let full = self.read_braced_expression()?;
        let expr = full.strip_prefix("@html").unwrap_or(&full).trim().to_string();
        Ok(Node {
            node_type: NodeType::RawHtml,
            content: expr,
            line,
            ..Default::default()
        })
    }

    fn read_braced_expression(&mut self) -> Result<String, ParseError> {
        self.advance(); // consume opening '{'
        let mut expr = String::new();
        let mut depth = 1usize;
        let mut in_quote: Option<char> = None;
        let mut escaped = false;

        while let Some(c) = self.peek() {
            if let Some(q) = in_quote {
                if escaped {
                    escaped = false;
                } else if c == '\\' {
                    escaped = true;
                } else if c == q {
                    in_quote = None;
                }
            } else {
                match c {
                    '"' | '\'' | '`' => in_quote = Some(c),
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if depth == 0 {
                            self.advance();
                            return Ok(expr.trim().to_string());
                        }
                    }
                    _ => {}
                }
            }
            expr.push(c);
            self.advance();
        }

        Err(ParseError::UnexpectedEOF)
    }

    fn parse_interpolation(&mut self) -> Result<Node, ParseError> {
        let line = self.line;
        let expr = self.read_braced_expression()?;
        Ok(Node {
            node_type: NodeType::DynamicText,
            content: expr,
            line,
            ..Default::default()
        })
    }

    fn parse_if_block(&mut self) -> Result<Node, ParseError> {
        let start_line = self.line;
        self.consume_prefix("{#if");
        self.parse_if_branch(start_line)
    }

    fn parse_if_branch(&mut self, start_line: usize) -> Result<Node, ParseError> {
        self.skip_whitespace();

        let mut condition = String::new();
        while let Some(c) = self.peek() {
            if c == '}' {
                self.advance();
                break;
            }
            condition.push(c);
            self.advance();
        }

        let mut consequent = Vec::new();
        let mut alternate = Vec::new();
        let mut in_else = false;

        while self.pos < self.chars.len() {
            if self.starts_with("{/if}") {
                self.consume_prefix("{/if}");
                return Ok(Node {
                    node_type: NodeType::IfBlock,
                    condition: Some(condition.trim().to_string()),
                    consequent,
                    alternate,
                    line: start_line,
                    ..Default::default()
                });
            } else if self.starts_with("{:else if") {
                if in_else {
                    return Err(ParseError::UnterminatedIfBlock);
                }
                let branch_line = self.line;
                self.consume_prefix("{:else if");
                let nested_if = self.parse_if_branch(branch_line)?;
                alternate.push(nested_if);
                return Ok(Node {
                    node_type: NodeType::IfBlock,
                    condition: Some(condition.trim().to_string()),
                consequent,
                alternate,
                line: start_line,
                ..Default::default()
            });
            } else if self.starts_with("{:else}") {
                self.consume_prefix("{:else}");
                in_else = true;
            } else if self.starts_with("</") {
                return Err(ParseError::UnterminatedIfBlock);
            } else if let Some(sub) = self.parse_template_child(ParseError::UnterminatedIfBlock)? {
                if in_else { alternate.push(sub); } else { consequent.push(sub); }
            }
        }

        Err(ParseError::UnterminatedIfBlock)
    }

    fn parse_each_block(&mut self) -> Result<Node, ParseError> {
        let start_line = self.line;
        self.consume_prefix("{#each");
        self.skip_whitespace();

        let mut header = String::new();
        while let Some(c) = self.peek() {
            if c == '}' {
                self.advance();
                break;
            }
            header.push(c);
            self.advance();
        }

        // Parse: items as item[, idx] [(key)]
        let as_idx = header.find(" as ").ok_or_else(|| ParseError::InvalidEachSyntax(header.clone()))?;
        let collection = header[..as_idx].trim().to_string();
        let rest = header[as_idx + 4..].trim();

        let (binding_part, key_name) = if let Some(paren_idx) = rest.find('(') {
            let b = rest[..paren_idx].trim();
            let key = rest[paren_idx + 1..].trim_end_matches(')').trim().to_string();
            (b, Some(key))
        } else {
            (rest, None)
        };

        let (item_name, index_name) = if let Some(comma_idx) = binding_part.find(',') {
            let item = binding_part[..comma_idx].trim().to_string();
            let idx = binding_part[comma_idx + 1..].trim();
            (
                item,
                if idx.is_empty() { None } else { Some(idx.to_string()) },
            )
        } else {
            (binding_part.to_string(), None)
        };

        let mut children = Vec::new();
        while self.pos < self.chars.len() {
            if self.starts_with("{/each}") {
                self.consume_prefix("{/each}");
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
            } else if self.starts_with("</") {
                return Err(ParseError::UnterminatedEachBlock);
            } else if let Some(sub) = self.parse_template_child(ParseError::UnterminatedEachBlock)? {
                children.push(sub);
            }
        }

        Err(ParseError::UnterminatedEachBlock)
    }

    fn read_tag_header(&mut self) -> Result<String, ParseError> {
        let mut header = String::new();
        let mut depth = 1usize;
        let mut in_q: Option<char> = None;
        let mut esc = false;

        while let Some(c) = self.peek() {
            if let Some(q) = in_q {
                if esc {
                    esc = false;
                } else if c == '\\' {
                    esc = true;
                } else if c == q {
                    in_q = None;
                }
            } else if matches!(c, '"' | '\'' | '`') {
                in_q = Some(c);
            } else if c == '{' {
                depth += 1;
            } else if c == '}' {
                depth -= 1;
                if depth == 0 {
                    self.advance();
                    return Ok(header);
                }
            }
            header.push(c);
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
        self.consume_prefix("{#await");
        let header_raw = self.read_tag_header()?;
        let header = header_raw.trim();
        if header.is_empty() {
            return Err(ParseError::InvalidAwaitSyntax(header_raw));
        }

        let (await_expr, mut then_binding, mut section) = if let Some(t_idx) = header.rfind(" then ") {
            let lhs = header[..t_idx].trim().to_string();
            let rhs = header[t_idx + 6..].trim().to_string();
            if lhs.is_empty() || !Self::is_valid_ident(&rhs) {
                return Err(ParseError::InvalidAwaitSyntax(header_raw));
            }
            (lhs, Some(rhs), AwaitSection::Then)
        } else {
            (header.to_string(), None, AwaitSection::Pending)
        };

        let mut catch_binding: Option<String> = None;
        let mut pending = Vec::new();
        let mut then_nodes = Vec::new();
        let mut catch_nodes = Vec::new();

        while self.pos < self.chars.len() {
            if self.starts_with("{/await}") {
                self.consume_prefix("{/await}");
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
            } else if self.starts_with("{:then") {
                if section == AwaitSection::Catch {
                    return Err(ParseError::InvalidAwaitSyntax("unexpected {:then} after {:catch}".to_string()));
                }
                self.consume_prefix("{:then");
                let h = self.read_tag_header()?;
                let b = h.trim();
                if !b.is_empty() {
                    if !Self::is_valid_ident(b) {
                        return Err(ParseError::InvalidAwaitSyntax(b.to_string()));
                    }
                    then_binding = Some(b.to_string());
                }
                section = AwaitSection::Then;
            } else if self.starts_with("{:catch") {
                self.consume_prefix("{:catch");
                let h = self.read_tag_header()?;
                let b = h.trim();
                if !b.is_empty() {
                    if !Self::is_valid_ident(b) {
                        return Err(ParseError::InvalidAwaitSyntax(b.to_string()));
                    }
                    catch_binding = Some(b.to_string());
                }
                section = AwaitSection::Catch;
            } else if self.starts_with("</") {
                return Err(ParseError::UnterminatedAwaitBlock);
            } else if let Some(sub) = self.parse_template_child(ParseError::UnterminatedAwaitBlock)? {
                match section {
                    AwaitSection::Pending => pending.push(sub),
                    AwaitSection::Then => then_nodes.push(sub),
                    AwaitSection::Catch => catch_nodes.push(sub),
                }
            }
        }

        Err(ParseError::UnterminatedAwaitBlock)
    }

    fn parse_text(&mut self) -> String {
        let mut text = String::new();
        while let Some(c) = self.peek() {
            if c == '<' || c == '{' {
                break;
            }
            text.push(c);
            self.advance();
        }
        text
    }
}

pub fn parse_component(source: &str) -> Result<Component, ParseError> {
    let mut parser = Parser::new(source);
    parser.parse()
}
