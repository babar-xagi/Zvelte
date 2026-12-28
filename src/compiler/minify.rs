//! Zero-dependency JS, CSS, and HTML compressor for `[build] minify = true`.
//! Performs dead-code elimination (DCE) on unused internal runtime helpers,
//! safe compiler-generated identifier mangling, token-level whitespace/comment
//! stripping (preserving strings, template literals, regex literals, and
//! ECMA-426 v3 source map line alignment), and real CSS minification.

use crate::fast_hash::{fast_map, fast_set, FastMap, FastSet};

/// Minifies CSS: strips `/* ... */` block comments, collapses whitespace around
/// punctuation, removes trailing `;` before `}`, and preserves quoted strings & `calc(...)`.
pub fn minify_css(css: &str) -> String {
    let bytes = css.as_bytes();
    let len = bytes.len();
    let mut out = String::with_capacity(len);
    let mut i = 0usize;
    let mut pending_space = false;

    while i < len {
        let b = bytes[i];

        // String literals verbatim
        if b == b'"' || b == b'\'' {
            if pending_space && needs_css_space_before(&out, b) {
                out.push(' ');
            }
            pending_space = false;
            let q = b;
            out.push(q as char);
            i += 1;
            while i < len {
                let sb = bytes[i];
                if sb == b'\\' && i + 1 < len {
                    out.push('\\');
                    i += 1;
                    let ch = css[i..].chars().next().unwrap();
                    out.push(ch);
                    i += ch.len_utf8();
                    continue;
                }
                let ch = css[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
                if sb == q {
                    break;
                }
            }
            continue;
        }

        // Strip /* ... */ comments
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
            }
            continue;
        }

        if b.is_ascii_whitespace() {
            pending_space = !out.is_empty();
            i += 1;
            continue;
        }

        // Punctuation where surrounding spaces can be safely removed
        if matches!(b, b'{' | b'}' | b';' | b',' | b'>' | b'~') {
            if b == b'}' && out.ends_with(';') {
                out.pop();
            }
            pending_space = false;
            out.push(b as char);
            i += 1;
            // Consume whitespace immediately after punctuation
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            continue;
        }

        // Colon: strip trailing space (`color: red` -> `color:red`), keep leading space for descendant `:hover`
        if b == b':' {
            if pending_space && needs_css_space_before(&out, b':') {
                out.push(' ');
            }
            pending_space = false;
            out.push(':');
            i += 1;
            while i < len && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            continue;
        }

        if pending_space && needs_css_space_before(&out, b) {
            out.push(' ');
        }
        pending_space = false;

        if b < 0x80 {
            out.push(b as char);
            i += 1;
        } else {
            let ch = css[i..].chars().next().unwrap();
            out.push(ch);
            i += ch.len_utf8();
        }
    }

    out.trim().to_string()
}

#[inline]
fn needs_css_space_before(out: &str, next: u8) -> bool {
    let Some(&prev) = out.as_bytes().last() else {
        return false;
    };
    if matches!(prev, b'{' | b'}' | b';' | b',' | b'>' | b'~' | b'(' | b':') {
        return false;
    }
    if next == b')' {
        return false;
    }
    true
}

/// Minifies HTML including embedded `<style>...</style>` blocks via `minify_css`.
pub fn minify_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len());
    let mut rest = html;

    while let Some(style_open) = rest.find("<style>") {
        let before = &rest[..style_open];
        push_minified_html_chunk(&mut out, before);
        let after_open = &rest[style_open + "<style>".len()..];
        if let Some(style_close) = after_open.find("</style>") {
            let css_raw = &after_open[..style_close];
            let css_min = minify_css(css_raw);
            if !out.is_empty() && !out.ends_with('\n') {
                out.push('\n');
            }
            out.push_str("<style>");
            out.push_str(&css_min);
            out.push_str("</style>\n");
            rest = &after_open[style_close + "</style>".len()..];
        } else {
            push_minified_html_chunk(&mut out, rest);
            rest = "";
            break;
        }
    }
    if !rest.is_empty() {
        push_minified_html_chunk(&mut out, rest);
    }
    let trim_len = out.trim_end().len();
    out.truncate(trim_len);
    out
}

fn push_minified_html_chunk(out: &mut String, chunk: &str) {
    // Whitespace inside prerendered markup is part of the DOM. Dropping
    // it would change <pre> content and misalign the hydration cursor.
    if let Some((before, app)) = chunk.split_once("<div id=\"app\" data-zvelte-ssr=\"true\">") {
        if let Some((content, after)) = app.rsplit_once("</div>") {
            push_minified_html_chunk(out, before);
            out.push_str("<div id=\"app\" data-zvelte-ssr=\"true\">");
            out.push_str(content);
            out.push_str("</div>\n");
            push_minified_html_chunk(out, after);
            return;
        }
    }
    for raw_line in chunk.lines() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed.starts_with("<!--") && trimmed.ends_with("-->") {
            continue;
        }
        out.push_str(trimmed);
        out.push('\n');
    }
}

/// Checks whether a token is a compiler-generated local variable safe to mangle.
fn is_mangleable_internal_ident(ident: &str) -> bool {
    const PREFIXES: &[&str] = &[
        "el_",
        "txt_",
        "txt_dyn_",
        "if_cont_",
        "each_cont_",
        "slot_cont_",
        "html_cont_",
        "await_cont_",
        "route_cont_",
        "router_cont_",
        "__scope_",
        "__prev_scope_",
        "__render_if_",
        "__render_each_",
        "__render_route_",
        "__render_router_",
        "__act_",
        "__await_tok_",
        "__await_has_",
        "__await_last_",
        "__check_await_",
        "__rkey_",
        "__rtkey_",
        "comp_",
        "props_",
        "slots_",
        "binds_",
    ];
    for &pfx in PREFIXES {
        if let Some(rest) = ident.strip_prefix(pfx) {
            if rest.as_bytes().first().is_some_and(|b| b.is_ascii_digit()) {
                return true;
            }
        }
    }
    false
}

fn short_ident(mut idx: usize) -> String {
    const CHARS: &[u8; 52] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ";
    let mut s = String::with_capacity(4);
    s.push('_');
    s.push(CHARS[idx % 52] as char);
    idx /= 52;
    while idx > 0 {
        idx -= 1;
        s.push(CHARS[idx % 52] as char);
        idx /= 52;
    }
    s
}

#[inline]
fn is_js_word(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'$'
}

fn count_ident_occurrences(js: &str, needle: &str) -> usize {
    let bytes = js.as_bytes();
    let nbytes = needle.as_bytes();
    let nlen = nbytes.len();
    let mut count = 0usize;
    let mut start = 0usize;
    while let Some(rel) = js[start..].find(needle) {
        let pos = start + rel;
        let before_ok = pos == 0 || !is_js_word(bytes[pos - 1]);
        let after_ok = pos + nlen >= bytes.len() || !is_js_word(bytes[pos + nlen]);
        if before_ok && after_ok {
            count += 1;
        }
        start = pos + nlen;
    }
    count
}

fn count_braces_in_js_line(line: &str) -> i32 {
    let bytes = line.as_bytes();
    let len = bytes.len();
    let mut delta = 0i32;
    let mut i = 0;
    while i < len {
        let b = bytes[i];
        if b == b'"' || b == b'\'' || b == b'`' {
            let q = b;
            i += 1;
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 2;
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
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            break;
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

/// Dead-Code Elimination: prunes unused Zvelte-internal runtime helpers that have
/// zero call sites outside their own declaration.
fn prune_dead_runtime_helpers<'a>(
    lines: &[&'a str],
    mappings: &[Option<(usize, usize)>],
    full_js: &str,
) -> (Vec<&'a str>, Vec<Option<(usize, usize)>>) {
    const PRUNABLE_HELPERS: &[&str] = &[
        "__safeUrl",
        "__sanitizeHtml",
        "__zvelte_transition",
        "__leaf", "__attr", "__reset", "__series", "__view", "__watch",
    ];

    let mut dead_fns: Vec<String> = Vec::new();
    for &fn_name in PRUNABLE_HELPERS {
        if count_ident_occurrences(full_js, fn_name) == 1 {
            dead_fns.push(format!("function {}(", fn_name));
        }
    }
    if dead_fns.is_empty() {
        return (
            lines.to_vec(),
            if mappings.is_empty() { Vec::new() } else {
                (0..lines.len()).map(|i| mappings.get(i).copied().flatten()).collect()
            },
        );
    }

    let mut out_lines = Vec::with_capacity(lines.len());
    let mut out_maps = Vec::with_capacity(mappings.len());
    let mut skip_depth = 0i32;

    for (idx, &raw_line) in lines.iter().enumerate() {
        let trimmed = raw_line.trim();
        if skip_depth > 0 {
            skip_depth += count_braces_in_js_line(trimmed);
            if skip_depth < 0 {
                skip_depth = 0;
            }
            continue;
        }
        if dead_fns.iter().any(|sig| trimmed.starts_with(sig)) {
            let d = count_braces_in_js_line(trimmed);
            if d > 0 {
                skip_depth = d;
            }
            continue;
        }
        out_lines.push(raw_line);
        if !mappings.is_empty() { out_maps.push(mappings.get(idx).copied().flatten()); }
    }

    (out_lines, out_maps)
}

/// Collects all non-mangleable identifiers so generated short names never collide,
/// and builds a deterministic mangle map for compiler-internal identifiers.
fn build_mangle_table<'a>(lines: &[&'a str]) -> FastMap<&'a str, String> {
    let mut existing: FastSet<&str> = fast_set();
    let mut to_mangle: Vec<&str> = Vec::new();
    let mut seen_mangle: FastSet<&str> = fast_set();

    for &line in lines {
        let bytes = line.as_bytes();
        let len = bytes.len();
        let mut i = 0;
        while i < len {
            let b = bytes[i];
            if b == b'"' || b == b'\'' || b == b'`' {
                let q = b;
                i += 1;
                while i < len {
                    if bytes[i] == b'\\' && i + 1 < len {
                        i += 2;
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
            if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
                break;
            }
            if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
                let start = i;
                i += 1;
                while i < len && is_js_word(bytes[i]) {
                    i += 1;
                }
                let ident = &line[start..i];
                let is_prop = start > 0 && bytes[start - 1] == b'.';
                if !is_prop && is_mangleable_internal_ident(ident) {
                    if seen_mangle.insert(ident) {
                        to_mangle.push(ident);
                    }
                } else {
                    existing.insert(ident);
                }
            } else {
                i += 1;
            }
        }
    }

    let mut map = fast_map();
    let mut seq = 0usize;
    for ident in to_mangle {
        loop {
            let cand = short_ident(seq);
            seq += 1;
            if !existing.contains(cand.as_str()) {
                map.insert(ident, cand);
                break;
            }
        }
    }
    map
}

#[inline]
fn regex_can_follow(prev_non_ws: Option<u8>, prev_word: &str) -> bool {
    if matches!(
        prev_word,
        "return" | "case" | "throw" | "typeof" | "void" | "delete" | "in" | "instanceof" | "new" | "of"
    ) {
        return true;
    }
    match prev_non_ws {
        None => true,
        Some(b) => matches!(
            b,
            b'(' | b'[' | b'{' | b',' | b';' | b':' | b'=' | b'!' | b'&' | b'|' | b'?' | b'+' | b'-'
                | b'*' | b'%' | b'<' | b'>' | b'^' | b'~'
        ),
    }
}

fn minify_js_line(line: &str, mangle_map: &FastMap<&str, String>, out: &mut String) {
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return;
    }
    if trimmed.starts_with("//# sourceMappingURL=") {
        out.push_str(trimmed);
        return;
    }
    if trimmed.starts_with("//") {
        return;
    }

    let bytes = trimmed.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut pending_space = false;
    let mut prev_non_ws: Option<u8> = None;
    let mut prev_word = "";

    while i < len {
        let b = bytes[i];

        // Line comment outside strings/regex
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            break;
        }
        // Inline block comment /* ... */
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < len {
                i += 2;
            } else {
                i = len;
            }
            pending_space = !out.is_empty();
            continue;
        }

        // Regex literal `/pattern/flags`
        if b == b'/' && regex_can_follow(prev_non_ws, prev_word) {
            if pending_space && out.as_bytes().last().is_some_and(|&p| is_js_word(p)) {
                out.push(' ');
            }
            pending_space = false;
            out.push('/');
            i += 1;
            let mut in_class = false;
            while i < len {
                let rb = bytes[i];
                if rb == b'\\' && i + 1 < len {
                    out.push('\\');
                    i += 1;
                    let ch = trimmed[i..].chars().next().unwrap();
                    out.push(ch);
                    i += ch.len_utf8();
                    continue;
                }
                if rb == b'[' {
                    in_class = true;
                } else if rb == b']' {
                    in_class = false;
                } else if rb == b'/' && !in_class {
                    out.push('/');
                    i += 1;
                    while i < len && bytes[i].is_ascii_alphabetic() {
                        out.push(bytes[i] as char);
                        i += 1;
                    }
                    break;
                }
                let ch = trimmed[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
            }
            prev_non_ws = Some(b'/');
            prev_word = "";
            continue;
        }

        // String / template literals verbatim
        if b == b'"' || b == b'\'' || b == b'`' {
            if pending_space && out.as_bytes().last().is_some_and(|&p| is_js_word(p)) {
                out.push(' ');
            }
            pending_space = false;
            let q = b;
            out.push(q as char);
            i += 1;
            while i < len {
                let sb = bytes[i];
                if sb == b'\\' && i + 1 < len {
                    out.push('\\');
                    i += 1;
                    let ch = trimmed[i..].chars().next().unwrap();
                    out.push(ch);
                    i += ch.len_utf8();
                    continue;
                }
                let ch = trimmed[i..].chars().next().unwrap();
                out.push(ch);
                i += ch.len_utf8();
                if sb == q {
                    break;
                }
            }
            prev_non_ws = Some(q);
            prev_word = "";
            continue;
        }

        if b.is_ascii_whitespace() {
            pending_space = !out.is_empty();
            i += 1;
            continue;
        }

        // Identifiers & keywords (with safe compiler-internal mangling)
        if b.is_ascii_alphabetic() || b == b'_' || b == b'$' {
            let start = i;
            i += 1;
            while i < len && is_js_word(bytes[i]) {
                i += 1;
            }
            let ident = &trimmed[start..i];
            let is_prop = prev_non_ws == Some(b'.');

            if pending_space
                && out
                    .as_bytes()
                    .last()
                    .is_some_and(|&p| is_js_word(p))
            {
                out.push(' ');
            }
            pending_space = false;

            let emitted = if !is_prop {
                mangle_map.get(ident).map(|s| s.as_str()).unwrap_or(ident)
            } else {
                ident
            };
            out.push_str(emitted);
            prev_non_ws = emitted.as_bytes().last().copied();
            prev_word = ident;
            continue;
        }

        // Numeric literals
        if b.is_ascii_digit() {
            let start = i;
            i += 1;
            while i < len
                && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_')
            {
                i += 1;
            }
            let num = &trimmed[start..i];
            if pending_space && out.as_bytes().last().is_some_and(|&p| is_js_word(p)) {
                out.push(' ');
            }
            pending_space = false;
            out.push_str(num);
            prev_non_ws = num.as_bytes().last().copied();
            prev_word = "";
            continue;
        }

        // Operators & punctuation (guard against merging `+ +` -> `++`, `- -` -> `--`, `/ /` -> `//`)
        if pending_space {
            if let Some(&prev) = out.as_bytes().last() {
                let dangerous_merge = (prev == b'+' && b == b'+')
                    || (prev == b'-' && b == b'-')
                    || (prev == b'/' && b == b'/');
                if dangerous_merge {
                    out.push(' ');
                }
            }
        }
        pending_space = false;
        if b < 0x80 {
            out.push(b as char);
            prev_non_ws = Some(b);
            i += 1;
        } else {
            let ch = trimmed[i..].chars().next().unwrap();
            out.push(ch);
            prev_non_ws = Some(b);
            i += ch.len_utf8();
        }
        prev_word = "";
    }
}

/// Full JS minifier with DCE, compiler-internal identifier mangling, and token compression,
/// preserving exact 1:1 line mappings for ECMA-426 v3 source maps.
pub fn minify_js_with_mappings(
    full_js: &str,
    mappings: &[Option<(usize, usize)>],
) -> (String, Vec<Option<(usize, usize)>>) {
    let raw_lines: Vec<&str> = full_js.lines().collect();
    let (live_lines, live_maps) = prune_dead_runtime_helpers(&raw_lines, mappings, full_js);
    let mangle_map = build_mangle_table(&live_lines);

    let mut min_js = String::with_capacity(full_js.len() * 3 / 4);
    let mut min_maps = Vec::with_capacity(live_maps.len());
    let mut compressed = String::with_capacity(128);
    let mut first = true;

    for (idx, &raw_line) in live_lines.iter().enumerate() {
        compressed.clear();
        minify_js_line(raw_line, &mangle_map, &mut compressed);
        if compressed.is_empty() {
            continue;
        }
        if !first {
            min_js.push('\n');
        }
        first = false;
        min_js.push_str(&compressed);
        if !live_maps.is_empty() { min_maps.push(live_maps[idx]); }
    }

    (min_js, min_maps)
}

pub fn minify_js(js: &str) -> String {
    minify_js_with_mappings(js, &[]).0
}
