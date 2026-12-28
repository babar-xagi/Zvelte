use super::*;
use ast::{CmpOp, Constant, Operator as Op, UnaryOp};

// Declarations are hoisted so derived values can use them on the first render.
const CLEAR: &str = "function __py_clear(x){if(Array.isArray(x)){x.length=0;return;}for(const k of Object.keys(x))delete x[k];}";
const COUNT: &str = "function __py_count(rows,key,expected){let n=0;for(const row of rows)if(__py_truth(row[key])===expected)++n;return n;}";
const LEN: &str = "function __py_len(x){return typeof x==='string'?Array.from(x).length:Array.isArray(x)?x.length:Object.keys(x).length;}";
const TRUTH: &str = "function __py_truth(x){return Array.isArray(x)?x.length!==0:x&&x.constructor===Object?Object.keys(x).length!==0:!!x;}";
const HAS: &str = "function __py_has(x,v){return typeof x==='string'||Array.isArray(x)?x.includes(v):Object.prototype.hasOwnProperty.call(x,v);}";
const RANGE: &str = "function __py_range(a,b,d=1){if(b===undefined){b=a;a=0;}if(!d)throw Error('range step cannot be zero');return Array.from({length:Math.max(0,Math.ceil((b-a)/d))},(_,i)=>a+i*d);}";
const REMOVE: &str = "function __py_remove(a,v){const i=a.indexOf(v);if(i<0)throw Error('value not in list');a.splice(i,1);}";
const STR: &str =
    "function __py_str(x){return x===null?'None':x===true?'True':x===false?'False':String(x);}";
const MODULO: &str =
    "function __py_mod(a,b){if(!b)throw Error('modulo by zero');return ((a%b)+b)%b;}";
const ADD: &str = "function __py_add(a,b){return Array.isArray(a)?a.concat(b):a+b;}";
const MUL: &str = "function __py_mul(a,b){if(typeof a==='number'&&typeof b!=='number')return __py_mul(b,a);if(typeof a==='string')return a.repeat(Math.max(0,b));if(Array.isArray(a))return Array(Math.max(0,b)).fill(a).flat();return a*b;}";
const SORT: &str = "function __py_cmp(a,b){return a<b?-1:a>b?1:0;}";
const GET: &str =
    "function __py_get(o,k,d=null){return Object.prototype.hasOwnProperty.call(o,k)?o[k]:d;}";
const INDEX: &str =
    "function __py_index(a,i){return i<0&&(Array.isArray(a)||typeof a==='string')?a.at(i):a[i];}";

fn string(s: &str) -> String {
    serde_json::to_string(s).unwrap()
}
fn is_number(e: &Expr) -> bool {
    matches!(e,Expr::Constant(c) if matches!(c.value,Constant::Int(_)|Constant::Float(_)))
}

impl Compiler {
    pub(super) fn literal(&mut self, e: &Expr) -> Result<String> {
        match e {
            Expr::Constant(c) => Ok(match &c.value {
                Constant::None => "null".into(),
                Constant::Bool(b) => b.to_string(),
                Constant::Int(i) => {
                    let v = i.to_string();
                    if v.parse::<u64>().unwrap_or(u64::MAX) > 9007199254740991 {
                        return Err("integer exceeds exact browser precision".into());
                    }
                    v
                }
                Constant::Float(f) if f.is_finite() => f.to_string(),
                Constant::Str(s) => string(s),
                _ => return Err("unsupported literal".into()),
            }),
            Expr::UnaryOp(u)
                if matches!(u.op, UnaryOp::USub | UnaryOp::UAdd) && is_number(&u.operand) =>
            {
                self.expr(e)
            }
            Expr::List(l) => self.array(&l.elts, true),
            Expr::Tuple(l) => self.array(&l.elts, true),
            Expr::Dict(d) => self.dict(d, true),
            _ => Err("use a literal initial value, derived(expression) or @on_mount".into()),
        }
    }
    fn array(&mut self, items: &[Expr], literal: bool) -> Result<String> {
        let mut parts = Vec::with_capacity(items.len());
        for item in items {
            parts.push(if literal {
                self.literal(item)?
            } else {
                self.expr(item)?
            });
        }
        Ok(format!("[{}]", parts.join(",")))
    }
    fn dict(&mut self, d: &ast::ExprDict, literal: bool) -> Result<String> {
        let mut parts = Vec::with_capacity(d.keys.len());
        for (k, v) in d.keys.iter().zip(&d.values) {
            let value = if literal {
                self.literal(v)?
            } else {
                self.expr(v)?
            };
            match k {
                Some(Expr::Constant(c))
                    if matches!(c.value, Constant::Str(_) | Constant::Int(_)) =>
                {
                    if matches!(&c.value,Constant::Str(s) if s=="__proto__") {
                        return Err("reserved dictionary key".into());
                    }
                    parts.push(format!("{}:{value}", self.literal(k.as_ref().unwrap())?));
                }
                Some(key) if !literal => parts.push(format!("[{}]:{value}", self.expr(key)?)),
                None if !literal => parts.push(format!("...{value}")),
                _ => return Err("use string or integer dictionary keys".into()),
            }
        }
        Ok(format!("{{{}}}", parts.join(",")))
    }
    pub(super) fn name(&self, n: &str) -> Result<String> {
        if self.locals.contains(n) || self.template {
            return Ok(n.into());
        }
        if self.state.contains(n) {
            return Ok(format!("state.{n}"));
        }
        if self.functions.contains(n)
            || matches!(
                n,
                "window"
                    | "document"
                    | "navigator"
                    | "location"
                    | "localStorage"
                    | "sessionStorage"
                    | "console"
                    | "performance"
                    | "fetch"
                    | "alert"
                    | "confirm"
                    | "prompt"
                    | "setTimeout"
                    | "clearTimeout"
                    | "setInterval"
                    | "clearInterval"
                    | "requestAnimationFrame"
                    | "cancelAnimationFrame"
                    | "Date"
                    | "URL"
                    | "FormData"
                    | "Event"
                    | "JSON"
                    | "Math"
                    | "update"
                    | "navigate"
            )
        {
            return Ok(n.into());
        }
        match n {
            "math" => Ok("Math".into()),
            "json" => Ok("JSON".into()),
            _ => Err(format!(
                "unknown browser name '{n}'. Declare it as state, a parameter or a server function"
            )),
        }
    }
    pub(super) fn truth(&mut self, e: &Expr) -> Result<String> {
        let js = self.expr(e)?;
        if matches!(e, Expr::Compare(_) | Expr::UnaryOp(_) | Expr::Constant(_)) {
            return Ok(js);
        }
        self.helpers.insert(TRUTH);
        Ok(format!("__py_truth({js})"))
    }
    pub(super) fn binary(&mut self, op: Op, a: String, b: String, numeric: bool) -> Result<String> {
        let sym = match op {
            Op::Add if !numeric => {
                self.helpers.insert(ADD);
                return Ok(format!("__py_add({a},{b})"));
            }
            Op::Mult if !numeric => {
                self.helpers.insert(MUL);
                return Ok(format!("__py_mul({a},{b})"));
            }
            Op::Add => "+",
            Op::Sub => "-",
            Op::Mult => "*",
            Op::Div => "/",
            Op::Pow => "**",
            Op::BitOr => "|",
            Op::BitXor => "^",
            Op::BitAnd => "&",
            Op::LShift => "<<",
            Op::RShift => ">>",
            Op::FloorDiv => return Ok(format!("Math.floor({a}/{b})")),
            Op::Mod => {
                self.helpers.insert(MODULO);
                return Ok(format!("__py_mod({a},{b})"));
            }
            Op::MatMult => return Err("matrix multiplication is unsupported".into()),
        };
        Ok(format!("({a} {sym} {b})"))
    }

    pub(super) fn expr(&mut self, e: &Expr) -> Result<String> {
        Ok(match e {
            Expr::Name(n) => self.name(&n.id)?,
            Expr::Constant(_) => self.literal(e)?,
            Expr::List(l) => self.array(&l.elts, false)?,
            Expr::Tuple(l) => self.array(&l.elts, false)?,
            Expr::Dict(d) => self.dict(d, false)?,
            Expr::Starred(s) => format!("...{}", self.expr(&s.value)?),
            Expr::BinOp(b) => {
                let a = self.expr(&b.left)?;
                let v = self.expr(&b.right)?;
                let numeric = match b.op {
                    Op::Add => is_number(&b.left) || is_number(&b.right),
                    Op::Mult => is_number(&b.left) && is_number(&b.right),
                    _ => false,
                };
                self.binary(b.op, a, v, numeric)?
            }
            Expr::UnaryOp(u) => match u.op {
                UnaryOp::Not => format!("(!{})", self.truth(&u.operand)?),
                op => format!(
                    "({}{})",
                    match op {
                        UnaryOp::USub => "-",
                        UnaryOp::UAdd => "+",
                        _ => "~",
                    },
                    self.expr(&u.operand)?
                ),
            },
            Expr::BoolOp(b) => {
                let mut out = self.expr(b.values.last().unwrap())?;
                self.helpers.insert(TRUTH);
                for part in b.values.iter().rev().skip(1) {
                    let v = self.expr(part)?;
                    let invert = if matches!(b.op, ast::BoolOp::And) {
                        ""
                    } else {
                        "!"
                    };
                    out = format!("((__v)=>{invert}__py_truth(__v)?{out}:__v)({v})");
                }
                out
            }
            Expr::Compare(c) => {
                let mut left = self.expr(&c.left)?;
                let mut checks = vec![];
                for (op, rhs) in c.ops.iter().zip(&c.comparators) {
                    let right = self.expr(rhs)?;
                    if checks.len() + 1 < c.ops.len()
                        && !matches!(rhs, Expr::Name(_) | Expr::Constant(_))
                    {
                        return Err(
                            "store the middle value of a chained comparison in a variable".into(),
                        );
                    }
                    checks.push(match op {
                        CmpOp::In | CmpOp::NotIn => {
                            self.helpers.insert(HAS);
                            format!(
                                "{}__py_has({right},{left})",
                                if *op == CmpOp::In { "" } else { "!" }
                            )
                        }
                        _ => format!(
                            "{left} {} {right}",
                            match op {
                                CmpOp::Eq | CmpOp::Is => "===",
                                CmpOp::NotEq | CmpOp::IsNot => "!==",
                                CmpOp::Lt => "<",
                                CmpOp::LtE => "<=",
                                CmpOp::Gt => ">",
                                _ => ">=",
                            }
                        ),
                    });
                    left = right;
                }
                format!("({})", checks.join(" && "))
            }
            Expr::IfExp(c) => format!(
                "({} ? {} : {})",
                self.truth(&c.test)?,
                self.expr(&c.body)?,
                self.expr(&c.orelse)?
            ),
            Expr::Attribute(a) => {
                let obj = self.expr(&a.value)?;
                let attr = match (obj.as_str(), a.attr.as_str()) {
                    ("Math", "pi") => "PI",
                    ("Math", "e") => "E",
                    (_, n) => n,
                };
                format!("{obj}.{attr}")
            }
            Expr::Subscript(s) => {
                let a = self.expr(&s.value)?;
                if let Expr::Slice(slice) = &*s.slice {
                    if slice.step.is_some() {
                        return Err("slice steps are unsupported".into());
                    }
                    let from = slice
                        .lower
                        .as_deref()
                        .map(|x| self.expr(x))
                        .transpose()?
                        .unwrap_or("0".into());
                    let to = slice
                        .upper
                        .as_deref()
                        .map(|x| self.expr(x))
                        .transpose()?
                        .unwrap_or("undefined".into());
                    format!("{a}.slice({from},{to})")
                } else {
                    let k = self.expr(&s.slice)?;
                    if matches!(&*s.slice, Expr::Constant(_)) {
                        format!("{a}[{k}]")
                    } else {
                        self.helpers.insert(INDEX);
                        format!("__py_index({a},{k})")
                    }
                }
            }
            Expr::JoinedStr(s) => {
                let mut parts = vec![];
                for part in &s.values {
                    parts.push(self.expr(part)?);
                }
                if parts.is_empty() {
                    "\"\"".into()
                } else {
                    format!("({})", parts.join(" + "))
                }
            }
            Expr::FormattedValue(v) => {
                if v.format_spec.is_some() || !matches!(v.conversion.to_char(), None | Some('s')) {
                    return Err("use a simple f-string without a format specifier".into());
                }
                self.helpers.insert(STR);
                format!("__py_str({})", self.expr(&v.value)?)
            }
            Expr::Call(c) => self.call(c)?,
            Expr::Await(a) if self.asynchronous => format!("(await {})", self.expr(&a.value)?),
            Expr::Await(_) => return Err("await requires an async def".into()),
            Expr::Lambda(l) => {
                if l.args.kwarg.is_some()
                    || l.args.vararg.is_some()
                    || !l.args.kwonlyargs.is_empty()
                {
                    return Err("use positional lambda parameters".into());
                }
                let mut params = vec![];
                let mut inserted = vec![];
                for a in l.args.posonlyargs.iter().chain(&l.args.args) {
                    if a.default.is_some() {
                        return Err("lambda defaults are unsupported".into());
                    }
                    let n = a.def.arg.as_str();
                    identifier(n)?;
                    params.push(n);
                    if self.locals.insert(n.into()) {
                        inserted.push(n);
                    }
                }
                let body = self.expr(&l.body)?;
                for n in inserted {
                    self.locals.remove(n);
                }
                format!("(({})=>({body}))", params.join(","))
            }
            Expr::ListComp(l) => self.comprehension(&l.generators, &l.elt, false)?,
            Expr::GeneratorExp(l) => self.comprehension(&l.generators, &l.elt, false)?,
            _ => return Err("unsupported Python expression in browser script".into()),
        })
    }
    fn comprehension(
        &mut self,
        generators: &[ast::Comprehension],
        elt: &Expr,
        count: bool,
    ) -> Result<String> {
        let [g] = generators else {
            return Err("use one loop per comprehension".into());
        };
        if g.is_async {
            return Err("async comprehensions are unsupported".into());
        }
        let name = variable(&g.target).ok_or("use one loop variable in comprehensions")?;
        identifier(name)?;
        let items = self.expr(&g.iter)?;
        let inserted = self.locals.insert(name.into());
        let mut conditions = vec![];
        for c in &g.ifs {
            conditions.push(self.truth(c)?);
        }
        let value = self.expr(elt)?;
        if inserted {
            self.locals.remove(name);
        }
        // A single pass even for combined filter + projection.
        let (init, push) = if count {
            ("let __out=0", "++__out;".to_string())
        } else {
            ("const __out=[]", format!("__out.push({value});"))
        };
        let push = if conditions.is_empty() {
            push
        } else {
            format!("if({}){push}", conditions.join("&&"))
        };
        Ok(format!(
            "(()=>{{{init};for(const {name} of {items}){{{push}}}return __out;}})()"
        ))
    }
    fn call(&mut self, c: &ast::ExprCall) -> Result<String> {
        if !c.keywords.is_empty() {
            return Err("use positional arguments or a dictionary for browser options".into());
        }
        // Counting a filtered list of its original elements needs no result array.
        if variable(&c.func) == Some("len")
            && !self.functions.contains("len")
            && !self.locals.contains("len")
            && let [Expr::ListComp(l)] = c.args.as_slice()
            && let [g] = l.generators.as_slice()
            && variable(&g.target).is_some()
            && variable(&g.target) == variable(&l.elt)
        {
            if !g.is_async
                && let [test] = g.ifs.as_slice()
            {
                let (predicate, expected) = match test {
                    Expr::UnaryOp(u) if u.op == UnaryOp::Not => (u.operand.as_ref(), false),
                    _ => (test, true),
                };
                let field = match predicate {
                    Expr::Attribute(a) if variable(&a.value) == variable(&g.target) => {
                        Some(a.attr.as_str())
                    }
                    Expr::Subscript(s) if variable(&s.value) == variable(&g.target) => {
                        match &*s.slice {
                            Expr::Constant(c) => match &c.value {
                                Constant::Str(v) => Some(v.as_str()),
                                _ => None,
                            },
                            _ => None,
                        }
                    }
                    _ => None,
                };
                if let Some(key) = field {
                    self.helpers.extend([TRUTH, COUNT]);
                    return Ok(format!(
                        "__py_count({},{},{expected})",
                        self.expr(&g.iter)?,
                        string(key)
                    ));
                }
            }
            return self.comprehension(&l.generators, &l.elt, true);
        }
        let args = c
            .args
            .iter()
            .map(|e| self.expr(e))
            .collect::<Result<Vec<_>>>()?;
        let list = args.join(",");
        if let Some(name) = variable(&c.func)
            && !self.functions.contains(name)
            && !self.locals.contains(name)
        {
            match (name, args.as_slice()) {
                ("len", [v]) => {
                    self.helpers.insert(LEN);
                    return Ok(format!("__py_len({v})"));
                }
                ("str", [v]) => {
                    self.helpers.insert(STR);
                    return Ok(format!("__py_str({v})"));
                }
                ("bool", [v]) => {
                    self.helpers.insert(TRUTH);
                    return Ok(format!("__py_truth({v})"));
                }
                ("int", [v]) => return Ok(format!("Math.trunc(Number({v}))")),
                ("float", [v]) => return Ok(format!("Number({v})")),
                ("range", [_] | [_, _] | [_, _, _]) => {
                    self.helpers.insert(RANGE);
                    return Ok(format!("__py_range({list})"));
                }
                ("list", []) => return Ok("[]".into()),
                ("dict", []) => return Ok("{}".into()),
                ("list", [v]) => return Ok(format!("Array.from({v})")),
                ("map", [f, v]) => return Ok(format!("{v}.map(__v=>{f}(__v))")),
                ("filter", [f, v]) => {
                    self.helpers.insert(TRUTH);
                    return Ok(format!("{v}.filter(__v=>__py_truth({f}(__v)))"));
                }
                ("sum", [v]) => return Ok(format!("{v}.reduce((a,b)=>a+b,0)")),
                ("any" | "all", [v]) => {
                    self.helpers.insert(TRUTH);
                    return Ok(format!(
                        "{v}.{}(__py_truth)",
                        if name == "any" { "some" } else { "every" }
                    ));
                }
                ("enumerate", [v]) => return Ok(format!("Array.from({v}).entries()")),
                ("sorted", [v]) => {
                    self.helpers.insert(SORT);
                    return Ok(format!("Array.from({v}).sort(__py_cmp)"));
                }
                ("reversed", [v]) => return Ok(format!("Array.from({v}).reverse()")),
                ("abs" | "round", [_]) => return Ok(format!("Math.{name}({list})")),
                ("max" | "min", [_]) => return Ok(format!("Math.{name}(...{list})")),
                ("max" | "min", [_, _, ..]) => return Ok(format!("Math.{name}({list})")),
                ("print", _) => return Ok(format!("console.log({list})")),
                ("alert" | "confirm" | "prompt", _) => return Ok(format!("window.{name}({list})")),
                ("Exception" | "ValueError" | "RuntimeError", _) => {
                    return Ok(format!("new Error({list})"));
                }
                ("setTimeout" | "setInterval" | "requestAnimationFrame", [callback, ..]) => {
                    let args = args[1..].join(",");
                    return Ok(format!(
                        "{name}((...__args)=>{{{callback}(...__args);update();}},{args})"
                    ));
                }
                _ => {}
            }
        }
        if let Expr::Attribute(a) = &*c.func {
            let obj = self.expr(&a.value)?;
            let attr = a.attr.as_str();
            let method = match (attr, args.as_slice()) {
                ("append", [_]) => "push",
                ("extend", [v]) => return Ok(format!("{obj}.push(...{v})")),
                ("clear", []) => {
                    self.helpers.insert(CLEAR);
                    return Ok(format!("__py_clear({obj})"));
                }
                ("insert", [i, v]) => return Ok(format!("{obj}.splice({i},0,{v})")),
                ("pop", [i]) => return Ok(format!("{obj}.splice({i},1)[0]")),
                ("remove", [v]) => {
                    self.helpers.insert(REMOVE);
                    return Ok(format!("__py_remove({obj},{v})"));
                }
                ("sort", []) => {
                    self.helpers.insert(SORT);
                    return Ok(format!("{obj}.sort(__py_cmp)"));
                }
                ("get", [_] | [_, _]) => {
                    self.helpers.insert(GET);
                    return Ok(format!("__py_get({obj},{list})"));
                }
                ("keys" | "values" | "items", []) => {
                    return Ok(format!(
                        "Object.{}({obj})",
                        if attr == "items" { "entries" } else { attr }
                    ));
                }
                ("update", [v]) => return Ok(format!("Object.assign({obj},{v})")),
                ("upper", []) => "toUpperCase",
                ("lower", []) => "toLowerCase",
                ("strip", []) => "trim",
                ("lstrip", []) => "trimStart",
                ("rstrip", []) => "trimEnd",
                ("startswith", [_]) => "startsWith",
                ("endswith", [_]) => "endsWith",
                ("replace", [_, _]) => "replaceAll",
                ("join", [v]) => return Ok(format!("{v}.join({obj})")),
                ("split", []) => return Ok(format!("{obj}.trim().split(/\\s+/).filter(Boolean)")),
                ("loads", [_]) if obj == "JSON" => "parse",
                ("dumps", [_]) if obj == "JSON" => "stringify",
                _ => attr,
            };
            return Ok(format!("{obj}.{method}({list})"));
        }
        Ok(format!("{}({list})", self.expr(&c.func)?))
    }
}
