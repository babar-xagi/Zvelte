use super::*;
use std::fmt::Write;

// Variables assigned anywhere inside a function have function scope. A
// component binding stays reactive unless a parameter explicitly shadows it.
fn collect(stmts: &[Stmt], names: &mut BTreeSet<String>) {
    fn bind(e: &Expr, names: &mut BTreeSet<String>) {
        match e {
            Expr::Name(n) => {
                names.insert(n.id.to_string());
            }
            Expr::Tuple(t) => {
                for item in &t.elts {
                    bind(item, names)
                }
            }
            _ => {}
        }
    }
    for s in stmts {
        if let Some((target, _)) = assignment(s) {
            bind(target, names);
        }
        match s {
            Stmt::For(f) => {
                bind(&f.target, names);
                collect(&f.body, names);
            }
            Stmt::If(f) => {
                collect(&f.body, names);
                collect(&f.orelse, names);
            }
            Stmt::While(f) => collect(&f.body, names),
            Stmt::Try(t) => {
                collect(&t.body, names);
                collect(&t.finalbody, names);
                for ast::ExceptHandler::ExceptHandler(h) in &t.handlers {
                    collect(&h.body, names);
                }
            }
            _ => {}
        }
    }
}
impl Compiler {
    pub(super) fn function(
        &mut self,
        name: &str,
        args: &ast::Arguments,
        body: &[Stmt],
        decorators: &[Expr],
        asynchronous: bool,
        out: &mut String,
    ) -> Result<()> {
        if args.kwarg.is_some() || !args.kwonlyargs.is_empty() {
            return Err("keyword-only parameters are unsupported".into());
        }
        self.asynchronous = asynchronous;
        let mut parameters = vec![];
        for a in args.posonlyargs.iter().chain(&args.args) {
            let n = a.def.arg.as_str();
            identifier(n)?;
            let param = if let Some(default) = a.default.as_deref() {
                format!("{n} = {}", self.literal(default)?)
            } else {
                n.to_owned()
            };
            parameters.push(param);
            if !self.locals.insert(n.into()) {
                return Err(format!("duplicate parameter '{n}'"));
            }
        }
        if let Some(v) = &args.vararg {
            identifier(&v.arg)?;
            self.locals.insert(v.arg.to_string());
            parameters.push(format!("...{}", v.arg));
        }
        writeln!(
            out,
            "{}function {name}({}) {{",
            if asynchronous { "async " } else { "" },
            parameters.join(", ")
        )
        .unwrap();
        let mut names = BTreeSet::new();
        collect(body, &mut names);
        names.retain(|n| !self.state.contains(n) && !self.locals.contains(n));
        if !names.is_empty() {
            for n in &names {
                identifier(n)?;
                self.locals.insert(n.clone());
            }
            writeln!(
                out,
                "let {};",
                names.into_iter().collect::<Vec<_>>().join(",")
            )
            .unwrap();
        }
        // Event listeners already flush synchronous mutations. Async functions
        // also need a flush when their continuation completes or rejects.
        if asynchronous {
            out.push_str("try {\n");
        }
        self.body(body, out)
            .map_err(|e| format!("in {name}(): {e}"))?;
        if asynchronous {
            out.push_str("} finally { update(); }\n");
        }
        out.push_str("}\n");
        for d in decorators {
            let hook = match variable(d) {
                Some("on_mount") => "onMount",
                Some("on_destroy") => "onDestroy",
                Some("effect") => "$effect",
                _ => return Err("expected @on_mount, @on_destroy or @effect".into()),
            };
            writeln!(out, "{hook}({name});").unwrap();
        }
        self.locals.clear();
        self.asynchronous = false;
        Ok(())
    }
    fn target(&mut self, t: &Expr) -> Result<String> {
        match t {
            Expr::Name(n) => {
                if !self.locals.contains(n.id.as_str())
                    && (!self.state.contains(n.id.as_str())
                        || self.readonly.contains(n.id.as_str()))
                {
                    return Err(format!("cannot write '{}'", n.id));
                }
                self.name(&n.id)
            }
            Expr::Attribute(_) => self.expr(t),
            Expr::Subscript(s) if !matches!(&*s.slice, Expr::Slice(_)) => Ok(format!(
                "{}[{}]",
                self.expr(&s.value)?,
                self.expr(&s.slice)?
            )),
            Expr::Tuple(t) => Ok(format!(
                "[{}]",
                t.elts
                    .iter()
                    .map(|e| self.target(e))
                    .collect::<Result<Vec<_>>>()?
                    .join(",")
            )),
            _ => Err("unsupported assignment target".into()),
        }
    }
    pub(super) fn body(&mut self, stmts: &[Stmt], out: &mut String) -> Result<()> {
        for stmt in stmts {
            if let Some((target, value)) = assignment(stmt) {
                writeln!(out, "{} = {};", self.target(target)?, self.expr(value)?).unwrap();
                continue;
            }
            match stmt {
                Stmt::Pass(_) => {}
                Stmt::Global(g) if g.names.iter().all(|n| self.state.contains(n.as_str())) => {}
                Stmt::Expr(e) => writeln!(out, "({});", self.expr(&e.value)?).unwrap(),
                Stmt::AugAssign(s) => {
                    let target = self.target(&s.target)?;
                    let value = self.expr(&s.value)?;
                    if s.op == ast::Operator::Add
                        && matches!(&*s.value, Expr::List(_) | Expr::ListComp(_))
                    {
                        writeln!(out, "{target}.push(...{value});").unwrap();
                        continue;
                    }
                    let op = match s.op {
                        ast::Operator::Add => "+",
                        ast::Operator::Sub => "-",
                        ast::Operator::Mult => "*",
                        ast::Operator::Div => "/",
                        ast::Operator::Pow => "**",
                        _ => "",
                    };
                    if !op.is_empty() {
                        writeln!(out, "{target} {op}= {value};").unwrap();
                    } else if variable(&s.target).is_some() {
                        writeln!(
                            out,
                            "{target} = {};",
                            self.binary(s.op, target.clone(), value, false)?
                        )
                        .unwrap();
                    } else {
                        return Err("unsupported compound assignment".into());
                    }
                }
                Stmt::Return(s) => {
                    let value = s
                        .value
                        .as_deref()
                        .map(|e| self.expr(e))
                        .transpose()?
                        .unwrap_or("null".into());
                    writeln!(out, "return {value};").unwrap();
                }
                Stmt::If(s) => {
                    writeln!(out, "if ({}) {{", self.truth(&s.test)?).unwrap();
                    self.body(&s.body, out)?;
                    if !s.orelse.is_empty() {
                        out.push_str("} else {\n");
                        self.body(&s.orelse, out)?;
                    }
                    out.push_str("}\n");
                }
                Stmt::For(s) if s.orelse.is_empty() => {
                    let t = self.target(&s.target)?;
                    let mut counted = false;
                    if let Expr::Call(c) = &*s.iter
                        && variable(&c.func) == Some("range")
                        && c.keywords.is_empty()
                        && (1..=2).contains(&c.args.len())
                        && variable(&s.target).is_some()
                    {
                        // Evaluate bounds once. No intermediate range array.
                        let lo = if c.args.len() == 1 {
                            "0".into()
                        } else {
                            self.expr(&c.args[0])?
                        };
                        let hi = self.expr(c.args.last().unwrap())?;
                        writeln!(
                            out,
                            "for(let __i={lo},__end={hi};__i<__end;++__i){{\n{t}=__i;"
                        )
                        .unwrap();
                        counted = true;
                    }
                    if !counted {
                        writeln!(out, "for({t} of {}){{", self.expr(&s.iter)?).unwrap();
                    }
                    self.loop_depth += 1;
                    self.body(&s.body, out)?;
                    self.loop_depth -= 1;
                    out.push_str("}\n");
                }
                Stmt::While(s) if s.orelse.is_empty() => {
                    writeln!(out, "while({}){{", self.truth(&s.test)?).unwrap();
                    self.loop_depth += 1;
                    self.body(&s.body, out)?;
                    self.loop_depth -= 1;
                    out.push_str("}\n");
                }
                Stmt::Break(_) if self.loop_depth > 0 => out.push_str("break;\n"),
                Stmt::Continue(_) if self.loop_depth > 0 => out.push_str("continue;\n"),
                Stmt::Try(t) if t.handlers.len() <= 1 && t.orelse.is_empty() => {
                    out.push_str("try {\n");
                    self.body(&t.body, out)?;
                    if let Some(ast::ExceptHandler::ExceptHandler(h)) = t.handlers.first() {
                        if let Some(ty) = &h.type_
                            && variable(ty) != Some("Exception")
                        {
                            return Err("use except Exception in browser scripts".into());
                        }
                        let n = h.name.as_deref().unwrap_or("__error");
                        if h.name.is_some() {
                            identifier(n)?;
                        }
                        let inserted = self.locals.insert(n.into());
                        writeln!(out, "}} catch({n}) {{").unwrap();
                        self.body(&h.body, out)?;
                        if inserted {
                            self.locals.remove(n);
                        }
                    }
                    if !t.finalbody.is_empty() {
                        out.push_str("} finally {\n");
                        self.body(&t.finalbody, out)?;
                    }
                    out.push_str("}\n");
                }
                Stmt::Raise(r) if r.cause.is_none() && r.exc.is_some() => {
                    writeln!(out, "throw {};", self.expr(r.exc.as_ref().unwrap())?).unwrap()
                }
                _ => {
                    return Err(
                        "unsupported statement. Move backend-only Python to context=\"server\""
                            .into(),
                    );
                }
            }
        }
        Ok(())
    }
}
