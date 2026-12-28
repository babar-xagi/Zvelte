//! Ahead-of-time Python frontend. Parse once, resolve bindings before emitting
//! functions, and emit only the browser helpers referenced by this component.
mod expr;
mod statements;
mod template;
use super::ast::*;
use crate::fast_hash::FastSet;
use rustpython_parser::{
    Parse,
    ast::{self, Expr, Ranged, Stmt},
};
use std::collections::BTreeSet;

type Result<T> = std::result::Result<T, String>;

pub(super) fn dedent(raw: &str) -> String {
    let indent = raw
        .lines()
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.len() - s.trim_start_matches([' ', '\t']).len())
        .min()
        .unwrap_or(0);
    if indent == 0 {
        return raw.trim().to_owned();
    }
    raw.lines()
        .map(|s| s.get(indent..).unwrap_or(""))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

// Preserve server-only modules and legacy Python imports. Explicit contexts
// always take precedence over inference.
pub(super) fn server_import(code: &str) -> bool {
    code.lines().any(|line| {
        let line = line.split('#').next().unwrap_or("").trim();
        (line.starts_with("import ") || line.starts_with("from "))
            && !matches!(line, "import math" | "import json")
            && !line.starts_with("from zvelte import ")
    })
}

#[derive(Default)]
struct Compiler {
    state: FastSet<String>,
    readonly: FastSet<String>,
    functions: FastSet<String>,
    locals: FastSet<String>,
    helpers: BTreeSet<&'static str>,
    template: bool,
    asynchronous: bool,
    loop_depth: usize,
}

fn variable(e: &Expr) -> Option<&str> {
    match e {
        Expr::Name(n) => Some(&n.id),
        _ => None,
    }
}

fn identifier(name: &str) -> Result<()> {
    const RESERVED: &str = "arguments eval await break case catch class const continue debugger default delete do else enum export extends false finally for function if implements import in instanceof interface let new null package private protected public return static super switch this throw true try typeof var void while with yield state update subscribe window document onMount onDestroy __proto__ constructor prototype";
    if name.starts_with("__") || RESERVED.split_ascii_whitespace().any(|w| w == name) {
        return Err(format!("reserved browser identifier '{name}'"));
    }
    Ok(())
}

fn assignment(stmt: &Stmt) -> Option<(&Expr, &Expr)> {
    match stmt {
        Stmt::Assign(s) if s.targets.len() == 1 => Some((&s.targets[0], &s.value)),
        Stmt::AnnAssign(s) => Some((&s.target, s.value.as_deref()?)),
        _ => None,
    }
}

fn at(script: &ScriptBlock, offset: usize, msg: String) -> String {
    let n = script.code.as_bytes()[..offset.min(script.code.len())]
        .iter()
        .filter(|&&b| b == b'\n')
        .count();
    format!("line {} (script line {}): {msg}", script.line, n + 1)
}

pub(super) fn compile(comp: &mut Component) -> Result<()> {
    let mut cx = Compiler::default();
    cx.state.extend(comp.states.iter().map(|s| s.name.clone()));
    cx.state.extend(comp.props.iter().map(|p| p.name.clone()));
    cx.state.extend(comp.derived.iter().map(|d| d.name.clone()));
    let mut modules = vec![];
    for (i, script) in comp.scripts.iter().enumerate() {
        if script.lang == ScriptLang::Python && script.context == ScriptContext::Client {
            let tree = ast::Suite::parse(&script.code, "<script>")
                .map_err(|err| at(script, err.offset.to_usize(), err.error.to_string()))?;
            modules.push((i, tree));
        } else {
            for line in script.code.lines() {
                let line = line.strip_prefix("async ").unwrap_or(line);
                if let Some((name, _)) = line
                    .strip_prefix("def ")
                    .or_else(|| line.strip_prefix("function "))
                    .and_then(|s| s.split_once('('))
                {
                    let name = name.trim();
                    cx.functions.insert(name.to_owned());
                    if script.lang == ScriptLang::Python && script.context == ScriptContext::Server
                    {
                        for suffix in ["_stream", "_ws", "_ws_stream"] {
                            cx.functions.insert(format!("{name}{suffix}"));
                        }
                    }
                }
            }
        }
    }
    for (i, tree) in &modules {
        for stmt in tree {
            cx.declare(stmt)
                .map_err(|msg| at(&comp.scripts[*i], stmt.start().to_usize(), msg))?;
        }
    }
    let first = modules[0].0;
    for (i, tree) in modules {
        let mut js = String::with_capacity(comp.scripts[i].code.len());
        for stmt in tree {
            cx.module_statement(&stmt, comp, i, &mut js)
                .map_err(|msg| at(&comp.scripts[i], stmt.start().to_usize(), msg))?;
        }
        let script = &mut comp.scripts[i];
        script.lang = ScriptLang::Js;
        script.compiled_python = true;
        script.code = js;
    }
    cx.template = true;
    cx.nodes(&mut comp.root_nodes)?;
    for helper in cx.helpers {
        comp.scripts[first].code.push_str(helper);
        comp.scripts[first].code.push('\n');
    }
    Ok(())
}

impl Compiler {
    fn declare(&mut self, stmt: &Stmt) -> Result<()> {
        let (name, func) = match stmt {
            Stmt::FunctionDef(s) => (s.name.as_str(), true),
            Stmt::AsyncFunctionDef(s) => (s.name.as_str(), true),
            _ => {
                let Some((target, value)) = assignment(stmt) else {
                    return Ok(());
                };
                let name = variable(target).ok_or("use a named top-level state variable")?;
                if let Expr::Call(c) = value {
                    match variable(&c.func) {
                        Some("component") => return Ok(()),
                        Some("derived") => {
                            self.readonly.insert(name.to_owned());
                        }
                        _ => {}
                    }
                }
                (name, false)
            }
        };
        identifier(name)?;
        if self.state.contains(name) || self.functions.contains(name) {
            return Err(format!("duplicate declaration '{name}'"));
        }
        if func {
            self.functions.insert(name.to_owned());
        } else {
            self.state.insert(name.to_owned());
        }
        Ok(())
    }

    fn module_statement(
        &mut self,
        stmt: &Stmt,
        comp: &mut Component,
        i: usize,
        js: &mut String,
    ) -> Result<()> {
        let line = comp.scripts[i].line;
        if let Some((target, value)) = assignment(stmt) {
            let name = variable(target).ok_or("expected named state")?.to_owned();
            if let Expr::Call(c) = value {
                if !c.keywords.is_empty() {
                    return Err("use positional arguments".into());
                }
                match variable(&c.func) {
                    Some("component") => {
                        let [Expr::Constant(path)] = c.args.as_slice() else {
                            return Err("component() needs one .zvelte path".into());
                        };
                        let ast::Constant::Str(path) = &path.value else {
                            return Err("expected component path".into());
                        };
                        if !path.ends_with(".zvelte") {
                            return Err("expected .zvelte file".into());
                        }
                        comp.imports.push(ComponentImport {
                            name,
                            path: path.clone(),
                            line,
                        });
                        return Ok(());
                    }
                    Some("prop") => {
                        if c.args.len() > 1 {
                            return Err("prop() accepts one default value".into());
                        }
                        let default_value = c.args.first().map(|v| self.literal(v)).transpose()?;
                        comp.props.push(PropDecl {
                            name,
                            default_value,
                            line,
                        });
                        return Ok(());
                    }
                    Some("derived") => {
                        let [arg] = c.args.as_slice() else {
                            return Err("derived() needs one expression".into());
                        };
                        self.template = true;
                        let expression = self.expr(arg)?;
                        self.template = false;
                        comp.derived.push(DerivedVar {
                            name,
                            expression,
                            line,
                        });
                        return Ok(());
                    }
                    _ => {}
                }
            }
            let initial_value = self.literal(value)?;
            comp.states.push(StateVar {
                name,
                type_name: "any".into(),
                initial_value,
                line,
            });
            return Ok(());
        }
        match stmt {
            Stmt::FunctionDef(f)=> self.function(&f.name,&f.args,&f.body,&f.decorator_list,false,js),
            Stmt::AsyncFunctionDef(f)=>self.function(&f.name,&f.args,&f.body,&f.decorator_list,true,js),
            Stmt::Import(s) if s.names.iter().all(|alias| matches!(alias.name.as_str(),"json"|"math") && alias.asname.is_none())=>Ok(()),
            Stmt::ImportFrom(s) if s.module.as_deref()==Some("zvelte") && s.names.iter().all(|a|a.asname.is_none() && matches!(a.name.as_str(),"prop"|"component"|"derived"|"on_mount"|"on_destroy"|"effect")) => Ok(()),
            Stmt::Import(_) | Stmt::ImportFrom(_)=>Err("unsupported browser import, move backend libraries to context=\"server\"".into()),
            Stmt::Expr(s) if matches!(&*s.value,Expr::Constant(_))=>Ok(()),
            Stmt::Pass(_)=>Ok(()),
            _=>Err("expected state, prop(), derived(), component() or a function. Use @on_mount for startup code".into())
        }
    }
}
