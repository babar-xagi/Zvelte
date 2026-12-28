//! Conservative recognition of pure, scalar binding expressions after lowering.
//! Never guess dependencies from substrings in user JavaScript.
use std::borrow::Cow;

/// An optional trailing argument for subscribe(). A single dependency stays
/// allocation-free until emission. Multiple keys share one invalidation check.
pub(super) fn argument(expr: &str, python: bool) -> Cow<'static, str> {
    let Some((first, others)) = keys(expr, python) else {
        return Cow::Borrowed("");
    };
    if others.is_empty() {
        return format!(", \"{first}\"").into();
    }
    let mut out = format!(", [\"{first}\"");
    for key in others {
        out.push_str(",\"");
        out.push_str(key);
        out.push('"');
    }
    out.push(']');
    out.into()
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
                let n = rest
                    .bytes()
                    .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
                    .count();
                if n == 0 {
                    return None;
                }
                let key = &rest[..n];
                if *first.get_or_insert(key) != key && !others.contains(&key) {
                    others.push(key);
                }
                s = &rest[n..];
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

#[cfg(test)]
mod tests {
    use super::*;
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
            "state.a.b",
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
