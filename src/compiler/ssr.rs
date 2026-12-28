//! Zero-dependency build-time SSR / SSG HTML pre-renderer for Zvelte component graphs.
//! Evaluates initial state, derived values, props, slots, `{#if}`, `{#each}`, `<Router>`/`<Route>`
//! dynamic `[slug]` parameters, scoped `[data-zv-*]` CSS attributes, and XSS-sanitized `{@html}`.

use std::borrow::Cow;
use std::collections::BTreeMap;

use crate::compiler::components::ResolvedComponentGraph;
use crate::compiler::unocss::{expand_variant_groups_cow, is_grouped_attributify_attr};
use crate::fast_hash::{fast_map, FastMap};
use crate::source::ast::*;

#[derive(Debug, Clone, PartialEq)]
pub enum SsrVal {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    List(Vec<SsrVal>),
    Obj(FastMap<String, SsrVal>),
}

impl SsrVal {
    pub fn is_truthy(&self) -> bool {
        match self {
            SsrVal::Null => false,
            SsrVal::Bool(b) => *b,
            SsrVal::Num(n) => *n != 0.0 && !n.is_nan(),
            SsrVal::Str(s) => !s.is_empty(),
            SsrVal::List(_) | SsrVal::Obj(_) => true,
        }
    }

    pub fn to_display_string(&self) -> String {
        match self {
            SsrVal::Null => String::new(),
            SsrVal::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            SsrVal::Num(n) => {
                if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
                    format!("{}", *n as i64)
                } else {
                    format!("{}", n)
                }
            }
            SsrVal::Str(s) => s.clone(),
            SsrVal::List(items) => {
                let parts: Vec<String> = items.iter().map(|v| v.to_display_string()).collect();
                parts.join(",")
            }
            SsrVal::Obj(_) => "[object Object]".to_string(),
        }
    }

    fn as_f64(&self) -> f64 {
        match self {
            SsrVal::Num(n) => *n,
            SsrVal::Bool(b) => if *b { 1.0 } else { 0.0 },
            SsrVal::Str(s) => s.trim().parse::<f64>().unwrap_or(f64::NAN),
            _ => 0.0,
        }
    }

    fn eq_loose(&self, other: &SsrVal) -> bool {
        match (self, other) {
            (SsrVal::Null, SsrVal::Null) => true,
            (SsrVal::Bool(a), SsrVal::Bool(b)) => a == b,
            (SsrVal::Num(a), SsrVal::Num(b)) => a == b,
            (SsrVal::Str(a), SsrVal::Str(b)) => a == b,
            (SsrVal::Num(a), SsrVal::Str(b)) => b.trim().parse::<f64>().is_ok_and(|bn| *a == bn),
            (SsrVal::Str(a), SsrVal::Num(b)) => a.trim().parse::<f64>().is_ok_and(|an| an == *b),
            _ => false,
        }
    }
}

/// Exact Rust counterpart of runtime `__matchRoute(pattern, pathname)`.
pub fn match_route_pattern(pattern: &str, pathname: &str) -> Option<FastMap<String, String>> {
    if pattern.is_empty() {
        return None;
    }
    if pattern == "*" {
        return Some(fast_map());
    }
    let p = if pattern.len() > 1 {
        pattern.trim_end_matches('/')
    } else {
        pattern
    };
    let cur = if pathname.len() > 1 {
        pathname.trim_end_matches('/')
    } else {
        pathname
    };
    if p == cur {
        return Some(fast_map());
    }

    let p_segs: Vec<&str> = p.split('/').filter(|s| !s.is_empty()).collect();
    let c_segs: Vec<&str> = cur.split('/').filter(|s| !s.is_empty()).collect();
    let mut params = fast_map();

    for (i, &seg) in p_segs.iter().enumerate() {
        if seg.starts_with("[...") && seg.ends_with(']') && seg.len() > 5 {
            let key = &seg[4..seg.len() - 1];
            let rest = if i < c_segs.len() {
                c_segs[i..].join("/")
            } else {
                String::new()
            };
            params.insert(key.to_string(), percent_decode(&rest));
            return Some(params);
        }
        if seg == "*" {
            return Some(params);
        }
        if i >= c_segs.len() {
            return None;
        }
        if seg.starts_with('[') && seg.ends_with(']') && seg.len() > 2 {
            let key = &seg[1..seg.len() - 1];
            params.insert(key.to_string(), percent_decode(c_segs[i]));
        } else if let Some(key) = seg.strip_prefix(':') {
            params.insert(key.to_string(), percent_decode(c_segs[i]));
        } else if seg != c_segs[i] {
            return None;
        }
    }
    if p_segs.len() != c_segs.len() {
        return None;
    }
    Some(params)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    if !bytes.contains(&b'%') {
        return s.to_string();
    }
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[inline]
fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn escape_html_text(s: &str) -> Cow<'_, str> {
    let bytes = s.as_bytes();
    if !bytes.iter().any(|&b| matches!(b, b'&' | b'<' | b'>' | b'"')) {
        return Cow::Borrowed(s);
    }
    let mut out = String::with_capacity(s.len() + 12);
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    Cow::Owned(out)
}

fn sanitize_url_ssr(val: &str) -> Cow<'_, str> {
    if !val.as_bytes().contains(&b':') {
        return Cow::Borrowed(val);
    }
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

/// Pure-Rust SSR counterpart of `__sanitizeHtml` stripping unsafe tags, `on*=` handlers, and dangerous URLs.
pub fn sanitize_html_ssr(raw: &str) -> String {
    let mut s = raw.to_string();
    // Strip paired dangerous tags (<script>, <iframe>, <object>, <embed>, <link>, <meta>)
    const BLOCKED_TAGS: &[&str] = &["script", "iframe", "object", "embed", "link", "meta"];
    loop {
        let lower = s.to_ascii_lowercase();
        let mut removed = false;
        for &tag in BLOCKED_TAGS {
            let open_pat = format!("<{}", tag);
            if let Some(start) = lower.find(&open_pat) {
                let after = start + open_pat.len();
                let next_ok = lower.as_bytes().get(after).is_none_or(|&b| {
                    b.is_ascii_whitespace() || b == b'>' || b == b'/'
                });
                if next_ok {
                    let close_pat = format!("</{}", tag);
                    let end = if let Some(cidx) = lower[after..].find(&close_pat) {
                        let abs_c = after + cidx;
                        lower[abs_c..]
                            .find('>')
                            .map(|g| abs_c + g + 1)
                            .unwrap_or(s.len())
                    } else {
                        lower[after..]
                            .find('>')
                            .map(|g| after + g + 1)
                            .unwrap_or(s.len())
                    };
                    s.replace_range(start..end, "");
                    removed = true;
                    break;
                }
            }
        }
        if !removed {
            break;
        }
    }

    // Strip inline on*= event attributes and dangerous URLs inside HTML tags
    let mut out = String::with_capacity(s.len());
    let bytes = s.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        if bytes[i] == b'<' {
            let tag_start = i;
            let mut j = i + 1;
            let mut in_q: Option<u8> = None;
            while j < len {
                let b = bytes[j];
                if let Some(q) = in_q {
                    if b == q {
                        in_q = None;
                    }
                } else if b == b'"' || b == b'\'' {
                    in_q = Some(b);
                } else if b == b'>' {
                    j += 1;
                    break;
                }
                j += 1;
            }
            out.push_str(&sanitize_html_tag(&s[tag_start..j]));
            i = j;
        } else {
            let ch = s[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }
    out
}

fn sanitize_html_tag(tag: &str) -> String {
    if !tag.starts_with('<') || tag.starts_with("</") || tag.starts_with("<!--") {
        return tag.to_string();
    }
    let inner = tag.trim_start_matches('<').trim_end_matches('>');
    let self_close = inner.ends_with('/');
    let inner = inner.trim_end_matches('/').trim();
    let mut parts = inner.splitn(2, |c: char| c.is_ascii_whitespace());
    let tag_name = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();
    if rest.is_empty() {
        return tag.to_string();
    }

    let mut out = String::with_capacity(tag.len());
    out.push('<');
    out.push_str(tag_name);

    let bytes = rest.as_bytes();
    let len = bytes.len();
    let mut i = 0;
    while i < len {
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= len {
            break;
        }
        let name_start = i;
        while i < len && !bytes[i].is_ascii_whitespace() && bytes[i] != b'=' {
            i += 1;
        }
        let attr_name = &rest[name_start..i];
        while i < len && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let mut attr_val: Option<(&str, char)> = None;
        if i < len && bytes[i] == b'=' {
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i < len && (bytes[i] == b'"' || bytes[i] == b'\'') {
                let q = bytes[i];
                i += 1;
                let vs = i;
                while i < len && bytes[i] != q {
                    i += 1;
                }
                attr_val = Some((&rest[vs..i], q as char));
                if i < len {
                    i += 1;
                }
            } else {
                let vs = i;
                while i < len && !bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                attr_val = Some((&rest[vs..i], '"'));
            }
        }

        let lower = attr_name.to_ascii_lowercase();
        if lower.starts_with("on") && lower.len() > 2 {
            continue;
        }
        out.push(' ');
        out.push_str(attr_name);
        if let Some((val, q)) = attr_val {
            out.push('=');
            out.push(q);
            if matches!(lower.as_str(), "href" | "src" | "action" | "formaction") {
                out.push_str(&sanitize_url_ssr(val));
            } else {
                out.push_str(val);
            }
            out.push(q);
        }
    }

    if self_close {
        out.push_str(" /");
    }
    out.push('>');
    out
}

fn is_void_tag(tag: &str) -> bool {
    matches!(
        tag,
        "area"
            | "base"
            | "br"
            | "col"
            | "embed"
            | "hr"
            | "img"
            | "input"
            | "link"
            | "meta"
            | "param"
            | "source"
            | "track"
            | "wbr"
    )
}

/// Evaluates simple JS expressions against an SSR variable environment.
pub fn eval_ssr_expr(expr: &str, env: &FastMap<String, SsrVal>) -> SsrVal {
    let trimmed = expr.trim();
    if trimmed.is_empty() {
        return SsrVal::Null;
    }
    let mut parser = ExprEval {
        src: trimmed,
        bytes: trimmed.as_bytes(),
        pos: 0,
        env,
    };
    parser.parse_ternary()
}

struct ExprEval<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    env: &'a FastMap<String, SsrVal>,
}

impl<'a> ExprEval<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn consume_str(&mut self, s: &str) -> bool {
        self.skip_ws();
        if self.bytes[self.pos..].starts_with(s.as_bytes()) {
            self.pos += s.len();
            true
        } else {
            false
        }
    }

    fn parse_ternary(&mut self) -> SsrVal {
        let cond = self.parse_or();
        if self.consume_str("?") {
            let t_val = self.parse_ternary();
            let f_val = if self.consume_str(":") {
                self.parse_ternary()
            } else {
                SsrVal::Null
            };
            if cond.is_truthy() { t_val } else { f_val }
        } else {
            cond
        }
    }

    fn parse_or(&mut self) -> SsrVal {
        let mut left = self.parse_and();
        while self.consume_str("||") {
            let right = self.parse_and();
            left = if left.is_truthy() { left } else { right };
        }
        left
    }

    fn parse_and(&mut self) -> SsrVal {
        let mut left = self.parse_equality();
        while self.consume_str("&&") {
            let right = self.parse_equality();
            left = if left.is_truthy() { right } else { left };
        }
        left
    }

    fn parse_equality(&mut self) -> SsrVal {
        let mut left = self.parse_comparison();
        loop {
            if self.consume_str("===") || self.consume_str("==") {
                let right = self.parse_comparison();
                left = SsrVal::Bool(left.eq_loose(&right));
            } else if self.consume_str("!==") || self.consume_str("!=") {
                let right = self.parse_comparison();
                left = SsrVal::Bool(!left.eq_loose(&right));
            } else {
                break;
            }
        }
        left
    }

    fn parse_comparison(&mut self) -> SsrVal {
        let mut left = self.parse_additive();
        loop {
            if self.consume_str("<=") {
                let r = self.parse_additive();
                left = SsrVal::Bool(left.as_f64() <= r.as_f64());
            } else if self.consume_str(">=") {
                let r = self.parse_additive();
                left = SsrVal::Bool(left.as_f64() >= r.as_f64());
            } else if self.consume_str("<") {
                let r = self.parse_additive();
                left = SsrVal::Bool(left.as_f64() < r.as_f64());
            } else if self.consume_str(">") {
                let r = self.parse_additive();
                left = SsrVal::Bool(left.as_f64() > r.as_f64());
            } else {
                break;
            }
        }
        left
    }

    fn parse_additive(&mut self) -> SsrVal {
        let mut left = self.parse_multiplicative();
        loop {
            if self.consume_str("+") {
                let right = self.parse_multiplicative();
                left = match (&left, &right) {
                    (SsrVal::Str(_), _) | (_, SsrVal::Str(_)) => {
                        SsrVal::Str(format!("{}{}", left.to_display_string(), right.to_display_string()))
                    }
                    _ => SsrVal::Num(left.as_f64() + right.as_f64()),
                };
            } else if self.consume_str("-") {
                let right = self.parse_multiplicative();
                left = SsrVal::Num(left.as_f64() - right.as_f64());
            } else {
                break;
            }
        }
        left
    }

    fn parse_multiplicative(&mut self) -> SsrVal {
        let mut left = self.parse_unary();
        loop {
            if self.consume_str("*") {
                let right = self.parse_unary();
                left = SsrVal::Num(left.as_f64() * right.as_f64());
            } else if self.consume_str("/") {
                let right = self.parse_unary();
                let d = right.as_f64();
                left = SsrVal::Num(if d == 0.0 { 0.0 } else { left.as_f64() / d });
            } else if self.consume_str("%") {
                let right = self.parse_unary();
                let d = right.as_f64();
                left = SsrVal::Num(if d == 0.0 { 0.0 } else { left.as_f64() % d });
            } else {
                break;
            }
        }
        left
    }

    fn parse_unary(&mut self) -> SsrVal {
        if self.consume_str("!") {
            let v = self.parse_unary();
            return SsrVal::Bool(!v.is_truthy());
        }
        if self.consume_str("-") {
            let v = self.parse_unary();
            return SsrVal::Num(-v.as_f64());
        }
        if self.consume_str("+") {
            let v = self.parse_unary();
            return SsrVal::Num(v.as_f64());
        }
        self.parse_postfix()
    }

    fn parse_postfix(&mut self) -> SsrVal {
        let mut val = self.parse_primary();
        loop {
            if self.consume_str(".") {
                self.skip_ws();
                let start = self.pos;
                while self.pos < self.bytes.len()
                    && (self.bytes[self.pos].is_ascii_alphanumeric()
                        || self.bytes[self.pos] == b'_'
                        || self.bytes[self.pos] == b'$')
                {
                    self.pos += 1;
                }
                let prop = &self.src[start..self.pos];
                val = match (&val, prop) {
                    (SsrVal::List(l), "length") => SsrVal::Num(l.len() as f64),
                    (SsrVal::Str(s), "length") => SsrVal::Num(s.chars().count() as f64),
                    (SsrVal::Obj(m), key) => m.get(key).cloned().unwrap_or(SsrVal::Null),
                    _ => SsrVal::Null,
                };
            } else if self.consume_str("[") {
                let idx_val = self.parse_ternary();
                let _ = self.consume_str("]");
                val = match (&val, &idx_val) {
                    (SsrVal::List(l), SsrVal::Num(n)) => {
                        let idx = *n as usize;
                        l.get(idx).cloned().unwrap_or(SsrVal::Null)
                    }
                    (SsrVal::Obj(m), SsrVal::Str(k)) => m.get(k).cloned().unwrap_or(SsrVal::Null),
                    _ => SsrVal::Null,
                };
            } else if self.consume_str("(") {
                // Skip function call arguments during SSR (server/client fns aren't executed in build-time SSR)
                let mut depth = 1usize;
                while self.pos < self.bytes.len() && depth > 0 {
                    match self.bytes[self.pos] {
                        b'(' => depth += 1,
                        b')' => depth -= 1,
                        _ => {}
                    }
                    self.pos += 1;
                }
                val = SsrVal::Null;
            } else {
                break;
            }
        }
        val
    }

    fn parse_primary(&mut self) -> SsrVal {
        let Some(b) = self.peek() else {
            return SsrVal::Null;
        };
        if b == b'(' {
            self.pos += 1;
            let v = self.parse_ternary();
            let _ = self.consume_str(")");
            return v;
        }
        if b == b'"' || b == b'\'' {
            return SsrVal::Str(self.parse_quoted_string(b));
        }
        if b == b'`' {
            return SsrVal::Str(self.parse_template_literal());
        }
        if b == b'[' {
            self.pos += 1;
            let mut items = Vec::new();
            loop {
                self.skip_ws();
                if self.pos >= self.bytes.len() || self.bytes[self.pos] == b']' {
                    if self.pos < self.bytes.len() {
                        self.pos += 1;
                    }
                    break;
                }
                items.push(self.parse_ternary());
                if !self.consume_str(",") {
                    let _ = self.consume_str("]");
                    break;
                }
            }
            return SsrVal::List(items);
        }
        if b == b'{' {
            self.pos += 1;
            let mut map = fast_map();
            loop {
                self.skip_ws();
                if self.pos >= self.bytes.len() || self.bytes[self.pos] == b'}' {
                    if self.pos < self.bytes.len() {
                        self.pos += 1;
                    }
                    break;
                }
                let key = if self.bytes[self.pos] == b'"' || self.bytes[self.pos] == b'\'' {
                    let q = self.bytes[self.pos];
                    self.parse_quoted_string(q)
                } else {
                    let ks = self.pos;
                    while self.pos < self.bytes.len()
                        && (self.bytes[self.pos].is_ascii_alphanumeric()
                            || self.bytes[self.pos] == b'_'
                            || self.bytes[self.pos] == b'-')
                    {
                        self.pos += 1;
                    }
                    self.src[ks..self.pos].to_string()
                };
                let val = if self.consume_str(":") {
                    self.parse_ternary()
                } else {
                    self.env.get(&key).cloned().unwrap_or(SsrVal::Null)
                };
                map.insert(key, val);
                if !self.consume_str(",") {
                    let _ = self.consume_str("}");
                    break;
                }
            }
            return SsrVal::Obj(map);
        }
        if b.is_ascii_digit() {
            let start = self.pos;
            while self.pos < self.bytes.len()
                && (self.bytes[self.pos].is_ascii_digit() || self.bytes[self.pos] == b'.')
            {
                self.pos += 1;
            }
            let num = self.src[start..self.pos].parse::<f64>().unwrap_or(0.0);
            return SsrVal::Num(num);
        }
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            let start = self.pos;
            while self.pos < self.bytes.len()
                && (self.bytes[self.pos].is_ascii_alphanumeric()
                    || self.bytes[self.pos] == b'_'
                    || self.bytes[self.pos] == b'$')
            {
                self.pos += 1;
            }
            let ident = &self.src[start..self.pos];
            // Pure compiler intrinsics only. No user scripts run during SSR.
            if matches!(
                ident,
                "__py_count" | "__py_len" | "__py_truth" | "__py_mul" | "__py_add"
            ) && self.consume_str("(")
            {
                let arg = self.parse_ternary();
                let result = match ident {
                    "__py_count" if self.consume_str(",") => {
                        let key = self.parse_ternary();
                        self.consume_str(",");
                        let expected = self.parse_ternary().is_truthy();
                        match (arg, key) {
                            (SsrVal::List(rows), SsrVal::Str(key)) => {
                                let count=rows.iter().filter(|row| {
                                    let truth=matches!(row,SsrVal::Obj(m) if m.get(&key).is_some_and(SsrVal::is_truthy));
                                    truth==expected
                                }).count();
                                SsrVal::Num(count as f64)
                            }
                            _ => SsrVal::Null,
                        }
                    }
                    "__py_len" => match arg {
                        SsrVal::Str(s) => SsrVal::Num(s.chars().count() as f64),
                        SsrVal::Obj(o) => SsrVal::Num(o.len() as f64),
                        SsrVal::List(l) => SsrVal::Num(l.len() as f64),
                        _ => SsrVal::Null,
                    },
                    "__py_truth" => SsrVal::Bool(arg.is_truthy()),
                    _ if self.consume_str(",") => match (arg, self.parse_ternary()) {
                        (SsrVal::Num(x), SsrVal::Num(y)) => {
                            SsrVal::Num(if ident == "__py_mul" { x * y } else { x + y })
                        }
                        (SsrVal::Str(x), SsrVal::Str(y)) if ident == "__py_add" => {
                            SsrVal::Str(x + &y)
                        }
                        _ => SsrVal::Null,
                    },
                    _ => SsrVal::Null,
                };
                self.consume_str(")");
                return result;
            }
            return match ident {
                "true" => SsrVal::Bool(true),
                "false" => SsrVal::Bool(false),
                "null" | "undefined" | "None" => SsrVal::Null,
                _ => self.env.get(ident).cloned().unwrap_or(SsrVal::Null),
            };
        }
        self.pos += 1;
        SsrVal::Null
    }

    fn parse_quoted_string(&mut self, quote: u8) -> String {
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'\\' && self.pos + 1 < self.bytes.len() {
                self.pos += 1;
                match self.bytes[self.pos] {
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    other => out.push(other as char),
                }
                self.pos += 1;
                continue;
            }
            if b == quote {
                self.pos += 1;
                break;
            }
            let ch = self.src[self.pos..].chars().next().unwrap();
            out.push(ch);
            self.pos += ch.len_utf8();
        }
        out
    }

    fn parse_template_literal(&mut self) -> String {
        self.pos += 1;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            if b == b'\\' && self.pos + 1 < self.bytes.len() {
                self.pos += 1;
                let ch = self.src[self.pos..].chars().next().unwrap();
                out.push(ch);
                self.pos += ch.len_utf8();
                continue;
            }
            if b == b'$' && self.pos + 1 < self.bytes.len() && self.bytes[self.pos + 1] == b'{' {
                self.pos += 2;
                let inner_start = self.pos;
                let mut depth = 1usize;
                while self.pos < self.bytes.len() && depth > 0 {
                    match self.bytes[self.pos] {
                        b'{' => depth += 1,
                        b'}' => depth -= 1,
                        _ => {}
                    }
                    self.pos += 1;
                }
                let inner_end = self.pos.saturating_sub(1);
                let val = eval_ssr_expr(&self.src[inner_start..inner_end], self.env);
                out.push_str(&val.to_display_string());
                continue;
            }
            if b == b'`' {
                self.pos += 1;
                break;
            }
            let ch = self.src[self.pos..].chars().next().unwrap();
            out.push(ch);
            self.pos += ch.len_utf8();
        }
        out
    }
}

fn build_route_val(route_path: &str, params: &FastMap<String, String>) -> (SsrVal, SsrVal) {
    let mut param_map = fast_map();
    for (k, v) in params {
        param_map.insert(k.clone(), SsrVal::Str(v.clone()));
    }
    let params_val = SsrVal::Obj(param_map.clone());
    let mut route_map = fast_map();
    let (clean_path, query_str) = match route_path.find('?') {
        Some(i) => (&route_path[..i], &route_path[i + 1..]),
        None => (route_path, ""),
    };
    let mut qmap = fast_map();
    for pair in query_str.split('&') {
        if pair.is_empty() {
            continue;
        }
        if let Some(eq) = pair.find('=') {
            qmap.insert(
                percent_decode(&pair[..eq]),
                SsrVal::Str(percent_decode(&pair[eq + 1..])),
            );
        } else {
            qmap.insert(percent_decode(pair), SsrVal::Str(String::new()));
        }
    }
    route_map.insert("path".to_string(), SsrVal::Str(clean_path.to_string()));
    route_map.insert("params".to_string(), SsrVal::Obj(param_map));
    route_map.insert("query".to_string(), SsrVal::Obj(qmap));
    route_map.insert("hash".to_string(), SsrVal::Str(String::new()));
    (SsrVal::Obj(route_map), params_val)
}

struct SsrCtx<'a> {
    graph: &'a ResolvedComponentGraph,
    route_path: &'a str,
    expand_groups: bool,
}

impl<'a> SsrCtx<'a> {
    fn render_component(
        &self,
        comp_id: usize,
        passed_props: &FastMap<String, SsrVal>,
        parent_slots: Option<&BTreeMap<&'a str, (Vec<&'a Node>, FastMap<String, SsrVal>, Option<&'a str>, &'a FastMap<String, usize>)>>,
        out: &mut String,
    ) {
        let loaded = &self.graph.components[comp_id];
        let comp = &loaded.component;
        let scope_attr = if !comp.styles.trim().is_empty() {
            Some(loaded.scope_attr.as_str())
        } else {
            None
        };

        let mut env = fast_map();
        let (route_val, params_val) = build_route_val(self.route_path, &fast_map());
        env.insert("$route".to_string(), route_val);
        env.insert("$params".to_string(), params_val);

        for st in &comp.states {
            let v = eval_ssr_expr(&st.initial_value, &env);
            env.insert(st.name.clone(), v);
        }
        // Also evaluate non-literal top-level `let`/`const` initializers from client `<script>` blocks
        for script in &comp.scripts {
            if script.lang == ScriptLang::Js && script.context == ScriptContext::Client {
                for raw_line in script.code.lines() {
                    if raw_line.starts_with(' ') || raw_line.starts_with('\t') {
                        continue;
                    }
                    let line = raw_line.trim();
                    let rest = line
                        .strip_prefix("let ")
                        .or_else(|| line.strip_prefix("const "))
                        .or_else(|| line.strip_prefix("var "));
                    if let Some(decl) = rest {
                        if let Some(eq_idx) = decl.find('=') {
                            let name = decl[..eq_idx].split(':').next().unwrap_or("").trim();
                            let rhs = decl[eq_idx + 1..].trim().trim_end_matches(';').trim();
                            if !name.is_empty()
                                && !rhs.is_empty()
                                && !env.contains_key(name)
                                && name
                                    .bytes()
                                    .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'$')
                            {
                                let v = eval_ssr_expr(rhs, &env);
                                if v != SsrVal::Null {
                                    env.insert(name.to_string(), v);
                                }
                            }
                        }
                    }
                }
            }
        }
        for prop in &comp.props {
            if let Some(pv) = passed_props.get(&prop.name) {
                env.insert(prop.name.clone(), pv.clone());
            } else if let Some(ref def) = prop.default_value {
                let v = eval_ssr_expr(def, &env);
                env.insert(prop.name.clone(), v);
            } else {
                env.insert(prop.name.clone(), SsrVal::Null);
            }
        }
        for der in &comp.derived {
            let v = eval_ssr_expr(&der.expression, &env);
            env.insert(der.name.clone(), v);
        }

        for node in &comp.root_nodes {
            self.render_node(node, &mut env, scope_attr, &loaded.child_imports, parent_slots, out);
        }
    }

    fn render_node(
        &self,
        node: &'a Node,
        env: &mut FastMap<String, SsrVal>,
        scope_attr: Option<&'a str>,
        child_imports: &'a FastMap<String, usize>,
        parent_slots: Option<&BTreeMap<&'a str, (Vec<&'a Node>, FastMap<String, SsrVal>, Option<&'a str>, &'a FastMap<String, usize>)>>,
        out: &mut String,
    ) {
        // Match client block boundaries. A local hydration mismatch is confined
        // to this container, even when a component renders several root nodes.
        let block = match node.node_type {
            NodeType::Element => matches!(node.tag.as_str(), "Router" | "Route")
                || child_imports.contains_key(&node.tag),
            NodeType::Text | NodeType::DynamicText => false,
            _ => true,
        };
        if block { out.push_str("<span style=\"display: contents;\">"); }
        self.render_content(node, env, scope_attr, child_imports, parent_slots, out);
        if block { out.push_str("</span>"); }
    }

    fn render_content(
        &self,
        node: &'a Node,
        env: &mut FastMap<String, SsrVal>,
        scope_attr: Option<&'a str>,
        child_imports: &'a FastMap<String, usize>,
        parent_slots: Option<&BTreeMap<&'a str, (Vec<&'a Node>, FastMap<String, SsrVal>, Option<&'a str>, &'a FastMap<String, usize>)>>,
        out: &mut String,
    ) {
        match node.node_type {
            NodeType::Text => {
                out.push_str(&node.content);
            }
            NodeType::DynamicText => {
                let val = eval_ssr_expr(&node.content, env);
                out.push_str(&escape_html_text(&val.to_display_string()));
            }
            NodeType::RawHtml => {
                let val = eval_ssr_expr(&node.content, env);
                out.push_str(&sanitize_html_ssr(&val.to_display_string()));
            }
            NodeType::IfBlock => {
                let cond_str = node.condition.as_deref().unwrap_or("true");
                let cond = eval_ssr_expr(cond_str, env);
                let branch = if cond.is_truthy() {
                    &node.consequent
                } else {
                    &node.alternate
                };
                for c in branch {
                    self.render_node(c, env, scope_attr, child_imports, parent_slots, out);
                }
            }
            NodeType::EachBlock => {
                let col_str = node.collection.as_deref().unwrap_or("[]");
                if let SsrVal::List(items) = eval_ssr_expr(col_str, env) {
                    let item_name = node.item_name.as_deref().unwrap_or("item");
                    let idx_name = node.index_name.as_deref();
                    let prev_item = env.get(item_name).cloned();
                    let prev_idx = idx_name.and_then(|k| env.get(k).cloned());
                    for (idx, item) in items.into_iter().enumerate() {
                        env.insert(item_name.to_string(), item);
                        if let Some(ik) = idx_name {
                            env.insert(ik.to_string(), SsrVal::Num(idx as f64));
                        }
                        for c in &node.children {
                            self.render_node(c, env, scope_attr, child_imports, parent_slots, out);
                        }
                    }
                    if let Some(pi) = prev_item {
                        env.insert(item_name.to_string(), pi);
                    } else {
                        env.remove(item_name);
                    }
                    if let Some(ik) = idx_name {
                        if let Some(px) = prev_idx {
                            env.insert(ik.to_string(), px);
                        } else {
                            env.remove(ik);
                        }
                    }
                }
            }
            NodeType::AwaitBlock => {
                // During build-time SSR, render the pending block
                for c in &node.children {
                    self.render_node(c, env, scope_attr, child_imports, parent_slots, out);
                }
            }
            NodeType::Slot => {
                let sname = if node.content.is_empty() {
                    "default"
                } else {
                    node.content.as_str()
                };
                if let Some(slots) = parent_slots {
                    if let Some((slot_nodes, slot_env, slot_scope, slot_imports)) = slots.get(sname) {
                        let mut env_copy = slot_env.clone();
                        for sn in slot_nodes {
                            self.render_node(sn, &mut env_copy, *slot_scope, slot_imports, None, out);
                        }
                        return;
                    }
                }
                for c in &node.children {
                    self.render_node(c, env, scope_attr, child_imports, parent_slots, out);
                }
            }
            NodeType::Element => {
                // Child component instance
                if let Some(&child_id) = child_imports.get(&node.tag) {
                    let mut passed = fast_map();
                    for attr in &node.attributes {
                        if attr.name == "slot" {
                            continue;
                        }
                        let ab = attr.value.as_bytes();
                        if ab.len() >= 2 && ab[0] == b'{' && ab[ab.len() - 1] == b'}' {
                            let val = eval_ssr_expr(&attr.value[1..attr.value.len() - 1], env);
                            passed.insert(attr.name.clone(), val);
                        } else if attr.value.is_empty() {
                            passed.insert(attr.name.clone(), SsrVal::Bool(true));
                        } else {
                            passed.insert(attr.name.clone(), SsrVal::Str(attr.value.clone()));
                        }
                    }
                    for b in &node.bindings {
                        let val = env.get(&b.variable).cloned().unwrap_or(SsrVal::Null);
                        passed.insert(b.property.clone(), val);
                    }
                    let mut slots_map: BTreeMap<
                        &'a str,
                        (Vec<&'a Node>, FastMap<String, SsrVal>, Option<&'a str>, &'a FastMap<String, usize>),
                    > = BTreeMap::new();
                    for child in &node.children {
                        let sname = child
                            .attributes
                            .iter()
                            .find(|a| a.name == "slot")
                            .map(|a| a.value.as_str())
                            .unwrap_or("default");
                        slots_map
                            .entry(sname)
                            .or_insert_with(|| (Vec::new(), env.clone(), scope_attr, child_imports))
                            .0
                            .push(child);
                    }
                    let slots_opt = if slots_map.is_empty() {
                        None
                    } else {
                        Some(&slots_map)
                    };
                    self.render_component(child_id, &passed, slots_opt, out);
                    return;
                }

                // Built-in `<Router>` exclusive switch
                if node.tag == "Router" {
                    let clean_path = self.route_path.split('?').next().unwrap_or("/");
                    for child in &node.children {
                        if child.node_type == NodeType::Element && child.tag == "Route" {
                            let pat = child
                                .attributes
                                .iter()
                                .find(|a| a.name == "path")
                                .map(|a| a.value.as_str())
                                .unwrap_or("/");
                            if let Some(matched_params) = match_route_pattern(pat, clean_path) {
                                let prev_route = env.get("$route").cloned();
                                let prev_params = env.get("$params").cloned();
                                let (rv, pv) = build_route_val(self.route_path, &matched_params);
                                env.insert("$route".to_string(), rv);
                                env.insert("$params".to_string(), pv);
                                for rc in &child.children {
                                    self.render_node(rc, env, scope_attr, child_imports, parent_slots, out);
                                }
                                if let Some(pr) = prev_route {
                                    env.insert("$route".to_string(), pr);
                                }
                                if let Some(pp) = prev_params {
                                    env.insert("$params".to_string(), pp);
                                }
                                break;
                            }
                        }
                    }
                    return;
                }

                // Standalone `<Route path="...">`
                if node.tag == "Route" {
                    let clean_path = self.route_path.split('?').next().unwrap_or("/");
                    let pat = node
                        .attributes
                        .iter()
                        .find(|a| a.name == "path")
                        .map(|a| a.value.as_str())
                        .unwrap_or("/");
                    if let Some(matched_params) = match_route_pattern(pat, clean_path) {
                        let prev_route = env.get("$route").cloned();
                        let prev_params = env.get("$params").cloned();
                        let (rv, pv) = build_route_val(self.route_path, &matched_params);
                        env.insert("$route".to_string(), rv);
                        env.insert("$params".to_string(), pv);
                        for rc in &node.children {
                            self.render_node(rc, env, scope_attr, child_imports, parent_slots, out);
                        }
                        if let Some(pr) = prev_route {
                            env.insert("$route".to_string(), pr);
                        }
                        if let Some(pp) = prev_params {
                            env.insert("$params".to_string(), pp);
                        }
                    }
                    return;
                }

                // Built-in `<Link to="...">` renders as `<a href="...">`
                let html_tag = if node.tag == "Link" { "a" } else { node.tag.as_str() };
                out.push('<');
                out.push_str(html_tag);
                if let Some(sa) = scope_attr {
                    out.push(' ');
                    out.push_str(sa);
                }

                let mut has_href = false;
                for attr in &node.attributes {
                    let target_name = if node.tag == "Link" && attr.name == "to" {
                        has_href = true;
                        "href"
                    } else {
                        if attr.name == "href" {
                            has_href = true;
                        }
                        attr.name.as_str()
                    };
                    let expand_attr = self.expand_groups
                        && (target_name == "class" || is_grouped_attributify_attr(html_tag, target_name));
                    let is_url = target_name.eq_ignore_ascii_case("href")
                        || target_name.eq_ignore_ascii_case("src")
                        || target_name.eq_ignore_ascii_case("action")
                        || target_name.eq_ignore_ascii_case("formaction");

                    let ab = attr.value.as_bytes();
                    if ab.len() >= 2 && ab[0] == b'{' && ab[ab.len() - 1] == b'}' {
                        let val = eval_ssr_expr(&attr.value[1..attr.value.len() - 1], env);
                        let raw_s = val.to_display_string();
                        let exp: Cow<'_, str> = if expand_attr && !raw_s.is_empty() {
                            expand_variant_groups_cow(&raw_s)
                        } else {
                            Cow::Borrowed(raw_s.as_str())
                        };
                        let safe = if is_url { sanitize_url_ssr(&exp) } else { exp };
                        out.push(' ');
                        out.push_str(target_name);
                        out.push_str("=\"");
                        out.push_str(&escape_html_text(&safe));
                        out.push('"');
                    } else if attr.value.is_empty() {
                        out.push(' ');
                        out.push_str(target_name);
                    } else {
                        let exp: Cow<'_, str> = if expand_attr {
                            expand_variant_groups_cow(&attr.value)
                        } else {
                            Cow::Borrowed(attr.value.as_str())
                        };
                        let safe = if is_url { sanitize_url_ssr(&exp) } else { exp };
                        out.push(' ');
                        out.push_str(target_name);
                        out.push_str("=\"");
                        out.push_str(&escape_html_text(&safe));
                        out.push('"');
                    }
                }
                if node.tag == "Link" && !has_href {
                    out.push_str(" href=\"/\"");
                }
                for b in &node.bindings {
                    if let Some(val) = env.get(&b.variable) {
                        if b.property == "value" {
                            out.push_str(" value=\"");
                            out.push_str(&escape_html_text(&val.to_display_string()));
                            out.push('"');
                        } else if b.property == "checked" && val.is_truthy() {
                            out.push_str(" checked");
                        }
                    }
                }

                if is_void_tag(html_tag) {
                    out.push_str(" />");
                } else {
                    out.push('>');
                    for c in &node.children {
                        self.render_node(c, env, scope_attr, child_imports, parent_slots, out);
                    }
                    out.push_str("</");
                    out.push_str(html_tag);
                    out.push('>');
                }
            }
        }
    }
}

/// Pre-renders the component graph into static HTML for a specific route path (e.g., `"/"`, `"/posts/rust"`).
pub fn render_graph_ssr(
    graph: &ResolvedComponentGraph,
    route_path: &str,
    expand_variant_groups: bool,
) -> String {
    if graph.components.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(1024);
    render_into(graph, route_path, expand_variant_groups, &mut out);
    out
}

pub(crate) fn render_into(graph: &ResolvedComponentGraph, route_path: &str, expand_groups: bool, out: &mut String) {
    out.clear();
    let ctx = SsrCtx { graph, route_path, expand_groups };
    ctx.render_component(0, &fast_map(), None, out);
}
