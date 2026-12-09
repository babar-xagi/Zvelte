use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use crate::compiler::tailwind::{
    breakpoint_weight_and_query, build_rule_with_variants, compile_tailwind, escape_css_ident,
    extract_quoted_tokens_from_expr, keyframe_css, resolve_color, resolve_radius, resolve_spacing,
    resolve_utility, split_variants_outside_brackets, ResolvedUtility, PREFLIGHT_CSS,
};
use crate::config::types::{TailwindConfig, UnoCssConfig};
use crate::fast_hash::{fast_map_cap, fast_set, fast_set_cap, FastMap, FastSet};
use crate::source::ast::{Component, Node, NodeType};

/// Combined CSS compilation result across Tailwind CSS and UnoCSS.
pub struct UnifiedCssOutput {
    pub processed_custom_style: String,
    pub base_css: String,
    pub utilities_css: String,
    pub tailwind_utilities: usize,
    pub unocss_rules: usize,
}

#[derive(Clone, Debug)]
struct CandidateMeta<'a> {
    token: Cow<'a, str>,
    from_variant_group: bool,
}

#[derive(Clone, Debug)]
struct AttributifyEntry<'a> {
    attr_name: &'a str,
    value_token: Option<Cow<'a, str>>,
}

#[inline]
fn is_attributify_prefix(s: &str) -> bool {
    matches!(
        s,
        "flex"
            | "grid"
            | "p"
            | "pa"
            | "m"
            | "ma"
            | "space"
            | "gap"
            | "text"
            | "c"
            | "color"
            | "font"
            | "fw"
            | "fs"
            | "lh"
            | "ws"
            | "ta"
            | "bg"
            | "border"
            | "b"
            | "bx"
            | "by"
            | "bt"
            | "br"
            | "bb"
            | "bl"
            | "rounded"
            | "rd"
            | "shadow"
            | "ring"
            | "op"
            | "opacity"
            | "divide"
            | "from"
            | "via"
            | "to"
            | "w"
            | "h"
            | "min-w"
            | "min-h"
            | "max-w"
            | "max-h"
            | "size"
            | "pos"
            | "inset"
            | "top"
            | "right"
            | "bottom"
            | "left"
            | "z"
            | "overflow"
            | "of"
            | "transition"
            | "duration"
            | "delay"
            | "animate"
            | "cursor"
            | "cur"
            | "select"
            | "scale"
            | "rotate"
            | "translate"
            | "items"
            | "justify"
            | "content"
            | "self"
            | "place"
            | "col"
            | "row"
            | "aspect"
            | "backdrop"
            | "blur"
            | "brightness"
            | "contrast"
            | "drop-shadow"
    )
}

#[inline]
fn is_variant_prefix(s: &str) -> bool {
    matches!(
        s,
        "hover"
            | "focus"
            | "focus-visible"
            | "focus-within"
            | "active"
            | "visited"
            | "disabled"
            | "enabled"
            | "checked"
            | "first"
            | "last"
            | "odd"
            | "even"
            | "open"
            | "dark"
            | "sm"
            | "md"
            | "lg"
            | "xl"
            | "2xl"
            | "max-sm"
            | "max-md"
            | "max-lg"
            | "max-xl"
            | "max-2xl"
            | "lt-sm"
            | "lt-md"
            | "lt-lg"
            | "lt-xl"
            | "lt-2xl"
            | "group-hover"
            | "group-focus"
            | "group-active"
            | "peer-checked"
            | "peer-focus"
            | "before"
            | "after"
            | "placeholder"
            | "hocus"
            | "children"
            | "not-first"
            | "not-last"
            | "not-disabled"
            | "not-checked"
    )
}

#[inline]
fn strip_unocss_prefix(s: &str) -> (&str, bool) {
    if let Some(rest) = s.strip_prefix("un-") {
        (rest, true)
    } else {
        (s, false)
    }
}

/// Checks if an attribute name is a standard HTML/DOM/event attribute that must NOT trigger UnoCSS Attributify.
pub fn is_standard_html_attr(tag: &str, name: &str) -> bool {
    let lower: Cow<'_, str> = if name.bytes().any(|b| b.is_ascii_uppercase()) {
        Cow::Owned(name.to_ascii_lowercase())
    } else {
        Cow::Borrowed(name)
    };
    let s = lower.as_ref();
    if s.starts_with("on")
        || s.starts_with("aria-")
        || s.starts_with("data-")
        || s.starts_with("bind:")
    {
        return true;
    }

    if (tag == "input" || tag == "select") && s == "size" {
        return true;
    }

    if matches!(
        tag,
        "svg"
            | "path"
            | "circle"
            | "rect"
            | "line"
            | "polygon"
            | "polyline"
            | "ellipse"
            | "g"
            | "defs"
            | "use"
    ) && matches!(
        s,
        "xmlns"
            | "viewbox"
            | "fill"
            | "stroke"
            | "stroke-width"
            | "stroke-linecap"
            | "stroke-linejoin"
            | "d"
            | "cx"
            | "cy"
            | "r"
            | "x"
            | "y"
            | "x1"
            | "y1"
            | "x2"
            | "y2"
            | "points"
    ) {
        return true;
    }

    matches!(
        s,
        "type"
            | "id"
            | "name"
            | "href"
            | "src"
            | "alt"
            | "title"
            | "value"
            | "placeholder"
            | "class"
            | "style"
            | "for"
            | "action"
            | "method"
            | "rel"
            | "target"
            | "role"
            | "tabindex"
            | "disabled"
            | "checked"
            | "readonly"
            | "required"
            | "multiple"
            | "selected"
            | "hidden"
            | "open"
            | "autofocus"
            | "controls"
            | "loop"
            | "muted"
            | "rows"
            | "cols"
            | "colspan"
            | "rowspan"
            | "min"
            | "max"
            | "step"
            | "pattern"
            | "width"
            | "height"
            | "accept"
            | "autocomplete"
            | "enctype"
            | "novalidate"
            | "download"
            | "lang"
            | "dir"
            | "slot"
            | "part"
            | "is"
            | "draggable"
            | "spellcheck"
            | "contenteditable"
    )
}

/// Returns true if an element attribute is a recognized grouped UnoCSS Attributify attribute.
#[inline]
pub fn is_grouped_attributify_attr(tag: &str, attr_name: &str) -> bool {
    if is_standard_html_attr(tag, attr_name) {
        return false;
    }
    let (clean, had_un) = strip_unocss_prefix(attr_name);
    had_un || is_attributify_prefix(clean) || is_variant_prefix(clean)
}

fn split_group_tokens(input: &str) -> Vec<&str> {
    let mut tokens = Vec::with_capacity(8);
    let mut start: Option<usize> = None;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    for (idx, &b) in input.as_bytes().iter().enumerate() {
        match b {
            b'[' => {
                if start.is_none() {
                    start = Some(idx);
                }
                bracket_depth += 1;
            }
            b']' => {
                bracket_depth = bracket_depth.saturating_sub(1);
            }
            b'(' if bracket_depth == 0 => {
                if start.is_none() {
                    start = Some(idx);
                }
                paren_depth += 1;
            }
            b')' if bracket_depth == 0 => {
                paren_depth = paren_depth.saturating_sub(1);
            }
            c if c.is_ascii_whitespace() && paren_depth == 0 && bracket_depth == 0 => {
                if let Some(s) = start.take() {
                    tokens.push(&input[s..idx]);
                }
            }
            _ => {
                if start.is_none() {
                    start = Some(idx);
                }
            }
        }
    }
    if let Some(s) = start {
        tokens.push(&input[s..]);
    }
    tokens
}

fn expand_single_token(tok: &str, depth: usize) -> Vec<String> {
    if depth >= 16 {
        return vec![tok.to_string()];
    }

    let bytes = tok.as_bytes();
    let mut bracket_depth = 0usize;
    let mut open_idx: Option<usize> = None;

    for (i, &b) in bytes.iter().enumerate() {
        match b {
            b'[' => bracket_depth += 1,
            b']' => bracket_depth = bracket_depth.saturating_sub(1),
            b'(' if bracket_depth == 0 && i > 0 && bytes[i - 1] == b':' => {
                open_idx = Some(i);
                break;
            }
            _ => {}
        }
    }

    let Some(lparen) = open_idx else {
        return vec![tok.to_string()];
    };

    let prefix = &tok[..lparen - 1]; // strip trailing ':'
    if prefix.is_empty() {
        return vec![tok.to_string()];
    }

    let mut paren_depth = 0usize;
    let mut b_depth = 0usize;
    let mut close_idx: Option<usize> = None;

    for (i, &b) in bytes.iter().enumerate().skip(lparen) {
        match b {
            b'[' => b_depth += 1,
            b']' => b_depth = b_depth.saturating_sub(1),
            b'(' if b_depth == 0 => paren_depth += 1,
            b')' if b_depth == 0 => {
                paren_depth = paren_depth.saturating_sub(1);
                if paren_depth == 0 {
                    close_idx = Some(i);
                    break;
                }
            }
            _ => {}
        }
    }

    let Some(rparen) = close_idx else {
        return vec![tok.to_string()];
    };

    let suffix = &tok[rparen + 1..];
    if !suffix.is_empty() && suffix != "!" {
        return vec![tok.to_string()];
    }

    let inner = &tok[lparen + 1..rparen];
    let mut out = Vec::new();
    for piece in split_group_tokens(inner) {
        for expanded in expand_single_token(piece, depth + 1) {
            let mut joined = String::with_capacity(prefix.len() + 1 + expanded.len() + 1);
            joined.push_str(prefix);
            joined.push(':');
            joined.push_str(&expanded);
            if suffix == "!" && !expanded.ends_with('!') {
                joined.push('!');
            }
            out.push(joined);
        }
    }

    if out.is_empty() {
        vec![tok.to_string()]
    } else {
        out
    }
}

#[inline]
fn is_single_space_normalized(s: &str) -> bool {
    let b = s.as_bytes();
    if b.is_empty() {
        return true;
    }
    if b[0].is_ascii_whitespace() || b[b.len() - 1].is_ascii_whitespace() {
        return false;
    }
    let mut prev_space = false;
    for &ch in b {
        if ch == b' ' {
            if prev_space {
                return false;
            }
            prev_space = true;
        } else if ch.is_ascii_whitespace() {
            return false;
        } else {
            prev_space = false;
        }
    }
    true
}

/// Zero-copy fast path for variant group expansion when no `(` exists and spaces are normalized.
pub(crate) fn expand_variant_groups_cow<'a>(input: &'a str) -> Cow<'a, str> {
    if !input.as_bytes().contains(&b'(') {
        if is_single_space_normalized(input) {
            return Cow::Borrowed(input);
        }
        let mut out = String::with_capacity(input.len());
        let mut first = true;
        for tok in input.split_ascii_whitespace() {
            if !first {
                out.push(' ');
            }
            first = false;
            out.push_str(tok);
        }
        return Cow::Owned(out);
    }

    let mut out = String::with_capacity(input.len() + 16);
    let mut first = true;
    for tok in split_group_tokens(input) {
        if !tok.as_bytes().contains(&b'(') {
            if !first {
                out.push(' ');
            }
            first = false;
            out.push_str(tok);
        } else {
            for exp in expand_single_token(tok, 0) {
                if !first {
                    out.push(' ');
                }
                first = false;
                out.push_str(&exp);
            }
        }
    }
    Cow::Owned(out)
}

/// Expands UnoCSS variant groups such as `hover:(bg-sky-500 text-white)` into flat class tokens.
/// Leaves arbitrary values like `bg-[rgb(1,2,3)]` or `[color:var(--x)]` untouched.
pub fn expand_variant_groups(input: &str) -> String {
    expand_variant_groups_cow(input).into_owned()
}

fn expand_template_chunk<'a>(chunk: &'a str) -> Cow<'a, str> {
    if chunk.is_empty() {
        return Cow::Borrowed(chunk);
    }
    let bytes = chunk.as_bytes();
    let mut lead_end = 0usize;
    while lead_end < bytes.len() && bytes[lead_end].is_ascii_whitespace() {
        lead_end += 1;
    }
    let mut trail_start = bytes.len();
    while trail_start > lead_end && bytes[trail_start - 1].is_ascii_whitespace() {
        trail_start -= 1;
    }
    let trimmed = &chunk[lead_end..trail_start];
    if trimmed.is_empty() {
        return Cow::Borrowed(chunk);
    }
    match expand_variant_groups_cow(trimmed) {
        Cow::Borrowed(_) => Cow::Borrowed(chunk),
        Cow::Owned(exp) => {
            let lead_ws = &chunk[..lead_end];
            let trail_ws = &chunk[trail_start..];
            let mut out = String::with_capacity(lead_ws.len() + exp.len() + trail_ws.len());
            out.push_str(lead_ws);
            out.push_str(&exp);
            out.push_str(trail_ws);
            Cow::Owned(out)
        }
    }
}

/// Zero-copy `&[u8]` scanner expanding variant groups inside string literals and template chunks.
pub(crate) fn expand_variant_groups_in_expr_cow<'a>(expr: &'a str) -> Cow<'a, str> {
    let bytes = expr.as_bytes();
    if !bytes.iter().any(|&b| b == b'"' || b == b'\'' || b == b'`') {
        return Cow::Borrowed(expr);
    }

    let len = bytes.len();
    let mut out: Option<String> = None;
    let mut last_copied = 0usize;
    let mut i = 0usize;

    while i < len {
        let b = bytes[i];
        if b == b'"' || b == b'\'' {
            let quote = b;
            i += 1;
            let lit_start = i;
            let mut lit_end = i;
            let mut closed = false;
            while i < len {
                let sb = bytes[i];
                if sb == b'\\' && i + 1 < len {
                    let ch_len = expr[i + 1..].chars().next().map_or(0, |c| c.len_utf8());
                    i += 1 + ch_len;
                    lit_end = i;
                    continue;
                }
                if sb == quote {
                    lit_end = i;
                    i += 1;
                    closed = true;
                    break;
                }
                i += 1;
                lit_end = i;
            }
            let literal = &expr[lit_start..lit_end];
            if let Cow::Owned(expanded) = expand_variant_groups_cow(literal) {
                let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 16));
                buf.push_str(&expr[last_copied..lit_start]);
                buf.push_str(&expanded);
                if closed {
                    buf.push(quote as char);
                    last_copied = i;
                } else {
                    buf.push(quote as char);
                    last_copied = lit_end;
                }
            } else if !closed {
                // Match original behavior which appends closing quote even on unclosed literal
                let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 2));
                buf.push_str(&expr[last_copied..lit_end]);
                buf.push(quote as char);
                last_copied = lit_end;
            }
        } else if b == b'`' {
            i += 1;
            let mut chunk_start = i;
            let mut closed = false;
            while i < len {
                let sb = bytes[i];
                if sb == b'\\' && i + 1 < len {
                    let ch_len = expr[i + 1..].chars().next().map_or(0, |c| c.len_utf8());
                    i += 1 + ch_len;
                    continue;
                }
                if sb == b'$' && i + 1 < len && bytes[i + 1] == b'{' {
                    let chunk = &expr[chunk_start..i];
                    if let Cow::Owned(exp_chunk) = expand_template_chunk(chunk) {
                        let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 16));
                        buf.push_str(&expr[last_copied..chunk_start]);
                        buf.push_str(&exp_chunk);
                        last_copied = i;
                    }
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
                    if let Cow::Owned(exp_inner) = expand_variant_groups_in_expr_cow(inner) {
                        let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 16));
                        buf.push_str(&expr[last_copied..inner_start]);
                        buf.push_str(&exp_inner);
                        last_copied = inner_end;
                    }
                    chunk_start = i;
                    continue;
                }
                if sb == b'`' {
                    let chunk = &expr[chunk_start..i];
                    if let Cow::Owned(exp_chunk) = expand_template_chunk(chunk) {
                        let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 16));
                        buf.push_str(&expr[last_copied..chunk_start]);
                        buf.push_str(&exp_chunk);
                        last_copied = i;
                    }
                    i += 1;
                    closed = true;
                    break;
                }
                i += 1;
            }
            if !closed {
                let chunk = &expr[chunk_start..len];
                if let Cow::Owned(exp_chunk) = expand_template_chunk(chunk) {
                    let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 16));
                    buf.push_str(&expr[last_copied..chunk_start]);
                    buf.push_str(&exp_chunk);
                    buf.push('`');
                    last_copied = len;
                } else {
                    let buf = out.get_or_insert_with(|| String::with_capacity(expr.len() + 2));
                    buf.push_str(&expr[last_copied..len]);
                    buf.push('`');
                    last_copied = len;
                }
            }
        } else {
            i += 1;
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

/// Expands variant groups inside string literals and template chunks of a JS expression.
pub fn expand_variant_groups_in_expr(expr: &str) -> String {
    expand_variant_groups_in_expr_cow(expr).into_owned()
}

#[inline]
fn resolve_prefixed_utility(prefix: &str, rest: &str) -> Option<ResolvedUtility> {
    let total = prefix.len() + rest.len();
    if total <= 96 {
        let mut buf = [0u8; 96];
        buf[..prefix.len()].copy_from_slice(prefix.as_bytes());
        buf[prefix.len()..total].copy_from_slice(rest.as_bytes());
        // SAFETY: both `prefix` and `rest` are valid UTF-8 `&str` slices.
        let combined = unsafe { std::str::from_utf8_unchecked(&buf[..total]) };
        resolve_utility(combined)
    } else {
        let mut s = String::with_capacity(total);
        s.push_str(prefix);
        s.push_str(rest);
        resolve_utility(&s)
    }
}

/// Resolves UnoCSS preset-uno / preset-wind utilities plus standard Tailwind utilities.
/// Returns `(resolved_utility, is_unocss_specific)`.
pub(crate) fn resolve_unocss_utility(raw_utility: &str) -> Option<(ResolvedUtility, bool)> {
    let (clean, had_un) = strip_unocss_prefix(raw_utility);
    if let Some(tw) = resolve_utility(clean) {
        return Some((tw, had_un));
    }

    // Flex / Grid preset conveniences
    let preset_layout = match clean {
        "flex-center" => Some(ResolvedUtility::many(vec![
            ("display", "flex".into()),
            ("justify-content", "center".into()),
            ("align-items", "center".into()),
        ])),
        "inline-flex-center" => Some(ResolvedUtility::many(vec![
            ("display", "inline-flex".into()),
            ("justify-content", "center".into()),
            ("align-items", "center".into()),
        ])),
        "flex-col-center" => Some(ResolvedUtility::many(vec![
            ("display", "flex".into()),
            ("flex-direction", "column".into()),
            ("justify-content", "center".into()),
            ("align-items", "center".into()),
        ])),
        "flex-between" => Some(ResolvedUtility::many(vec![
            ("display", "flex".into()),
            ("justify-content", "space-between".into()),
            ("align-items", "center".into()),
        ])),
        "flex-around" => Some(ResolvedUtility::many(vec![
            ("display", "flex".into()),
            ("justify-content", "space-around".into()),
            ("align-items", "center".into()),
        ])),
        "grid-center" => Some(ResolvedUtility::many(vec![
            ("display", "grid".into()),
            ("place-items", "center".into()),
        ])),
        "ma" | "m-a" => Some(ResolvedUtility::one("margin", "auto")),
        "mxa" | "mx-a" | "m-x-a" => Some(ResolvedUtility::many(vec![
            ("margin-left", "auto".into()),
            ("margin-right", "auto".into()),
        ])),
        "mya" | "my-a" | "m-y-a" => Some(ResolvedUtility::many(vec![
            ("margin-top", "auto".into()),
            ("margin-bottom", "auto".into()),
        ])),
        "mta" | "mt-a" | "m-t-a" => Some(ResolvedUtility::one("margin-top", "auto")),
        "mba" | "mb-a" | "m-b-a" => Some(ResolvedUtility::one("margin-bottom", "auto")),
        "mla" | "ml-a" | "m-l-a" => Some(ResolvedUtility::one("margin-left", "auto")),
        "mra" | "mr-a" | "m-r-a" => Some(ResolvedUtility::one("margin-right", "auto")),
        "fs-italic" => Some(ResolvedUtility::one("font-style", "italic")),
        "fs-normal" => Some(ResolvedUtility::one("font-style", "normal")),
        "ta-left" => Some(ResolvedUtility::one("text-align", "left")),
        "ta-center" => Some(ResolvedUtility::one("text-align", "center")),
        "ta-right" => Some(ResolvedUtility::one("text-align", "right")),
        "ta-justify" => Some(ResolvedUtility::one("text-align", "justify")),
        "ta-start" => Some(ResolvedUtility::one("text-align", "start")),
        "ta-end" => Some(ResolvedUtility::one("text-align", "end")),
        "pos-relative" => Some(ResolvedUtility::one("position", "relative")),
        "pos-absolute" => Some(ResolvedUtility::one("position", "absolute")),
        "pos-fixed" => Some(ResolvedUtility::one("position", "fixed")),
        "pos-sticky" => Some(ResolvedUtility::one("position", "sticky")),
        "pos-static" => Some(ResolvedUtility::one("position", "static")),
        "rd" => resolve_utility("rounded"),
        "b" => resolve_utility("border"),
        "bx" => resolve_utility("border-x"),
        "by" => resolve_utility("border-y"),
        "bt" => resolve_utility("border-t"),
        "br" => resolve_utility("border-r"),
        "bb" => resolve_utility("border-b"),
        "bl" => resolve_utility("border-l"),
        _ => None,
    };
    if let Some(res) = preset_layout {
        return Some((res, true));
    }

    // Prefix shorthand delegations into tailwind::resolve_utility (stack-allocated!)
    let res = if let Some(rest) = clean.strip_prefix("pa-") {
        resolve_prefixed_utility("p-", rest)
    } else if let Some(rest) = clean.strip_prefix("c-") {
        resolve_prefixed_utility("text-", rest)
    } else if let Some(rest) = clean.strip_prefix("color-") {
        resolve_prefixed_utility("text-", rest)
    } else if let Some(rest) = clean.strip_prefix("op-") {
        resolve_prefixed_utility("opacity-", rest)
    } else if let Some(rest) = clean.strip_prefix("fw-") {
        resolve_prefixed_utility("font-", rest)
    } else if let Some(rest) = clean.strip_prefix("lh-") {
        resolve_prefixed_utility("leading-", rest)
    } else if let Some(rest) = clean.strip_prefix("ws-") {
        resolve_prefixed_utility("whitespace-", rest)
    } else if let Some(rest) = clean.strip_prefix("cur-") {
        resolve_prefixed_utility("cursor-", rest)
    } else if let Some(rest) = clean.strip_prefix("of-") {
        resolve_prefixed_utility("overflow-", rest)
    } else if let Some(rest) = clean.strip_prefix("rd-") {
        resolve_prefixed_utility("rounded-", rest)
    } else if let Some(rest) = clean.strip_prefix("pos-") {
        resolve_utility(rest)
    } else if let Some(rest) = clean.strip_prefix("b-") {
        resolve_prefixed_utility("border-", rest)
    } else if let Some(rest) = clean.strip_prefix("bx-") {
        resolve_prefixed_utility("border-x-", rest)
    } else if let Some(rest) = clean.strip_prefix("by-") {
        resolve_prefixed_utility("border-y-", rest)
    } else if let Some(rest) = clean.strip_prefix("bt-") {
        resolve_prefixed_utility("border-t-", rest)
    } else if let Some(rest) = clean.strip_prefix("br-") {
        resolve_prefixed_utility("border-r-", rest)
    } else if let Some(rest) = clean.strip_prefix("bb-") {
        resolve_prefixed_utility("border-b-", rest)
    } else if let Some(rest) = clean.strip_prefix("bl-") {
        resolve_prefixed_utility("border-l-", rest)
    } else {
        None
    };

    res.map(|r| (r, true))
}

#[inline]
fn lt_breakpoint_query(bp: &str) -> Option<&'static str> {
    match bp {
        "lt-sm" => Some("@media (max-width: 639.9px)"),
        "lt-md" => Some("@media (max-width: 767.9px)"),
        "lt-lg" => Some("@media (max-width: 1023.9px)"),
        "lt-xl" => Some("@media (max-width: 1279.9px)"),
        "lt-2xl" => Some("@media (max-width: 1535.9px)"),
        _ => None,
    }
}

/// Strips leading and/or trailing `!` important markers from a raw token or utility segment.
#[inline]
fn parse_important_and_core<'a>(parts: &[&'a str]) -> Option<(bool, &'a str)> {
    let raw_last = *parts.last()?;
    let mut important = false;
    let mut core = raw_last;

    if let Some(stripped) = core.strip_prefix('!') {
        important = true;
        core = stripped;
    }
    if let Some(stripped) = core.strip_suffix('!') {
        important = true;
        core = stripped;
    }
    if parts.first().is_some_and(|p| p.starts_with('!')) {
        important = true;
    }
    if core.is_empty() {
        return None;
    }
    Some((important, core))
}

fn normalize_variants<'a>(
    raw_variants: &[&'a str],
    resolved: &mut ResolvedUtility,
) -> (Vec<&'a str>, Vec<&'static str>, bool) {
    if raw_variants.is_empty() {
        return (Vec::new(), Vec::new(), false);
    }
    let mut normalized: Vec<&'a str> = Vec::with_capacity(raw_variants.len());
    let mut lt_queries: Vec<&'static str> = Vec::new();
    let mut used_uno_variant = false;

    for &v in raw_variants {
        let (clean_v, had_un) = strip_unocss_prefix(v);
        let clean_v = clean_v.strip_prefix('!').unwrap_or(clean_v);
        if had_un {
            used_uno_variant = true;
        }
        if let Some(mq) = lt_breakpoint_query(clean_v) {
            lt_queries.push(mq);
            used_uno_variant = true;
        } else if clean_v == "hocus" {
            normalized.push("[&:is(:hover,:focus)]");
            used_uno_variant = true;
        } else if clean_v == "not-first" {
            normalized.push("[&:not(:first-child)]");
            used_uno_variant = true;
        } else if clean_v == "not-last" {
            normalized.push("[&:not(:last-child)]");
            used_uno_variant = true;
        } else if clean_v == "not-disabled" {
            normalized.push("[&:not(:disabled)]");
            used_uno_variant = true;
        } else if clean_v == "not-checked" {
            normalized.push("[&:not(:checked)]");
            used_uno_variant = true;
        } else if clean_v == "children" {
            if resolved.child_combinator.is_none() {
                resolved.child_combinator = Some(" > *");
            }
            used_uno_variant = true;
        } else if clean_v == "all" {
            if resolved.child_combinator.is_none() {
                resolved.child_combinator = Some(" *");
            }
            used_uno_variant = true;
        } else {
            normalized.push(clean_v);
        }
    }

    (normalized, lt_queries, used_uno_variant)
}

fn compile_rule_with_all_variants(
    selector_base: &str,
    raw_variants: &[&str],
    important: bool,
    mut resolved: ResolvedUtility,
    dark_mode: &str,
) -> Option<(u8, Vec<String>, String, Option<&'static str>, bool)> {
    if raw_variants.is_empty() {
        let (weight, mqs, rule, kf) =
            build_rule_with_variants(selector_base, &[], important, resolved, dark_mode)?;
        return Some((weight, mqs, rule, kf, false));
    }
    let (norm_vars, lt_queries, used_uno_variant) = normalize_variants(raw_variants, &mut resolved);
    let (mut weight, mut mqs, rule, kf) =
        build_rule_with_variants(selector_base, &norm_vars, important, resolved, dark_mode)?;

    if !lt_queries.is_empty() {
        weight = weight.max(1);
        for mq in lt_queries {
            mqs.push(mq.to_string());
        }
    }

    Some((weight, mqs, rule, kf, used_uno_variant))
}

fn push_class_tokens<'a>(
    raw: &'a str,
    out: &mut Vec<CandidateMeta<'a>>,
    seen: &mut FastSet<Cow<'a, str>>,
    enable_groups: bool,
) {
    if enable_groups && raw.as_bytes().contains(&b'(') {
        for tok in split_group_tokens(raw) {
            if !tok.as_bytes().contains(&b'(') {
                let c = Cow::Borrowed(tok);
                if seen.insert(c.clone()) {
                    out.push(CandidateMeta {
                        token: c,
                        from_variant_group: false,
                    });
                }
            } else {
                let expanded = expand_single_token(tok, 0);
                let had_group = expanded.len() > 1 || expanded.first().is_some_and(|e| e != tok);
                for piece in expanded {
                    if !seen.contains(piece.as_str()) {
                        let c: Cow<'a, str> = Cow::Owned(piece);
                        seen.insert(c.clone());
                        out.push(CandidateMeta {
                            token: c,
                            from_variant_group: had_group,
                        });
                    }
                }
            }
        }
    } else {
        for tok in raw.split_whitespace() {
            let c = Cow::Borrowed(tok);
            if seen.insert(c.clone()) {
                out.push(CandidateMeta {
                    token: c,
                    from_variant_group: false,
                });
            }
        }
    }
}

fn push_expr_class_candidates<'a>(
    expr: &str,
    enable_groups: bool,
    out: &mut Vec<CandidateMeta<'a>>,
    seen: &mut FastSet<Cow<'a, str>>,
) {
    let mut orig_tokens = Vec::new();
    let mut orig_seen = fast_set();
    extract_quoted_tokens_from_expr(expr, &mut orig_tokens, &mut orig_seen);

    if enable_groups && expr.contains(":(") {
        let expanded_expr = expand_variant_groups_in_expr_cow(expr);
        let mut exp_tokens = Vec::new();
        let mut exp_seen = fast_set();
        extract_quoted_tokens_from_expr(&expanded_expr, &mut exp_tokens, &mut exp_seen);
        for tok in exp_tokens {
            let from_group = !orig_seen.contains(&tok);
            if !seen.contains(tok.as_str()) {
                let c: Cow<'a, str> = Cow::Owned(tok);
                seen.insert(c.clone());
                out.push(CandidateMeta {
                    token: c,
                    from_variant_group: from_group,
                });
            }
        }
    } else {
        for tok in orig_tokens {
            if !seen.contains(tok.as_str()) {
                let c: Cow<'a, str> = Cow::Owned(tok);
                seen.insert(c.clone());
                out.push(CandidateMeta {
                    token: c,
                    from_variant_group: false,
                });
            }
        }
    }
}

fn collect_attributify_candidates<'a>(
    nodes: &'a [Node],
    config: &UnoCssConfig,
    class_candidates: &mut Vec<CandidateMeta<'a>>,
    class_seen: &mut FastSet<Cow<'a, str>>,
    attr_candidates: &mut Vec<AttributifyEntry<'a>>,
    attr_seen: &mut FastSet<(&'a str, Option<Cow<'a, str>>)>,
) {
    for node in nodes {
        let tag = node.tag.as_str();
        let is_custom_component = node.node_type == NodeType::Slot
            || tag.as_bytes().first().is_some_and(|b| b.is_ascii_uppercase());
        for attr in &node.attributes {
            let aname = attr.name.as_str();
            if aname == "class" {
                let aval = attr.value.as_str();
                let ab = aval.as_bytes();
                if ab.len() >= 2 && ab[0] == b'{' && ab[ab.len() - 1] == b'}' {
                    push_expr_class_candidates(aval, config.variant_group, class_candidates, class_seen);
                } else {
                    push_class_tokens(aval, class_candidates, class_seen, config.variant_group);
                }
                continue;
            }

            if is_custom_component || !config.attributify || is_standard_html_attr(tag, aname) {
                continue;
            }

            if attr.value.is_empty() {
                // Boolean valueless attribute: `<div flex items-center p-4 hover:bg-slate-800>`
                if attr_seen.insert((aname, None)) {
                    attr_candidates.push(AttributifyEntry {
                        attr_name: aname,
                        value_token: None,
                    });
                }
            } else if is_grouped_attributify_attr(tag, aname) {
                let aval = attr.value.as_str();
                let ab = aval.as_bytes();
                if ab.len() >= 2 && ab[0] == b'{' && ab[ab.len() - 1] == b'}' {
                    let expr = if config.variant_group {
                        expand_variant_groups_in_expr_cow(aval)
                    } else {
                        Cow::Borrowed(aval)
                    };
                    let mut tokens: Vec<String> = Vec::new();
                    let mut raw_seen = fast_set();
                    extract_quoted_tokens_from_expr(&expr, &mut tokens, &mut raw_seen);
                    for tok in tokens {
                        let c: Cow<'a, str> = Cow::Owned(tok);
                        if attr_seen.insert((aname, Some(c.clone()))) {
                            attr_candidates.push(AttributifyEntry {
                                attr_name: aname,
                                value_token: Some(c),
                            });
                        }
                    }
                } else if config.variant_group && ab.contains(&b'(') {
                    for t in split_group_tokens(aval) {
                        for tok in expand_single_token(t, 0) {
                            let c: Cow<'a, str> = Cow::Owned(tok);
                            if attr_seen.insert((aname, Some(c.clone()))) {
                                attr_candidates.push(AttributifyEntry {
                                    attr_name: aname,
                                    value_token: Some(c),
                                });
                            }
                        }
                    }
                } else {
                    for tok in aval.split_whitespace() {
                        let c = Cow::Borrowed(tok);
                        if attr_seen.insert((aname, Some(c.clone()))) {
                            attr_candidates.push(AttributifyEntry {
                                attr_name: aname,
                                value_token: Some(c),
                            });
                        }
                    }
                }
            }
        }

        if node.node_type == NodeType::DynamicText && node.content.contains("class") {
            push_expr_class_candidates(
                &node.content,
                config.variant_group,
                class_candidates,
                class_seen,
            );
        }

        if !node.children.is_empty() {
            collect_attributify_candidates(
                &node.children,
                config,
                class_candidates,
                class_seen,
                attr_candidates,
                attr_seen,
            );
        }
        if !node.consequent.is_empty() {
            collect_attributify_candidates(
                &node.consequent,
                config,
                class_candidates,
                class_seen,
                attr_candidates,
                attr_seen,
            );
        }
        if !node.alternate.is_empty() {
            collect_attributify_candidates(
                &node.alternate,
                config,
                class_candidates,
                class_seen,
                attr_candidates,
                attr_seen,
            );
        }
    }
}

fn expand_shortcut_leaf_tokens<'a>(
    name: &str,
    shortcuts: &FastMap<&'a str, &'a str>,
    outer_variants: &[String],
    outer_important: bool,
    visited: &mut FastSet<String>,
    depth: usize,
    out: &mut Vec<(Vec<String>, bool, String)>,
) {
    if depth >= 8 || !visited.insert(name.to_string()) {
        return;
    }

    if let Some(&def) = shortcuts.get(name) {
        let expanded = expand_variant_groups_cow(def);
        for tok in expanded.split_whitespace() {
            let parts = split_variants_outside_brackets(tok);
            let Some((inner_imp, inner_core)) = parse_important_and_core(&parts) else {
                continue;
            };
            let (clean_inner, _) = strip_unocss_prefix(inner_core);

            let mut combined_vars: Vec<String> = Vec::with_capacity(outer_variants.len() + parts.len() - 1);
            combined_vars.extend_from_slice(outer_variants);
            for &v in &parts[..parts.len() - 1] {
                combined_vars.push(v.to_string());
            }
            let combined_imp = outer_important || inner_imp;

            if shortcuts.contains_key(clean_inner) {
                expand_shortcut_leaf_tokens(
                    clean_inner,
                    shortcuts,
                    &combined_vars,
                    combined_imp,
                    visited,
                    depth + 1,
                    out,
                );
            } else {
                out.push((combined_vars, combined_imp, clean_inner.to_string()));
            }
        }
    }

    visited.remove(name);
}

fn resolve_theme_lookup(path: &str) -> Option<String> {
    if let Some(rest) = path.strip_prefix("colors.") {
        if rest.as_bytes().contains(&b'.') {
            let token = rest.replace('.', "-");
            return resolve_color(&token);
        }
        return resolve_color(rest);
    }
    if let Some(rest) = path.strip_prefix("spacing.") {
        return resolve_spacing(rest);
    }
    if let Some(rest) = path.strip_prefix("borderRadius.") {
        return resolve_radius(rest).map(|s| s.to_string());
    }
    if let Some(rest) = path.strip_prefix("breakpoints.") {
        return match rest {
            "sm" => Some("640px".to_string()),
            "md" => Some("768px".to_string()),
            "lg" => Some("1024px".to_string()),
            "xl" => Some("1280px".to_string()),
            "2xl" => Some("1536px".to_string()),
            _ => None,
        };
    }
    None
}

fn replace_theme_calls<'a>(line: &'a str) -> (Cow<'a, str>, bool) {
    if !line.contains("theme(") {
        return (Cow::Borrowed(line), false);
    }
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    let mut changed = false;

    while let Some(idx) = rest.find("theme(") {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + "theme(".len()..];
        if let Some(end_paren) = after.find(')') {
            let arg = after[..end_paren]
                .trim()
                .trim_matches('\'')
                .trim_matches('"');
            if let Some(val) = resolve_theme_lookup(arg) {
                out.push_str(&val);
                changed = true;
                rest = &after[end_paren + 1..];
                continue;
            }
        }
        out.push_str("theme(");
        rest = after;
    }
    out.push_str(rest);
    (Cow::Owned(out), changed)
}

fn expand_apply_tokens(
    tokens_str: &str,
    indent: &str,
    shortcuts: &FastMap<&str, &str>,
    keyframes: &mut FastSet<&'static str>,
) -> (String, bool) {
    let mut out = String::with_capacity(tokens_str.len() * 2);
    let mut used_uno = false;
    let expanded = expand_variant_groups_cow(tokens_str);
    if expanded.as_ref() != tokens_str {
        used_uno = true;
    }

    for tok in expanded.split_whitespace() {
        let (clean, had_un) = strip_unocss_prefix(tok.trim_end_matches('!'));
        let has_bang = tok.ends_with('!') || tok.starts_with('!');
        let clean = clean.strip_prefix('!').unwrap_or(clean);
        if had_un || tok.ends_with('!') {
            used_uno = true;
        }

        if shortcuts.contains_key(clean) {
            used_uno = true;
            let mut leaves = Vec::new();
            let mut visited = fast_set();
            expand_shortcut_leaf_tokens(clean, shortcuts, &[], has_bang, &mut visited, 0, &mut leaves);
            for (vars, imp, leaf) in leaves {
                if !vars.is_empty() {
                    continue;
                }
                if let Some((resolved, _)) = resolve_unocss_utility(&leaf) {
                    if let Some(kf) = resolved.needs_keyframe {
                        keyframes.insert(kf);
                    }
                    let bang = if imp { " !important" } else { "" };
                    for (p, v) in resolved.decls {
                        let _ = writeln!(out, "{}{}: {}{};", indent, p, v, bang);
                    }
                }
            }
        } else if let Some((resolved, is_uno)) = resolve_unocss_utility(clean) {
            if is_uno {
                used_uno = true;
            }
            if let Some(kf) = resolved.needs_keyframe {
                keyframes.insert(kf);
            }
            let bang = if has_bang { " !important" } else { "" };
            for (p, v) in resolved.decls {
                let _ = writeln!(out, "{}{}: {}{};", indent, p, v, bang);
            }
        }
    }

    (out, used_uno)
}

struct CssDirectiveOutcome {
    processed_css: String,
    had_tw_directives: bool,
    had_uno_directives: bool,
    keyframes: FastSet<&'static str>,
}

fn process_css_directives(
    raw_css: &str,
    shortcuts: &FastMap<&str, &str>,
) -> CssDirectiveOutcome {
    // Fast path: plain CSS without @directives, --at-apply:, theme(), or \r
    if raw_css.is_empty() {
        return CssDirectiveOutcome {
            processed_css: String::new(),
            had_tw_directives: false,
            had_uno_directives: false,
            keyframes: fast_set(),
        };
    }
    let bytes = raw_css.as_bytes();
    if !bytes.contains(&b'@')
        && !bytes.contains(&b'\r')
        && !raw_css.contains("--at-apply:")
        && !raw_css.contains("theme(")
    {
        return CssDirectiveOutcome {
            processed_css: raw_css.trim().to_string(),
            had_tw_directives: false,
            had_uno_directives: false,
            keyframes: fast_set(),
        };
    }

    let mut out = String::with_capacity(raw_css.len());
    let mut had_tw = false;
    let mut had_uno = false;
    let mut keyframes = fast_set();

    for raw_line in raw_css.lines() {
        let (line_with_theme, used_theme) = replace_theme_calls(raw_line);
        if used_theme {
            had_uno = true;
        }
        let line_ref = line_with_theme.as_ref();
        let trimmed = line_ref.trim();
        let indent_end = line_ref
            .find(|c: char| !c.is_whitespace())
            .unwrap_or(line_ref.len());
        let indent = &line_ref[..indent_end];

        if matches!(
            trimmed,
            "@tailwind base;"
                | "@tailwind components;"
                | "@tailwind utilities;"
                | "@import \"tailwindcss\";"
                | "@import 'tailwindcss';"
        ) {
            had_tw = true;
            continue;
        }

        if matches!(
            trimmed,
            "@unocss;"
                | "@unocss preflights;"
                | "@unocss default;"
                | "@unocss all;"
                | "@unocss safelist;"
                | "@import \"unocss\";"
                | "@import 'unocss';"
                | "@import \"@unocss/reset/tailwind.css\";"
                | "@import '@unocss/reset/tailwind.css';"
        ) {
            had_uno = true;
            continue;
        }

        if let Some(after_screen) = trimmed.strip_prefix("@screen ") {
            let mut parts = after_screen.splitn(2, '{');
            let bp = parts.next().unwrap_or("").trim();
            let rest = parts.next().unwrap_or("");
            if let Some(mq) = lt_breakpoint_query(bp)
                .or_else(|| breakpoint_weight_and_query(bp).map(|(_, q)| q))
            {
                had_uno = true;
                let _ = writeln!(out, "{}{} {{{}", indent, mq, rest);
                continue;
            }
        }

        if let Some(after_at_apply) = trimmed.strip_prefix("--at-apply:") {
            had_uno = true;
            let tokens_str = after_at_apply.trim_end_matches(';').trim();
            let (expanded_decls, _) =
                expand_apply_tokens(tokens_str, indent, shortcuts, &mut keyframes);
            out.push_str(&expanded_decls);
            continue;
        }

        if let Some(after_apply) = trimmed.strip_prefix("@apply ") {
            let tokens_str = after_apply.trim_end_matches(';').trim();
            let (expanded_decls, used_uno) =
                expand_apply_tokens(tokens_str, indent, shortcuts, &mut keyframes);
            if used_uno {
                had_uno = true;
            } else {
                had_tw = true;
            }
            out.push_str(&expanded_decls);
            continue;
        }

        // Single-line rule containing inline `--at-apply:`
        if let Some(idx) = trimmed.find("--at-apply:") {
            let prefix = &trimmed[..idx];
            let rest = &trimmed[idx + "--at-apply:".len()..];
            if let Some(semi) = rest.find(';') {
                let tokens_str = rest[..semi].trim();
                let suffix = &rest[semi + 1..];
                let (expanded_decls, _) =
                    expand_apply_tokens(tokens_str, "", shortcuts, &mut keyframes);
                let inline_decls = expanded_decls.replace('\n', " ");
                had_uno = true;
                let _ = writeln!(out, "{}{}{}{}", indent, prefix, inline_decls.trim(), suffix);
                continue;
            }
        }

        out.push_str(line_ref);
        out.push('\n');
    }

    CssDirectiveOutcome {
        processed_css: out.trim().to_string(),
        had_tw_directives: had_tw,
        had_uno_directives: had_uno,
        keyframes,
    }
}

#[inline]
fn resolve_uno_join(parts: &[&str]) -> Option<(ResolvedUtility, bool)> {
    let total: usize = parts.iter().map(|s| s.len()).sum();
    if total <= 96 {
        let mut buf = [0u8; 96];
        let mut pos = 0usize;
        for s in parts {
            buf[pos..pos + s.len()].copy_from_slice(s.as_bytes());
            pos += s.len();
        }
        let candidate = unsafe { std::str::from_utf8_unchecked(&buf[..total]) };
        resolve_unocss_utility(candidate).map(|(r, _)| (r, true))
    } else {
        let mut s = String::with_capacity(total);
        for p in parts {
            s.push_str(p);
        }
        resolve_unocss_utility(&s).map(|(r, _)| (r, true))
    }
}

fn try_resolve_grouped_utility(attr_clean: &str, core: &str) -> Option<(ResolvedUtility, bool)> {
    if core == "~" {
        return resolve_unocss_utility(attr_clean).map(|(r, _)| (r, true));
    }

    if let Some(after_neg) = core.strip_prefix('-') {
        if let Some(res) = resolve_uno_join(&["-", attr_clean, "-", after_neg]) {
            return Some(res);
        }
        if let Some(res) = resolve_uno_join(&["-", attr_clean, after_neg]) {
            return Some(res);
        }
    } else {
        if let Some(res) = resolve_uno_join(&[attr_clean, "-", core]) {
            return Some(res);
        }
        if matches!(attr_clean, "p" | "m" | "b") {
            if let Some(res) = resolve_uno_join(&[attr_clean, core]) {
                return Some(res);
            }
        }
    }

    if matches!(attr_clean, "flex" | "grid")
        && (core.starts_with("items-")
            || core.starts_with("justify-")
            || core.starts_with("content-")
            || core.starts_with("self-")
            || core.starts_with("place-")
            || core.starts_with("gap-"))
    {
        if let Some((res, _)) = resolve_unocss_utility(core) {
            return Some((res, true));
        }
    }
    if attr_clean == "border" && core.starts_with("rounded") {
        if let Some((res, _)) = resolve_unocss_utility(core) {
            return Some((res, true));
        }
    }

    None
}

fn escape_attr_value_word(val: &str) -> Cow<'_, str> {
    if !val.as_bytes().iter().any(|&b| b == b'\\' || b == b'"') {
        return Cow::Borrowed(val);
    }
    Cow::Owned(val.replace('\\', "\\\\").replace('"', "\\\""))
}

fn run_external_unocss_cli(dir: &Path) -> Result<String, String> {
    let tmp_dir = dir.join(".zvelte/uno_tmp");
    std::fs::create_dir_all(&tmp_dir)
        .map_err(|e| format!("failed to prepare unocss temp dir: {}", e))?;

    let out_path = tmp_dir.join("uno.css");
    let content_path = dir.join("app.zvelte");

    let output = Command::new("unocss")
        .args([
            &content_path.to_string_lossy(),
            "-o",
            &out_path.to_string_lossy(),
        ])
        .output()
        .map_err(|e| format!("failed to run 'unocss' CLI (mode='cli'): {}", e))?;

    if !output.status.success() {
        return Err(format!(
            "unocss CLI exited with error: {}",
            String::from_utf8_lossy(&output.stderr)
        ));
    }

    let generated = std::fs::read_to_string(&out_path).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(&tmp_dir);
    Ok(generated)
}

/// Unified Tailwind CSS + UnoCSS compilation pass for a parsed Zvelte component.
pub fn compile_all_styles(
    comp: &Component,
    tw_cfg: &TailwindConfig,
    uno_cfg: &UnoCssConfig,
    project_dir: Option<&Path>,
) -> Result<UnifiedCssOutput, String> {
    compile_all_styles_multi(
        &[comp.root_nodes.as_slice()],
        &comp.styles,
        tw_cfg,
        uno_cfg,
        project_dir,
    )
}

/// Zero-clone unified Tailwind CSS + UnoCSS compilation across multiple AST node slices.
pub fn compile_all_styles_multi(
    node_slices: &[&[Node]],
    raw_styles: &str,
    tw_cfg: &TailwindConfig,
    uno_cfg: &UnoCssConfig,
    project_dir: Option<&Path>,
) -> Result<UnifiedCssOutput, String> {
    // External UnoCSS CLI mode when explicitly configured
    if uno_cfg.enabled && uno_cfg.mode == "cli" {
        let mut shortcuts = fast_map_cap(uno_cfg.shortcuts.len());
        for (k, v) in &uno_cfg.shortcuts {
            shortcuts.insert(k.as_str(), v.as_str());
        }
        let css_dir = process_css_directives(raw_styles, &shortcuts);
        if let Some(dir) = project_dir {
            let cli_css = run_external_unocss_cli(dir)?;
            return Ok(UnifiedCssOutput {
                processed_custom_style: css_dir.processed_css,
                base_css: String::new(),
                utilities_css: cli_css,
                tailwind_utilities: 0,
                unocss_rules: 1,
            });
        }
    }

    // Delegate strictly to external tailwindcss CLI if requested and UnoCSS isn't active
    if !uno_cfg.explicit && tw_cfg.enabled && tw_cfg.mode == "cli" {
        let mut dummy = Component::default();
        dummy.styles = raw_styles.to_string();
        let tw = compile_tailwind(&dummy, tw_cfg, project_dir)?;
        return Ok(UnifiedCssOutput {
            processed_custom_style: tw.processed_custom_style,
            base_css: tw.tailwind_base,
            utilities_css: tw.tailwind_utilities,
            tailwind_utilities: tw.utility_count,
            unocss_rules: 0,
        });
    }

    let tw_active = tw_cfg.enabled && tw_cfg.mode != "off";
    let uno_active = uno_cfg.enabled && uno_cfg.mode != "off";

    let mut shortcuts = fast_map_cap(if uno_active {
        uno_cfg.shortcuts.len()
    } else {
        0
    });
    if uno_active {
        for (k, v) in &uno_cfg.shortcuts {
            shortcuts.insert(k.as_str(), v.as_str());
        }
    }

    let css_dir = process_css_directives(raw_styles, &shortcuts);

    if !tw_active && !uno_active {
        return Ok(UnifiedCssOutput {
            processed_custom_style: css_dir.processed_css,
            base_css: String::new(),
            utilities_css: String::new(),
            tailwind_utilities: 0,
            unocss_rules: 0,
        });
    }

    let dark_mode = if uno_cfg.explicit {
        uno_cfg.dark_mode.as_str()
    } else if tw_cfg.explicit {
        tw_cfg.dark_mode.as_str()
    } else {
        "media"
    };

    let mut class_candidates: Vec<CandidateMeta<'_>> = Vec::with_capacity(32);
    let mut class_seen: FastSet<Cow<'_, str>> = fast_set_cap(32);
    let mut attr_candidates: Vec<AttributifyEntry<'_>> = Vec::new();
    let mut attr_seen: FastSet<(&str, Option<Cow<'_, str>>)> = fast_set();

    for nodes in node_slices {
        collect_attributify_candidates(
            nodes,
            uno_cfg,
            &mut class_candidates,
            &mut class_seen,
            &mut attr_candidates,
            &mut attr_seen,
        );
    }

    // Bucket order: layer (0=shortcuts, 1=class utilities, 2=attributify), media weight, media stack
    let mut by_bucket: BTreeMap<(u8, u8, Vec<String>), (FastSet<String>, Vec<String>)> =
        BTreeMap::new();
    let mut keyframes = css_dir.keyframes;
    let mut tailwind_utilities = 0usize;
    let mut unocss_rules = 0usize;

    let mut push_rule = |layer: u8,
                         weight: u8,
                         mqs: Vec<String>,
                         rule: String,
                         kf: Option<&'static str>,
                         is_uno: bool| {
        let (bucket_seen, bucket_rules) = by_bucket
            .entry((layer, weight, mqs))
            .or_insert_with(|| (fast_set(), Vec::new()));
        if !bucket_seen.contains(&rule) {
            bucket_seen.insert(rule.clone());
            bucket_rules.push(rule);
            if is_uno {
                unocss_rules += 1;
            } else {
                tailwind_utilities += 1;
            }
        }
        if let Some(k) = kf {
            keyframes.insert(k);
        }
    };

    let mut sel_buf = String::with_capacity(64);
    let has_shortcuts = uno_active && !shortcuts.is_empty();

    // 1. Class utilities & class shortcuts
    for meta in &class_candidates {
        let tok = meta.token.as_ref();
        let has_colon = tok.as_bytes().contains(&b':');
        let parts_vec;
        let single_part = [tok];
        let parts: &[&str] = if has_colon {
            parts_vec = split_variants_outside_brackets(tok);
            &parts_vec
        } else {
            &single_part
        };

        let Some((important, core)) = parse_important_and_core(parts) else {
            continue;
        };
        let (clean_core, had_un) = strip_unocss_prefix(core);
        let outer_vars = &parts[..parts.len() - 1];

        if has_shortcuts && shortcuts.contains_key(clean_core) {
            sel_buf.clear();
            sel_buf.push('.');
            sel_buf.push_str(&escape_css_ident(tok));
            let mut leaves = Vec::new();
            let mut visited = fast_set();
            let init_vars: Vec<String> = outer_vars.iter().map(|s| (*s).to_string()).collect();
            expand_shortcut_leaf_tokens(
                clean_core,
                &shortcuts,
                &init_vars,
                important,
                &mut visited,
                0,
                &mut leaves,
            );
            for (leaf_vars, leaf_imp, leaf_util) in leaves {
                if let Some((resolved, _)) = resolve_unocss_utility(&leaf_util) {
                    let var_refs: Vec<&str> = leaf_vars.iter().map(|s| s.as_str()).collect();
                    if let Some((w, mqs, rule, kf, _)) = compile_rule_with_all_variants(
                        &sel_buf,
                        &var_refs,
                        leaf_imp,
                        resolved,
                        dark_mode,
                    ) {
                        push_rule(0, w, mqs, rule, kf, true);
                    }
                }
            }
            continue;
        }

        if let Some((resolved, is_uno_util)) = if uno_active {
            resolve_unocss_utility(clean_core)
        } else {
            resolve_utility(core).map(|r| (r, false))
        } {
            sel_buf.clear();
            sel_buf.push('.');
            sel_buf.push_str(&escape_css_ident(tok));
            if let Some((w, mqs, rule, kf, used_uno_variant)) = compile_rule_with_all_variants(
                &sel_buf,
                outer_vars,
                important,
                resolved,
                dark_mode,
            ) {
                let is_uno = is_uno_util
                    || had_un
                    || used_uno_variant
                    || meta.from_variant_group
                    || tok.ends_with('!');
                push_rule(1, w, mqs, rule, kf, is_uno);
            }
        }
    }

    // 2. UnoCSS Attributify Mode
    if uno_active && uno_cfg.attributify && !attr_candidates.is_empty() {
        for entry in &attr_candidates {
            if let Some(ref val_tok_cow) = entry.value_token {
                let val_tok = val_tok_cow.as_ref();
                let parts = split_variants_outside_brackets(val_tok);
                let Some((important, core)) = parse_important_and_core(&parts) else {
                    continue;
                };
                let (clean_core, _) = strip_unocss_prefix(core);
                let (clean_attr, _) = strip_unocss_prefix(entry.attr_name);

                sel_buf.clear();
                sel_buf.push('[');
                sel_buf.push_str(&escape_css_ident(entry.attr_name));
                sel_buf.push_str("~=\"");
                sel_buf.push_str(&escape_attr_value_word(val_tok));
                sel_buf.push_str("\"]");

                if is_variant_prefix(clean_attr) {
                    let mut all_vars: Vec<&str> = Vec::with_capacity(parts.len());
                    all_vars.push(clean_attr);
                    all_vars.extend_from_slice(&parts[..parts.len() - 1]);

                    if has_shortcuts && shortcuts.contains_key(clean_core) {
                        let mut leaves = Vec::new();
                        let mut visited = fast_set();
                        let init_vars: Vec<String> =
                            all_vars.iter().map(|s| (*s).to_string()).collect();
                        expand_shortcut_leaf_tokens(
                            clean_core,
                            &shortcuts,
                            &init_vars,
                            important,
                            &mut visited,
                            0,
                            &mut leaves,
                        );
                        for (leaf_vars, leaf_imp, leaf_util) in leaves {
                            if let Some((resolved, _)) = resolve_unocss_utility(&leaf_util) {
                                let var_refs: Vec<&str> =
                                    leaf_vars.iter().map(|s| s.as_str()).collect();
                                if let Some((w, mqs, rule, kf, _)) = compile_rule_with_all_variants(
                                    &sel_buf,
                                    &var_refs,
                                    leaf_imp,
                                    resolved,
                                    dark_mode,
                                ) {
                                    push_rule(2, w, mqs, rule, kf, true);
                                }
                            }
                        }
                    } else if let Some((resolved, _)) = resolve_unocss_utility(clean_core) {
                        if let Some((w, mqs, rule, kf, _)) = compile_rule_with_all_variants(
                            &sel_buf,
                            &all_vars,
                            important,
                            resolved,
                            dark_mode,
                        ) {
                            push_rule(2, w, mqs, rule, kf, true);
                        }
                    }
                } else if let Some((resolved, _)) =
                    try_resolve_grouped_utility(clean_attr, clean_core)
                {
                    let outer_vars = &parts[..parts.len() - 1];
                    if let Some((w, mqs, rule, kf, _)) = compile_rule_with_all_variants(
                        &sel_buf,
                        outer_vars,
                        important,
                        resolved,
                        dark_mode,
                    ) {
                        push_rule(2, w, mqs, rule, kf, true);
                    }
                }
            } else {
                // Boolean valueless attribute: `<div flex items-center hover:bg-slate-800>`
                let parts = split_variants_outside_brackets(entry.attr_name);
                let Some((important, core)) = parse_important_and_core(&parts) else {
                    continue;
                };
                let (clean_core, _) = strip_unocss_prefix(core);
                let outer_vars = &parts[..parts.len() - 1];

                sel_buf.clear();
                sel_buf.push('[');
                sel_buf.push_str(&escape_css_ident(entry.attr_name));
                sel_buf.push(']');

                if has_shortcuts && shortcuts.contains_key(clean_core) {
                    let mut leaves = Vec::new();
                    let mut visited = fast_set();
                    let init_vars: Vec<String> =
                        outer_vars.iter().map(|s| (*s).to_string()).collect();
                    expand_shortcut_leaf_tokens(
                        clean_core,
                        &shortcuts,
                        &init_vars,
                        important,
                        &mut visited,
                        0,
                        &mut leaves,
                    );
                    for (leaf_vars, leaf_imp, leaf_util) in leaves {
                        if let Some((resolved, _)) = resolve_unocss_utility(&leaf_util) {
                            let var_refs: Vec<&str> =
                                leaf_vars.iter().map(|s| s.as_str()).collect();
                            if let Some((w, mqs, rule, kf, _)) = compile_rule_with_all_variants(
                                &sel_buf,
                                &var_refs,
                                leaf_imp,
                                resolved,
                                dark_mode,
                            ) {
                                push_rule(2, w, mqs, rule, kf, true);
                            }
                        }
                    }
                } else if let Some((resolved, _)) = resolve_unocss_utility(clean_core) {
                    if let Some((w, mqs, rule, kf, _)) = compile_rule_with_all_variants(
                        &sel_buf,
                        outer_vars,
                        important,
                        resolved,
                        dark_mode,
                    ) {
                        push_rule(2, w, mqs, rule, kf, true);
                    }
                }
            }
        }
    }

    let preflight_enabled = if uno_cfg.explicit {
        uno_cfg.preflight
    } else if tw_cfg.explicit {
        tw_cfg.preflight
    } else {
        tw_cfg.preflight && uno_cfg.preflight
    };

    let any_active_usage = tailwind_utilities > 0
        || unocss_rules > 0
        || css_dir.had_tw_directives
        || css_dir.had_uno_directives
        || tw_cfg.explicit
        || uno_cfg.explicit;

    let base_css = if preflight_enabled && any_active_usage {
        PREFLIGHT_CSS.to_string()
    } else {
        String::new()
    };

    let total_rules = tailwind_utilities + unocss_rules;
    let mut util_css = String::with_capacity(total_rules * 48 + keyframes.len() * 80);
    if !keyframes.is_empty() {
        let mut sorted_kf: Vec<_> = keyframes.into_iter().collect();
        sorted_kf.sort();
        for kf in sorted_kf {
            let css = keyframe_css(kf);
            if !css.is_empty() {
                util_css.push_str(css);
                util_css.push('\n');
            }
        }
    }

    for ((_, _, mqs), (_, rules)) in by_bucket {
        let indent = if mqs.is_empty() { "" } else { "  " };
        for mq in &mqs {
            util_css.push_str(mq);
            util_css.push_str(" {\n");
        }
        for rule in rules {
            util_css.push_str(indent);
            util_css.push_str(&rule);
            util_css.push('\n');
        }
        for _ in &mqs {
            util_css.push_str("}\n");
        }
    }

    let trimmed_len = util_css.trim_end().len();
    util_css.truncate(trimmed_len);

    Ok(UnifiedCssOutput {
        processed_custom_style: css_dir.processed_css,
        base_css,
        utilities_css: util_css,
        tailwind_utilities,
        unocss_rules,
    })
}
