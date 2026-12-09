use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use crate::fast_hash::{fast_map, is_ident_cont, is_ident_start, is_ws, FastMap};
use super::native_compiler::{parse_exported_functions, resolve_rustc_cmd, NativeFunction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WasmValType {
    I32,
    I64,
    F32,
    F64,
    Void,
}

impl WasmValType {
    fn from_rust_str(s: &str) -> Self {
        match s.trim() {
            "i32" | "u32" | "isize" | "usize" | "bool" => WasmValType::I32,
            "i64" | "u64" => WasmValType::I64,
            "f32" => WasmValType::F32,
            "f64" => WasmValType::F64,
            "" | "()" | "void" => WasmValType::Void,
            _ => WasmValType::I32,
        }
    }

    fn encoding(&self) -> u8 {
        match self {
            WasmValType::I32 => 0x7F,
            WasmValType::I64 => 0x7E,
            WasmValType::F32 => 0x7D,
            WasmValType::F64 => 0x7C,
            WasmValType::Void => 0x40,
        }
    }
}

#[derive(Debug, Clone)]
pub struct WasmCompileOutput {
    pub wasm_bytes: Vec<u8>,
    pub exported_functions: Vec<NativeFunction>,
    pub used_builtin: bool,
}

#[derive(Debug, Clone)]
struct ParsedWasmFn {
    name: String,
    params: Vec<(String, WasmValType)>,
    ret_type: WasmValType,
    body_tokens: Vec<Tok>,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Int(i64),
    Float(f64),
    Sym(String),
}

fn lex_rust_tokens(src: &str) -> Vec<Tok> {
    let bytes = src.as_bytes();
    let len = bytes.len();
    let mut i = 0usize;
    let mut out = Vec::with_capacity(len / 4 + 8);

    while i < len {
        let b = bytes[i];
        if is_ws(b) {
            i += 1;
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'/' {
            while i < len && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if b == b'/' && i + 1 < len && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < len && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(len);
            continue;
        }
        if b == b'#' && i + 1 < len && bytes[i + 1] == b'[' {
            while i < len && bytes[i] != b']' {
                i += 1;
            }
            if i < len {
                i += 1;
            }
            continue;
        }
        if b == b'"' {
            i += 1;
            let mut s = String::new();
            s.push('"');
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    let ch = src[i + 1..].chars().next().unwrap();
                    s.push(ch);
                    i += 1 + ch.len_utf8();
                    continue;
                }
                if bytes[i] == b'"' {
                    i += 1;
                    break;
                }
                let ch = src[i..].chars().next().unwrap();
                s.push(ch);
                i += ch.len_utf8();
            }
            s.push('"');
            out.push(Tok::Sym(s));
            continue;
        }
        if b.is_ascii_digit() {
            let start = i;
            let mut is_float = false;
            let mut has_us = false;
            while i < len && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'.' || bytes[i] == b'_') {
                if bytes[i] == b'.' {
                    is_float = true;
                } else if bytes[i] == b'_' {
                    has_us = true;
                }
                i += 1;
            }
            let owned_raw;
            let raw: &str = if has_us {
                owned_raw = src[start..i].replace('_', "");
                &owned_raw
            } else {
                &src[start..i]
            };
            let clean = raw
                .trim_end_matches("i32")
                .trim_end_matches("i64")
                .trim_end_matches("u32")
                .trim_end_matches("f32")
                .trim_end_matches("f64");
            if is_float {
                if let Ok(v) = clean.parse::<f64>() {
                    out.push(Tok::Float(v));
                }
            } else if let Ok(v) = clean.parse::<i64>() {
                out.push(Tok::Int(v));
            }
            continue;
        }
        if is_ident_start(b) {
            let start = i;
            i += 1;
            while i < len && is_ident_cont(bytes[i]) {
                i += 1;
            }
            out.push(Tok::Ident(src[start..i].to_string()));
            continue;
        }
        if i + 1 < len {
            let two = &src[i..i + 2];
            if matches!(
                two,
                "==" | "!=" | "<=" | ">=" | "&&" | "||" | "<<" | ">>" | "->" | "+=" | "-=" | "*=" | "/="
            ) {
                out.push(Tok::Sym(two.to_string()));
                i += 2;
                continue;
            }
        }
        out.push(Tok::Sym(src[i..i + 1].to_string()));
        i += 1;
    }

    out
}

fn parse_wasm_functions(code: &str) -> Result<Vec<ParsedWasmFn>, String> {
    let toks = lex_rust_tokens(code);
    let mut fns = Vec::new();
    let mut i = 0usize;

    while i < toks.len() {
        if matches!(&toks[i], Tok::Ident(s) if s == "fn") {
            i += 1;
            let name = match toks.get(i) {
                Some(Tok::Ident(n)) => {
                    i += 1;
                    n.clone()
                }
                _ => continue,
            };
            if !matches!(toks.get(i), Some(Tok::Sym(s)) if s == "(") {
                continue;
            }
            i += 1;
            let mut params = Vec::new();
            while i < toks.len() && !matches!(&toks[i], Tok::Sym(s) if s == ")") {
                if matches!(&toks[i], Tok::Sym(s) if s == ",") {
                    i += 1;
                    continue;
                }
                let p_name = match toks.get(i) {
                    Some(Tok::Ident(n)) => {
                        i += 1;
                        n.clone()
                    }
                    _ => {
                        i += 1;
                        continue;
                    }
                };
                if matches!(toks.get(i), Some(Tok::Sym(s)) if s == ":") {
                    i += 1;
                }
                let p_ty = match toks.get(i) {
                    Some(Tok::Ident(t)) => {
                        i += 1;
                        WasmValType::from_rust_str(t)
                    }
                    _ => WasmValType::I32,
                };
                params.push((p_name, p_ty));
            }
            if matches!(toks.get(i), Some(Tok::Sym(s)) if s == ")") {
                i += 1;
            }
            let mut ret_type = WasmValType::Void;
            if matches!(toks.get(i), Some(Tok::Sym(s)) if s == "->") {
                i += 1;
                if let Some(Tok::Ident(t)) = toks.get(i) {
                    ret_type = WasmValType::from_rust_str(t);
                    i += 1;
                } else if matches!(toks.get(i), Some(Tok::Sym(s)) if s == "(") {
                    i += 1;
                    if matches!(toks.get(i), Some(Tok::Sym(s)) if s == ")") {
                        i += 1;
                    }
                }
            }
            if !matches!(toks.get(i), Some(Tok::Sym(s)) if s == "{") {
                continue;
            }
            i += 1;
            let body_start = i;
            let mut depth = 1usize;
            while i < toks.len() && depth > 0 {
                match &toks[i] {
                    Tok::Sym(s) if s == "{" => depth += 1,
                    Tok::Sym(s) if s == "}" => {
                        depth -= 1;
                        if depth == 0 {
                            break;
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
            let body_tokens = toks[body_start..i].to_vec();
            if i < toks.len() {
                i += 1;
            }
            fns.push(ParsedWasmFn {
                name,
                params,
                ret_type,
                body_tokens,
            });
        } else {
            i += 1;
        }
    }

    if fns.is_empty() {
        return Err("no Rust functions found in <script context=\"wasm\"> block".to_string());
    }
    Ok(fns)
}

struct FnCompiler<'a> {
    toks: &'a [Tok],
    pos: usize,
    locals: Vec<(String, WasmValType)>,
    param_count: usize,
    fn_sigs: &'a FastMap<String, (usize, Vec<WasmValType>, WasmValType)>,
    ret_type: WasmValType,
    code: Vec<u8>,
}

impl<'a> FnCompiler<'a> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn is_sym(&self, sym: &str) -> bool {
        matches!(self.peek(), Some(Tok::Sym(s)) if s == sym)
    }

    fn is_ident(&self, kw: &str) -> bool {
        matches!(self.peek(), Some(Tok::Ident(s)) if s == kw)
    }

    fn eat_sym(&mut self, sym: &str) -> bool {
        if self.is_sym(sym) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn lookup_local(&self, name: &str) -> Option<(u32, WasmValType)> {
        self.locals
            .iter()
            .enumerate()
            .rev()
            .find(|(_, (n, _))| n == name)
            .map(|(idx, (_, ty))| (idx as u32, *ty))
    }

    fn alloc_local(&mut self, name: String, ty: WasmValType) -> u32 {
        let idx = self.locals.len() as u32;
        self.locals.push((name, ty));
        idx
    }

    fn emit_coerce(&mut self, from: WasmValType, to: WasmValType) {
        if from == to || to == WasmValType::Void {
            return;
        }
        match (from, to) {
            (WasmValType::I32, WasmValType::I64) => self.code.push(0xAC), // i64.extend_i32_s
            (WasmValType::I64, WasmValType::I32) => self.code.push(0xA7), // i32.wrap_i64
            (WasmValType::I32, WasmValType::F64) => self.code.push(0xB7), // f64.convert_i32_s
            (WasmValType::I32, WasmValType::F32) => self.code.push(0xB2), // f32.convert_i32_s
            (WasmValType::F64, WasmValType::I32) => self.code.push(0xAA), // i32.trunc_f64_s
            (WasmValType::F32, WasmValType::F64) => self.code.push(0xBB), // f64.promote_f32
            (WasmValType::F64, WasmValType::F32) => self.code.push(0xB6), // f32.demote_f64
            _ => {}
        }
    }

    fn compile_block(&mut self, expect_value: Option<WasmValType>) -> Result<WasmValType, String> {
        let mut produced = WasmValType::Void;

        while self.pos < self.toks.len() {
            if self.is_sym("}") {
                break;
            }
            if self.eat_sym(";") {
                continue;
            }

            // let [mut] name [: ty] = expr;
            if self.is_ident("let") {
                self.pos += 1;
                if self.is_ident("mut") {
                    self.pos += 1;
                }
                let name = match self.peek().cloned() {
                    Some(Tok::Ident(n)) => {
                        self.pos += 1;
                        n
                    }
                    _ => return Err("expected identifier after 'let' in wasm block".to_string()),
                };
                let mut explicit_ty = None;
                if self.eat_sym(":") {
                    if let Some(Tok::Ident(t)) = self.peek() {
                        explicit_ty = Some(WasmValType::from_rust_str(t));
                        self.pos += 1;
                    }
                }
                if !self.eat_sym("=") {
                    return Err(format!("expected '=' in wasm let binding '{}'", name));
                }
                let expr_ty = self.compile_expr()?;
                let local_ty = explicit_ty.unwrap_or(expr_ty);
                self.emit_coerce(expr_ty, local_ty);
                let lidx = self.alloc_local(name, local_ty);
                self.code.push(0x21); // local.set
                write_uleb128(&mut self.code, lidx as u64);
                self.eat_sym(";");
                produced = WasmValType::Void;
                continue;
            }

            // return [expr];
            if self.is_ident("return") {
                self.pos += 1;
                if self.ret_type != WasmValType::Void && !self.is_sym(";") {
                    let ety = self.compile_expr()?;
                    self.emit_coerce(ety, self.ret_type);
                }
                self.code.push(0x0F); // return
                self.eat_sym(";");
                produced = self.ret_type;
                continue;
            }

            // while cond { ... }
            if self.is_ident("while") {
                self.pos += 1;
                self.code.push(0x02); // block
                self.code.push(0x40);
                self.code.push(0x03); // loop
                self.code.push(0x40);
                let cty = self.compile_expr()?;
                self.emit_coerce(cty, WasmValType::I32);
                self.code.push(0x45); // i32.eqz
                self.code.push(0x0D); // br_if 1 (break block)
                self.code.push(0x01);
                if !self.eat_sym("{") {
                    return Err("expected '{' after while condition".to_string());
                }
                self.compile_block(None)?;
                if !self.eat_sym("}") {
                    return Err("expected '}' closing while loop".to_string());
                }
                self.code.push(0x0C); // br 0 (continue loop)
                self.code.push(0x00);
                self.code.push(0x0B); // end loop
                self.code.push(0x0B); // end block
                produced = WasmValType::Void;
                continue;
            }

            // Assignment: ident (= | += | -= | *=) expr;
            if let (Some(Tok::Ident(name)), Some(Tok::Sym(op))) =
                (self.toks.get(self.pos), self.toks.get(self.pos + 1))
            {
                if matches!(op.as_str(), "=" | "+=" | "-=" | "*=") {
                    let name = name.clone();
                    let op = op.clone();
                    let (lidx, lty) = self
                        .lookup_local(&name)
                        .ok_or_else(|| format!("undefined local '{}' in wasm assignment", name))?;
                    self.pos += 2;
                    if op != "=" {
                        self.code.push(0x20); // local.get
                        write_uleb128(&mut self.code, lidx as u64);
                    }
                    let rhs_ty = self.compile_expr()?;
                    self.emit_coerce(rhs_ty, lty);
                    match op.as_str() {
                        "+=" => self.emit_binop("+", lty)?,
                        "-=" => self.emit_binop("-", lty)?,
                        "*=" => self.emit_binop("*", lty)?,
                        _ => {}
                    }
                    self.code.push(0x21); // local.set
                    write_uleb128(&mut self.code, lidx as u64);
                    self.eat_sym(";");
                    produced = WasmValType::Void;
                    continue;
                }
            }

            // Expression statement OR trailing block value
            let ety = self.compile_expr()?;
            if self.eat_sym(";") {
                if ety != WasmValType::Void {
                    self.code.push(0x1A); // drop
                }
                produced = WasmValType::Void;
            } else {
                if let Some(target_ty) = expect_value {
                    self.emit_coerce(ety, target_ty);
                    produced = target_ty;
                } else {
                    if ety != WasmValType::Void {
                        self.code.push(0x1A); // drop
                    }
                    produced = WasmValType::Void;
                }
            }
        }

        Ok(produced)
    }

    fn compile_expr(&mut self) -> Result<WasmValType, String> {
        self.compile_or()
    }

    fn compile_or(&mut self) -> Result<WasmValType, String> {
        let mut lhs = self.compile_and()?;
        while self.eat_sym("||") {
            self.emit_coerce(lhs, WasmValType::I32);
            let rhs = self.compile_and()?;
            self.emit_coerce(rhs, WasmValType::I32);
            self.code.push(0x72); // i32.or
            lhs = WasmValType::I32;
        }
        Ok(lhs)
    }

    fn compile_and(&mut self) -> Result<WasmValType, String> {
        let mut lhs = self.compile_cmp()?;
        while self.eat_sym("&&") {
            self.emit_coerce(lhs, WasmValType::I32);
            let rhs = self.compile_cmp()?;
            self.emit_coerce(rhs, WasmValType::I32);
            self.code.push(0x71); // i32.and
            lhs = WasmValType::I32;
        }
        Ok(lhs)
    }

    fn coerce_pair(&mut self, lhs: WasmValType, after_lhs: usize, rhs: WasmValType) -> WasmValType {
        let common = promote_type(lhs, rhs);
        if rhs != common {
            self.emit_coerce(rhs, common);
        }
        if lhs != common {
            let mut tmp = Vec::new();
            std::mem::swap(&mut self.code, &mut tmp);
            let mut patched = Vec::with_capacity(tmp.len() + 2);
            patched.extend_from_slice(&tmp[..after_lhs]);
            self.emit_coerce(lhs, common);
            patched.extend_from_slice(&self.code);
            patched.extend_from_slice(&tmp[after_lhs..]);
            self.code = patched;
        }
        common
    }

    fn compile_cmp(&mut self) -> Result<WasmValType, String> {
        let mut lhs = self.compile_bit()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Sym(s)) if matches!(s.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") => s.clone(),
                _ => break,
            };
            self.pos += 1;
            let after_lhs = self.code.len();
            let rhs = self.compile_bit()?;
            let common = self.coerce_pair(lhs, after_lhs, rhs);
            let op_code = match (common, op.as_str()) {
                (WasmValType::I32, "==") => 0x46,
                (WasmValType::I32, "!=") => 0x47,
                (WasmValType::I32, "<") => 0x48,
                (WasmValType::I32, ">") => 0x4A,
                (WasmValType::I32, "<=") => 0x4C,
                (WasmValType::I32, ">=") => 0x4E,
                (WasmValType::I64, "==") => 0x51,
                (WasmValType::I64, "!=") => 0x52,
                (WasmValType::I64, "<") => 0x53,
                (WasmValType::I64, ">") => 0x55,
                (WasmValType::I64, "<=") => 0x57,
                (WasmValType::I64, ">=") => 0x59,
                (WasmValType::F64, "==") => 0x61,
                (WasmValType::F64, "!=") => 0x62,
                (WasmValType::F64, "<") => 0x63,
                (WasmValType::F64, ">") => 0x64,
                (WasmValType::F64, "<=") => 0x65,
                (WasmValType::F64, ">=") => 0x66,
                _ => return Err(format!("unsupported wasm comparison '{}'", op)),
            };
            self.code.push(op_code);
            lhs = WasmValType::I32;
        }
        Ok(lhs)
    }

    fn compile_bit(&mut self) -> Result<WasmValType, String> {
        let mut lhs = self.compile_add()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Sym(s)) if matches!(s.as_str(), "&" | "|" | "^" | "<<" | ">>") => s.clone(),
                _ => break,
            };
            self.pos += 1;
            let after_lhs = self.code.len();
            let rhs = self.compile_add()?;
            let common = self.coerce_pair(lhs, after_lhs, rhs);
            self.emit_binop(&op, common)?;
            lhs = common;
        }
        Ok(lhs)
    }

    fn compile_add(&mut self) -> Result<WasmValType, String> {
        let mut lhs = self.compile_mul()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Sym(s)) if s == "+" || s == "-" => s.clone(),
                _ => break,
            };
            self.pos += 1;
            let after_lhs = self.code.len();
            let rhs = self.compile_mul()?;
            let common = self.coerce_pair(lhs, after_lhs, rhs);
            self.emit_binop(&op, common)?;
            lhs = common;
        }
        Ok(lhs)
    }

    fn compile_mul(&mut self) -> Result<WasmValType, String> {
        let mut lhs = self.compile_cast()?;
        loop {
            let op = match self.peek() {
                Some(Tok::Sym(s)) if matches!(s.as_str(), "*" | "/" | "%") => s.clone(),
                _ => break,
            };
            self.pos += 1;
            let after_lhs = self.code.len();
            let rhs = self.compile_cast()?;
            let common = self.coerce_pair(lhs, after_lhs, rhs);
            self.emit_binop(&op, common)?;
            lhs = common;
        }
        Ok(lhs)
    }

    fn compile_cast(&mut self) -> Result<WasmValType, String> {
        let mut ty = self.compile_unary()?;
        while self.is_ident("as") {
            self.pos += 1;
            let target = match self.peek().cloned() {
                Some(Tok::Ident(t)) => {
                    self.pos += 1;
                    WasmValType::from_rust_str(&t)
                }
                _ => return Err("expected type after 'as' in wasm expression".to_string()),
            };
            self.emit_coerce(ty, target);
            ty = target;
        }
        Ok(ty)
    }

    fn compile_unary(&mut self) -> Result<WasmValType, String> {
        if self.eat_sym("-") {
            if let Some(Tok::Int(v)) = self.peek() {
                let v = *v;
                self.pos += 1;
                self.code.push(0x41);
                write_sleb128(&mut self.code, -v);
                return Ok(WasmValType::I32);
            }
            let zero_patch = self.code.len();
            self.code.push(0x41);
            self.code.push(0x00);
            let ty = self.compile_unary()?;
            if ty == WasmValType::F64 {
                self.code.truncate(zero_patch);
                let ty2 = self.compile_unary()?;
                self.code.push(0x9A); // f64.neg
                return Ok(ty2);
            }
            self.code.push(0x6B); // i32.sub
            return Ok(WasmValType::I32);
        }
        if self.eat_sym("!") {
            let ty = self.compile_unary()?;
            self.emit_coerce(ty, WasmValType::I32);
            self.code.push(0x45); // i32.eqz
            return Ok(WasmValType::I32);
        }
        self.compile_primary()
    }

    fn compile_primary(&mut self) -> Result<WasmValType, String> {
        // if cond { ... } else { ... }
        if self.is_ident("if") {
            self.pos += 1;
            let cty = self.compile_expr()?;
            self.emit_coerce(cty, WasmValType::I32);
            if !self.eat_sym("{") {
                return Err("expected '{' after if condition".to_string());
            }
            // Look ahead after `{ ... }` to see if `else` produces a value or void
            let has_val = self.ret_type != WasmValType::Void && block_ends_with_value(self.toks, self.pos);
            let block_ty = if has_val { self.ret_type } else { WasmValType::Void };
            self.code.push(0x04); // if
            self.code.push(block_ty.encoding());
            self.compile_block(if has_val { Some(block_ty) } else { None })?;
            if !self.eat_sym("}") {
                return Err("expected '}' closing if branch".to_string());
            }
            if self.is_ident("else") {
                self.pos += 1;
                if self.eat_sym("{") {
                    self.code.push(0x05); // else
                    self.compile_block(if has_val { Some(block_ty) } else { None })?;
                    if !self.eat_sym("}") {
                        return Err("expected '}' closing else branch".to_string());
                    }
                } else if self.is_ident("if") {
                    self.code.push(0x05);
                    let ety = self.compile_primary()?;
                    if has_val {
                        self.emit_coerce(ety, block_ty);
                    }
                }
            }
            self.code.push(0x0B); // end
            return Ok(block_ty);
        }

        if self.eat_sym("(") {
            let ty = self.compile_expr()?;
            if !self.eat_sym(")") {
                return Err("expected ')' in wasm expression".to_string());
            }
            return Ok(ty);
        }

        match self.peek().cloned() {
            Some(Tok::Int(v)) => {
                self.pos += 1;
                if v >= i32::MIN as i64 && v <= i32::MAX as i64 {
                    self.code.push(0x41); // i32.const
                    write_sleb128(&mut self.code, v);
                    Ok(WasmValType::I32)
                } else {
                    self.code.push(0x42); // i64.const
                    write_sleb128(&mut self.code, v);
                    Ok(WasmValType::I64)
                }
            }
            Some(Tok::Float(v)) => {
                self.pos += 1;
                self.code.push(0x44); // f64.const
                self.code.extend_from_slice(&v.to_le_bytes());
                Ok(WasmValType::F64)
            }
            Some(Tok::Ident(ident)) => {
                self.pos += 1;
                if ident == "true" {
                    self.code.push(0x41);
                    write_sleb128(&mut self.code, 1);
                    return Ok(WasmValType::I32);
                }
                if ident == "false" {
                    self.code.push(0x41);
                    write_sleb128(&mut self.code, 0);
                    return Ok(WasmValType::I32);
                }
                // Function call
                if self.eat_sym("(") {
                    let sig = self
                        .fn_sigs
                        .get(&ident)
                        .ok_or_else(|| format!("unknown function '{}' in wasm module", ident))?
                        .clone();
                    let mut arg_idx = 0usize;
                    while !self.is_sym(")") && self.pos < self.toks.len() {
                        let aty = self.compile_expr()?;
                        if let Some(&expected_ty) = sig.1.get(arg_idx) {
                            self.emit_coerce(aty, expected_ty);
                        }
                        arg_idx += 1;
                        if !self.eat_sym(",") {
                            break;
                        }
                    }
                    if !self.eat_sym(")") {
                        return Err(format!("expected ')' after call '{}'", ident));
                    }
                    self.code.push(0x10); // call
                    write_uleb128(&mut self.code, sig.0 as u64);
                    return Ok(sig.2);
                }
                let (lidx, lty) = self
                    .lookup_local(&ident)
                    .ok_or_else(|| format!("unknown variable '{}' in wasm expression", ident))?;
                self.code.push(0x20); // local.get
                write_uleb128(&mut self.code, lidx as u64);
                Ok(lty)
            }
            other => Err(format!("unexpected token {:?} in wasm expression", other)),
        }
    }

    fn emit_binop(&mut self, op: &str, ty: WasmValType) -> Result<(), String> {
        let code = match (ty, op) {
            (WasmValType::I32, "+") => 0x6A,
            (WasmValType::I32, "-") => 0x6B,
            (WasmValType::I32, "*") => 0x6C,
            (WasmValType::I32, "/") => 0x6D,
            (WasmValType::I32, "%") => 0x6F,
            (WasmValType::I32, "&") => 0x71,
            (WasmValType::I32, "|") => 0x72,
            (WasmValType::I32, "^") => 0x73,
            (WasmValType::I32, "<<") => 0x74,
            (WasmValType::I32, ">>") => 0x75,
            (WasmValType::I64, "+") => 0x7C,
            (WasmValType::I64, "-") => 0x7D,
            (WasmValType::I64, "*") => 0x7E,
            (WasmValType::I64, "/") => 0x7F,
            (WasmValType::I64, "%") => 0x81,
            (WasmValType::F32, "+") => 0x92,
            (WasmValType::F32, "-") => 0x93,
            (WasmValType::F32, "*") => 0x94,
            (WasmValType::F32, "/") => 0x95,
            (WasmValType::F64, "+") => 0xA0,
            (WasmValType::F64, "-") => 0xA1,
            (WasmValType::F64, "*") => 0xA2,
            (WasmValType::F64, "/") => 0xA3,
            _ => return Err(format!("unsupported wasm op '{}' for {:?}", op, ty)),
        };
        self.code.push(code);
        Ok(())
    }
}

fn block_ends_with_value(toks: &[Tok], mut pos: usize) -> bool {
    let mut depth = 1usize;
    let mut last_significant: Option<&Tok> = None;
    while pos < toks.len() && depth > 0 {
        match &toks[pos] {
            Tok::Sym(s) if s == "{" => depth += 1,
            Tok::Sym(s) if s == "}" => {
                depth -= 1;
                if depth == 0 {
                    pos += 1;
                    break;
                }
                last_significant = Some(&toks[pos]);
            }
            other => last_significant = Some(other),
        }
        pos += 1;
    }
    let has_else = matches!(toks.get(pos), Some(Tok::Ident(s)) if s == "else");
    has_else
        && !matches!(last_significant, None)
        && !matches!(last_significant, Some(Tok::Sym(s)) if s == ";")
}

fn promote_type(a: WasmValType, b: WasmValType) -> WasmValType {
    if a == WasmValType::F64 || b == WasmValType::F64 {
        WasmValType::F64
    } else if a == WasmValType::F32 || b == WasmValType::F32 {
        WasmValType::F32
    } else if a == WasmValType::I64 || b == WasmValType::I64 {
        WasmValType::I64
    } else {
        WasmValType::I32
    }
}

fn write_uleb128(out: &mut Vec<u8>, mut val: u64) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        if val != 0 {
            byte |= 0x80;
        }
        out.push(byte);
        if val == 0 {
            break;
        }
    }
}

fn write_sleb128(out: &mut Vec<u8>, mut val: i64) {
    loop {
        let mut byte = (val & 0x7F) as u8;
        val >>= 7;
        let done = (val == 0 && (byte & 0x40) == 0) || (val == -1 && (byte & 0x40) != 0);
        if !done {
            byte |= 0x80;
        }
        out.push(byte);
        if done {
            break;
        }
    }
}

fn write_section(out: &mut Vec<u8>, sec_id: u8, payload: &[u8]) {
    out.push(sec_id);
    write_uleb128(out, payload.len() as u64);
    out.extend_from_slice(payload);
}

/// Pure-Rust zero-dependency compiler from Rust `wasm` functions to spec-compliant `.wasm` binary bytes.
pub fn compile_builtin_wasm_bytes(code: &str) -> Result<Vec<u8>, String> {
    let parsed_fns = parse_wasm_functions(code)?;

    let mut fn_sigs: FastMap<String, (usize, Vec<WasmValType>, WasmValType)> = fast_map();
    for (idx, f) in parsed_fns.iter().enumerate() {
        let p_types: Vec<WasmValType> = f.params.iter().map(|(_, t)| *t).collect();
        fn_sigs.insert(f.name.clone(), (idx, p_types, f.ret_type));
    }

    let mut wasm = vec![0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00];

    // Section 1: Type section
    let mut type_sec = Vec::new();
    write_uleb128(&mut type_sec, parsed_fns.len() as u64);
    for f in &parsed_fns {
        type_sec.push(0x60);
        write_uleb128(&mut type_sec, f.params.len() as u64);
        for (_, pt) in &f.params {
            type_sec.push(pt.encoding());
        }
        if f.ret_type == WasmValType::Void {
            type_sec.push(0x00);
        } else {
            type_sec.push(0x01);
            type_sec.push(f.ret_type.encoding());
        }
    }
    write_section(&mut wasm, 0x01, &type_sec);

    // Section 3: Function section
    let mut fn_sec = Vec::new();
    write_uleb128(&mut fn_sec, parsed_fns.len() as u64);
    for idx in 0..parsed_fns.len() {
        write_uleb128(&mut fn_sec, idx as u64);
    }
    write_section(&mut wasm, 0x03, &fn_sec);

    // Section 7: Export section
    let mut exp_sec = Vec::new();
    write_uleb128(&mut exp_sec, parsed_fns.len() as u64);
    for (idx, f) in parsed_fns.iter().enumerate() {
        write_uleb128(&mut exp_sec, f.name.len() as u64);
        exp_sec.extend_from_slice(f.name.as_bytes());
        exp_sec.push(0x00); // func export
        write_uleb128(&mut exp_sec, idx as u64);
    }
    write_section(&mut wasm, 0x07, &exp_sec);

    // Section 10: Code section
    let mut code_sec = Vec::new();
    write_uleb128(&mut code_sec, parsed_fns.len() as u64);
    for f in &parsed_fns {
        let mut fc = FnCompiler {
            toks: &f.body_tokens,
            pos: 0,
            locals: f.params.clone(),
            param_count: f.params.len(),
            fn_sigs: &fn_sigs,
            ret_type: f.ret_type,
            code: Vec::new(),
        };
        let expect_ret = if f.ret_type == WasmValType::Void {
            None
        } else {
            Some(f.ret_type)
        };
        let produced = fc.compile_block(expect_ret)?;
        if expect_ret.is_some() && produced == WasmValType::Void && !fc.code.ends_with(&[0x0F]) {
            match f.ret_type {
                WasmValType::I32 => {
                    fc.code.push(0x41);
                    fc.code.push(0x00);
                }
                WasmValType::I64 => {
                    fc.code.push(0x42);
                    fc.code.push(0x00);
                }
                WasmValType::F32 => {
                    fc.code.push(0x43);
                    fc.code.extend_from_slice(&0f32.to_le_bytes());
                }
                WasmValType::F64 => {
                    fc.code.push(0x44);
                    fc.code.extend_from_slice(&0f64.to_le_bytes());
                }
                WasmValType::Void => {}
            }
        }
        fc.code.push(0x0B); // end function

        let extra_locals = &fc.locals[fc.param_count..];
        let mut body = Vec::new();
        write_uleb128(&mut body, extra_locals.len() as u64);
        for (_, lty) in extra_locals {
            body.push(0x01);
            body.push(lty.encoding());
        }
        body.extend_from_slice(&fc.code);

        write_uleb128(&mut code_sec, body.len() as u64);
        code_sec.extend_from_slice(&body);
    }
    write_section(&mut wasm, 0x0A, &code_sec);

    Ok(wasm)
}

fn has_toolchain_wasm32(toolchains_dir: &Path) -> bool {
    let Ok(entries) = std::fs::read_dir(toolchains_dir) else {
        return false;
    };
    for entry in entries.flatten() {
        let p = entry
            .path()
            .join("lib")
            .join("rustlib")
            .join("wasm32-unknown-unknown")
            .join("lib");
        if p.is_dir() {
            return true;
        }
    }
    false
}

/// Disk-first probe avoiding `rustc` process forks (~27ms + ~34MB RSS) when no `wasm32` sysroot is installed.
fn has_wasm32_target_sysroot(rustc_cmd: &str) -> bool {
    for sys_dir in [
        "/usr/lib/rustlib/wasm32-unknown-unknown/lib",
        "/usr/local/lib/rustlib/wasm32-unknown-unknown/lib",
        "/lib/rustlib/wasm32-unknown-unknown/lib",
    ] {
        if Path::new(sys_dir).is_dir() {
            return true;
        }
    }

    if let Some(prefix) = Path::new(rustc_cmd).parent().and_then(|p| p.parent()) {
        if prefix
            .join("lib")
            .join("rustlib")
            .join("wasm32-unknown-unknown")
            .join("lib")
            .is_dir()
        {
            return true;
        }
    }

    if let Ok(rh) = std::env::var("RUSTUP_HOME") {
        if !rh.is_empty() && has_toolchain_wasm32(&Path::new(&rh).join("toolchains")) {
            return true;
        }
    } else if let Ok(home) = std::env::var("HOME") {
        if !home.is_empty()
            && has_toolchain_wasm32(&Path::new(&home).join(".rustup").join("toolchains"))
        {
            return true;
        }
    }

    if let Some(base) = rustc_cmd.strip_suffix("/.cargo/bin/rustc") {
        if has_toolchain_wasm32(&Path::new(base).join(".rustup").join("toolchains")) {
            return true;
        }
    }

    if rustc_cmd == "rustc" {
        if let Ok(path_str) = std::env::var("PATH") {
            for dir in path_str.split(':') {
                if dir.is_empty()
                    || dir.starts_with("/mnt/")
                    || dir.ends_with("/.cargo/bin")
                    || dir == "/usr/bin"
                    || dir == "/usr/local/bin"
                {
                    continue;
                }
                if Path::new(dir).join("rustc").is_file() {
                    return true;
                }
            }
        }
    }

    false
}

fn rustc_wasm_target_ready() -> Option<String> {
    let rustc = resolve_rustc_cmd();
    if !has_wasm32_target_sysroot(&rustc) {
        return None;
    }

    let out = Command::new(&rustc)
        .args(["--print", "target-libdir", "--target", "wasm32-unknown-unknown"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let dir_str = String::from_utf8_lossy(&out.stdout).trim().to_string();
    let dir = Path::new(&dir_str);
    if !dir.exists() {
        return None;
    }
    let has_core = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| e.ok())
        .any(|e| e.file_name().to_string_lossy().starts_with("libcore-"));
    if has_core {
        Some(rustc)
    } else {
        None
    }
}

/// Compiles `<script lang="rust" context="wasm">` using `rustc --target wasm32-unknown-unknown` if installed,
/// otherwise falling back automatically to Zvelte's zero-dependency built-in `.wasm` compiler.
pub fn compile_wasm_module(code: &str, out_dir: Option<&Path>) -> Result<WasmCompileOutput, String> {
    let mut exported = parse_exported_functions(code);
    if exported.is_empty() {
        if let Ok(parsed) = parse_wasm_functions(code) {
            exported = parsed
                .into_iter()
                .map(|f| NativeFunction {
                    name: f.name,
                    params: f
                        .params
                        .into_iter()
                        .map(|(n, t)| super::native_compiler::NativeParam {
                            name: n,
                            type_name: match t {
                                WasmValType::I32 => "i32".to_string(),
                                WasmValType::I64 => "i64".to_string(),
                                WasmValType::F32 => "f32".to_string(),
                                WasmValType::F64 => "f64".to_string(),
                                WasmValType::Void => "void".to_string(),
                            },
                        })
                        .collect(),
                    return_type: match f.ret_type {
                        WasmValType::I32 => "i32".to_string(),
                        WasmValType::I64 => "i64".to_string(),
                        WasmValType::F32 => "f32".to_string(),
                        WasmValType::F64 => "f64".to_string(),
                        WasmValType::Void => "void".to_string(),
                    },
                })
                .collect();
        }
    }

    if let (Some(rustc_cmd), Some(dir)) = (rustc_wasm_target_ready(), out_dir) {
        let src_path = dir.join("wasm_mod.rs");
        let wrapped = if code.contains("#![no_std]") {
            code.to_string()
        } else {
            format!(
                "#![no_std]\n#[panic_handler]\nfn __zv_panic(_info: &core::panic::PanicInfo) -> ! {{ loop {{}} }}\n{}",
                code
            )
        };
        if std::fs::write(&src_path, wrapped).is_ok() {
            let status = Command::new(&rustc_cmd)
                .current_dir(dir)
                .args([
                    "--target",
                    "wasm32-unknown-unknown",
                    "--crate-type",
                    "cdylib",
                    "-C",
                    "opt-level=z",
                    "wasm_mod.rs",
                    "-o",
                    "app.wasm",
                ])
                .output();
            if let Ok(out) = status {
                if out.status.success() {
                    if let Ok(bytes) = std::fs::read(dir.join("app.wasm")) {
                        let _ = std::fs::remove_file(&src_path);
                        return Ok(WasmCompileOutput {
                            wasm_bytes: bytes,
                            exported_functions: exported,
                            used_builtin: false,
                        });
                    }
                }
            }
            let _ = std::fs::remove_file(&src_path);
        }
    }

    let wasm_bytes = compile_builtin_wasm_bytes(code)?;
    Ok(WasmCompileOutput {
        wasm_bytes,
        exported_functions: exported,
        used_builtin: true,
    })
}

pub fn base64_encode(input: &[u8]) -> String {
    const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(((input.len() + 2) / 3) * 4);
    let mut i = 0usize;
    while i + 3 <= input.len() {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8) | (input[i + 2] as u32);
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(B64[((n >> 6) & 63) as usize] as char);
        out.push(B64[(n & 63) as usize] as char);
        i += 3;
    }
    let rem = input.len() - i;
    if rem == 1 {
        let n = (input[i] as u32) << 16;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push('=');
        out.push('=');
    } else if rem == 2 {
        let n = ((input[i] as u32) << 16) | ((input[i + 1] as u32) << 8);
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        out.push(B64[((n >> 6) & 63) as usize] as char);
        out.push('=');
    }
    out
}

pub fn generate_wasm_js_bridge(funcs: &[NativeFunction], wasm_bytes: &[u8], wasm_url: &str) -> String {
    let b64 = base64_encode(wasm_bytes);
    let mut out = format!(
        r#"  // Zvelte WebAssembly (wasm32) Runtime
  const __wasm_b64 = "{}";
  let __wasm_exports = null;
  function __decodeWasmB64(b) {{
    if (typeof Uint8Array === "undefined") return new Uint8Array(0);
    if (typeof atob === "function") {{
      const bin = atob(b);
      const arr = new Uint8Array(bin.length);
      for (let i = 0; i < bin.length; i++) arr[i] = bin.charCodeAt(i);
      return arr;
    }}
    if (typeof Buffer !== "undefined") return new Uint8Array(Buffer.from(b, "base64"));
    return new Uint8Array(0);
  }}
  (function __initZvelteWasm() {{
    if (typeof WebAssembly === "undefined") return;
    const bytes = __decodeWasmB64(__wasm_b64);
    try {{
      const mod = new WebAssembly.Module(bytes);
      __wasm_exports = new WebAssembly.Instance(mod, {{}}).exports;
    }} catch (_) {{
      const prom = (typeof fetch === "function" && typeof WebAssembly.instantiateStreaming === "function")
        ? WebAssembly.instantiateStreaming(fetch("{}")).catch(function() {{ return WebAssembly.instantiate(bytes, {{}}); }})
        : WebAssembly.instantiate(bytes, {{}});
      prom.then(function(res) {{
        __wasm_exports = (res.instance ? res.instance : res).exports;
        if (typeof update === "function") update();
      }}).catch(function(err) {{ console.error("[Zvelte WASM Error]", err); }});
    }}
  }})();
  window.__zvelte_wasm = function() {{ return __wasm_exports; }};
"#,
        b64, wasm_url
    );

    for f in funcs {
        let _ = write!(
            out,
            r#"  function {}(...args) {{
    if (__wasm_exports && typeof __wasm_exports.{} === "function") {{
      return __wasm_exports.{}(...args);
    }}
    return 0;
  }}
  window.{} = {};
"#,
            f.name, f.name, f.name, f.name, f.name
        );
    }

    out
}
