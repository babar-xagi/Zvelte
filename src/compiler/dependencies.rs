//! Conservative recognition of pure, scalar binding expressions after lowering.
//! Never guess dependencies from substrings in user JavaScript.
use std::borrow::Cow;

/// An optional trailing argument for subscribe(). A single dependency stays
/// allocation-free until emission. Multiple keys share one invalidation check.
pub(super) fn argument(expr: &str, python: bool) -> Cow<'static, str> {
    let Some((first, others)) = keys(expr, python) else {
        return Cow::Borrowed("");
    };
    if others.is_empty() && !first.contains(['.', '[']) {
        return format!(", \"{first}\"").into();
    }
    format!(", {}", watch(first, others)).into()
}

pub(super) fn derived_guard(expr: &str) -> Option<String> {
    keys(expr, true).map(|(first, others)| watch(first, others))
}

fn watch(first: &str, others: Vec<&str>) -> String {
    let mut out = String::from("__watch(");
    for (i, field) in std::iter::once(first).chain(others).enumerate() {
        if i != 0 {
            out.push(',');
        }
        out.push_str("()=>state.");
        // Only identifier properties and literal bracket paths reach here.
        // A guarded branch may currently have a null intermediate value.
        for ch in field.chars() {
            match ch {
                '.' => out.push_str("?."),
                '[' => out.push_str("?.["),
                _ => out.push(ch),
            }
        }
    }
    out.push(')');
    out
}

fn ident_len(s: &str) -> usize {
    s.bytes()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
        .count()
}

fn path_len(s: &str, python: bool) -> Option<usize> {
    let mut n = ident_len(s);
    if n == 0 {
        return None;
    }
    while python {
        let tail = &s[n..];
        if let Some(rest) = tail.strip_prefix('.') {
            let len = ident_len(rest);
            if len == 0 {
                return None;
            }
            n += len + 1;
        } else if let Some(rest) = tail.strip_prefix('[') {
            let (index, _) = rest.split_once(']')?;
            let string_key = index.strip_prefix('"').and_then(|x| x.strip_suffix('"'));
            if index.is_empty()
                || !(index.bytes().all(|b| b.is_ascii_digit())
                    || string_key.is_some_and(|x| !x.is_empty() && ident_len(x) == x.len()))
            {
                return None;
            }
            n += index.len() + 2;
        } else {
            break;
        }
    }
    Some(n)
}

fn quoted_len(s: &str) -> Option<usize> {
    let mut escaped = false;
    for (i, b) in s.bytes().enumerate().skip(1) {
        if escaped {
            escaped = false;
        } else if b == b'\\' {
            escaped = true;
        } else if b == b'"' {
            return Some(i + 1);
        }
    }
    None
}

fn keys(mut s: &str, python: bool) -> Option<(&str, Vec<&str>)> {
    let mut first = None;
    let mut others = Vec::new();
    let mut depth = 0usize;
    // Depth and remaining separators for recognized Python runtime helpers.
    // They can receive mutable objects, which always invalidate their group.
    let mut helpers = Vec::new();
    let mut operand = true;
    loop {
        s = s.trim_start();
        let Some(&b) = s.as_bytes().first() else {
            break;
        };
        if operand {
            if b == b'(' {
                depth += 1;
                s = &s[1..];
                continue;
            }
            if b == b'!' || (b == b'-' && !s.starts_with("--")) {
                s = &s[1..];
                continue;
            }
            if python && s.starts_with("__py_") {
                let (name, rest) = s.split_once('(')?;
                let separators = match name {
                    "__py_add" | "__py_mul" | "__py_mod" => 1,
                    "__py_len" | "__py_truth" | "__py_str" => 0,
                    _ => return None,
                };
                depth += 1;
                helpers.push((depth, separators));
                s = rest;
                continue;
            }
            if let Some(rest) = s.strip_prefix("state.") {
                let n = path_len(rest, python)?;
                let key = &rest[..n];
                if *first.get_or_insert(key) != key && !others.contains(&key) {
                    others.push(key);
                }
                s = &rest[n..];
            } else if python && b == b'"' {
                s = &s[quoted_len(s)?..];
            } else if python
                && ["null", "true", "false"]
                    .iter()
                    .any(|word| s.starts_with(word))
            {
                s = &s[if s.starts_with("false") { 5 } else { 4 }..];
            } else if b.is_ascii_digit() {
                let n = s
                    .bytes()
                    .take_while(|b| b.is_ascii_digit() || *b == b'.')
                    .count();
                s = &s[n..];
            } else {
                return None;
            }
            operand = false;
        } else if b == b')' {
            if helpers.last().is_some_and(|(at, _)| *at == depth) && helpers.pop()?.1 != 0 {
                return None;
            }
            depth = depth.checked_sub(1)?;
            s = &s[1..];
        } else {
            if python && matches!(b, b'?' | b':') && !s.starts_with("??") {
                s = &s[1..];
                operand = true;
                continue;
            }
            if b == b',' {
                let (at, remaining) = helpers.last_mut()?;
                if *at != depth || *remaining == 0 {
                    return None;
                }
                *remaining -= 1;
                operand = true;
                s = &s[1..];
                continue;
            }
            if s.starts_with("++") || s.starts_with("--") {
                return None;
            }
            let op = [
                "+", "-", "**", "*", "/", "%", "===", "!==", "==", "!=", "<=", ">=", "<", ">",
                "&&", "||", "??",
            ]
            .into_iter()
            .find(|op| s.starts_with(op))?;
            s = &s[op.len()..];
            operand = true;
        }
    }
    if depth != 0 || operand {
        return None;
    }
    Some((first?, others))
}

/// Direct arithmetic on a component field and a decimal integer only.
/// A stricter grammar than ordinary dependencies allows a shared loop.
pub(super) fn arithmetic(expr: &str, python: bool) -> Option<(&str, &'static str, u32)> {
    let s = expr.trim();
    let s = s
        .strip_prefix('(')
        .and_then(|inner| inner.strip_suffix(')'))
        .unwrap_or(s)
        .trim();
    let (body, i, compute) = if python && s.starts_with("__py_mul(") {
        let body = s.strip_prefix("__py_mul(state.")?.strip_suffix(')')?;
        (body, body.find(',')?, "__py_mul")
    } else {
        let body = s.strip_prefix("state.")?;
        let i = body.find(['+', '-', '*', '/', '%'])?;
        let compute = match body.as_bytes()[i] {
            b'+' => "(x,n)=>x+n",
            b'-' => "(x,n)=>x-n",
            b'*' => "(x,n)=>x*n",
            b'/' => "(x,n)=>x/n",
            _ => "(x,n)=>x%n",
        };
        (body, i, compute)
    };
    let name = body[..i].trim_end();
    if name.is_empty()
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
    {
        return None;
    }
    let rhs = body[i + 1..].trim();
    let n = rhs.parse::<u32>().ok()?;
    if !rhs.bytes().all(|b| b.is_ascii_digit()) || (rhs.len() > 1 && rhs.starts_with('0')) {
        return None;
    }
    Some((name, compute, n))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn leaf_patterns_do_not_change_python_arithmetic() {
        assert_eq!(
            arithmetic("(state.a + 14)", true),
            Some(("a", "(x,n)=>x+n", 14))
        );
        assert_eq!(
            arithmetic("__py_mul(state.a,7)", true),
            Some(("a", "__py_mul", 7))
        );
        for expr in [
            "state.a++7",
            "state.a++",
            "state.a+01",
            "state.a + fn()",
            "item + 2",
            "state.a + state.b",
            "state.a + 4.5",
        ] {
            assert_eq!(arithmetic(expr, true), None, "{expr}");
        }
        assert!(arithmetic("__py_mul(state.a,7)", false).is_none());
    }
    #[test]
    fn scalar_reads_only() {
        assert_eq!(
            keys("((state.count + 10) * -3)", false),
            Some(("count", vec![]))
        );
        assert_eq!(
            keys("state.a + (state.b * state.a)", false),
            Some(("a", vec!["b"]))
        );
        assert!(keys("state.a.b", false).is_none());
        assert_eq!(
            keys(
                r#"(__py_truth(state.enabled) ? state.user["info"].name : "none")"#,
                true
            ),
            Some(("enabled", vec![r#"user["info"].name"#]))
        );
        assert_eq!(
            argument("state.items[2].name", true),
            ", __watch(()=>state.items?.[2]?.name)"
        );
        let py = "__py_add(state.count,__py_mul(state.next,state.count))";
        assert_eq!(keys(py, true), Some(("count", vec!["next"])));
        assert_eq!(keys(py, false), None);
        for expr in [
            "__py_add(state.a)",
            "__py_mul(state.a,fn())",
            "__py_add(state.a,state.b,state.c)",
            "__py_clear(state.a)",
            "(__py_len(state.a), state.b)",
            "state.a()",
            "state.a.b()",
            "state.a[i]",
            "state.a + item",
            "state.a++",
            "state.a-- - state.b",
            "state.x = 1",
            "(state.a)(1)",
            "state.a + fn()",
        ] {
            assert_eq!(keys(expr, true), None, "{expr}");
        }
    }
}
