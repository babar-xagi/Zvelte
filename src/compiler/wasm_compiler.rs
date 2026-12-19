use std::fmt::Write as _;
use std::path::Path;
use std::process::Command;

use crate::fast_hash::{fast_map, fast_set, is_ident_cont, is_ident_start, is_ws, FastMap, FastSet};
use super::native_compiler::{parse_exported_functions, resolve_rustc_cmd, NativeFunction};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WasmValType {
    I32,
    I64,
    F32,
    F64,
    Void,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WasmAbiKind {
    Scalar(WasmValType),
    Str,
    Json,
}

impl WasmAbiKind {
    pub fn from_rust_str(s: &str) -> Self {
        let t = s.trim();
        match t {
            "&str" | "str" | "String" | "&String" | "Str" => WasmAbiKind::Str,
            "Json" | "JSON" | "&Json" => WasmAbiKind::Json,
            _ => WasmAbiKind::Scalar(WasmValType::from_rust_str(t)),
        }
    }

    fn return_wasm_type(&self) -> WasmValType {
        match self {
            WasmAbiKind::Scalar(v) => *v,
            // Fat pointer packed in i64: (ptr << 32) | len
            WasmAbiKind::Str | WasmAbiKind::Json => WasmValType::I64,
        }
    }
}

impl WasmValType {
    fn from_rust_str(s: &str) -> Self {
        match s.trim() {
            "i32" | "u32" | "isize" | "usize" | "bool" | "u8" | "i8" | "u16" | "i16" => {
                WasmValType::I32
            }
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
    abi_params: Vec<(String, WasmAbiKind, String)>,
    wasm_params: Vec<(String, WasmValType)>,
    str_params: FastSet<String>,
    ret_rust_str: String,
    ret_type: WasmValType,
    body_tokens: Vec<Tok>,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Ident(String),
    Int(i64),
    Float(f64),
    Str(String),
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
        // Byte char literal: b'a', b'\n', etc.
        if b == b'b' && i + 2 < len && bytes[i + 1] == b'\'' {
            i += 2;
            let val: u8 = if bytes[i] == b'\\' && i + 1 < len {
                i += 1;
                let esc = match bytes[i] {
                    b'n' => b'\n',
                    b'r' => b'\r',
                    b't' => b'\t',
                    b'0' => 0,
                    b'\\' => b'\\',
                    b'\'' => b'\'',
                    b'"' => b'"',
                    other => other,
                };
                i += 1;
                esc
            } else {
                let c = bytes[i];
                i += 1;
                c
            };
            if i < len && bytes[i] == b'\'' {
                i += 1;
            }
            out.push(Tok::Int(val as i64));
            continue;
        }
        // Char literal: 'a' -> ASCII/Unicode codepoint i32
        if b == b'\'' && i + 2 < len {
            i += 1;
            let val: i64 = if bytes[i] == b'\\' && i + 1 < len {
                i += 1;
                let esc = match bytes[i] {
                    b'n' => b'\n' as i64,
                    b'r' => b'\r' as i64,
                    b't' => b'\t' as i64,
                    b'0' => 0,
                    b'\\' => b'\\' as i64,
                    b'\'' => b'\'' as i64,
                    b'"' => b'"' as i64,
                    other => other as i64,
                };
                i += 1;
                esc
            } else {
                let ch = src[i..].chars().next().unwrap();
                i += ch.len_utf8();
                ch as i64
            };
            if i < len && bytes[i] == b'\'' {
                i += 1;
            }
            out.push(Tok::Int(val));
            continue;
        }
        // String literal: "..."
        if b == b'"' {
            i += 1;
            let mut s = String::new();
            while i < len {
                if bytes[i] == b'\\' && i + 1 < len {
                    i += 1;
                    match bytes[i] {
                        b'n' => {
                            s.push('\n');
                            i += 1;
                        }
                        b'r' => {
                            s.push('\r');
                            i += 1;
                        }
                        b't' => {
                            s.push('\t');
                            i += 1;
                        }
                        b'0' => {
                            s.push('\0');
                            i += 1;
                        }
                        b'\\' => {
                            s.push('\\');
                            i += 1;
                        }
                        b'"' => {
                            s.push('"');
                            i += 1;
                        }
                        _ => {
                            let ch = src[i..].chars().next().unwrap();
                            s.push(ch);
                            i += ch.len_utf8();
                        }
                    }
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
            out.push(Tok::Str(s));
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
                .trim_end_matches("u64")
                .trim_end_matches("f32")
                .trim_end_matches("f64");
            if is_float {
                if let Ok(v) = clean.parse::<f64>() {
                    out.push(Tok::Float(v));
                }
            } else if let Some(hex) = clean.strip_prefix("0x").or_else(|| clean.strip_prefix("0X")) {
                if let Ok(v) = i64::from_str_radix(hex, 16) {
                    out.push(Tok::Int(v));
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

fn parse_rust_type_tokens(toks: &[Tok], i: &mut usize) -> String {
    let mut ty = String::new();
    while *i < toks.len() {
        match &toks[*i] {
            Tok::Sym(s) if s == "&" || s == "*" => {
                ty.push_str(s);
                *i += 1;
            }
            Tok::Ident(kw) if kw == "mut" || kw == "const" => {
                if !ty.is_empty() && !ty.ends_with(' ') {
                    ty.push(' ');
                }
                ty.push_str(kw);
                ty.push(' ');
                *i += 1;
            }
            Tok::Ident(name) => {
                ty.push_str(name);
                *i += 1;
                break;
            }
            Tok::Sym(s) if s == "(" => {
                *i += 1;
                if matches!(toks.get(*i), Some(Tok::Sym(c)) if c == ")") {
                    *i += 1;
                }
                return "void".to_string();
            }
            _ => break,
        }
    }
    if ty.is_empty() {
        "i32".to_string()
    } else {
        ty.trim().to_string()
    }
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
            let mut abi_params = Vec::new();
            let mut wasm_params = Vec::new();
            let mut str_params = fast_set();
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
                let raw_ty = parse_rust_type_tokens(&toks, &mut i);
                let abi = WasmAbiKind::from_rust_str(&raw_ty);
                match abi {
                    WasmAbiKind::Str | WasmAbiKind::Json => {
                        wasm_params.push((format!("{}_ptr", p_name), WasmValType::I32));
                        wasm_params.push((format!("{}_len", p_name), WasmValType::I32));
                        str_params.insert(p_name.clone());
                    }
                    WasmAbiKind::Scalar(vty) => {
                        wasm_params.push((p_name.clone(), vty));
                    }
                }
                abi_params.push((p_name, abi, raw_ty));
            }
            if matches!(toks.get(i), Some(Tok::Sym(s)) if s == ")") {
                i += 1;
            }
            let mut ret_rust_str = "void".to_string();
            let mut ret_abi = WasmAbiKind::Scalar(WasmValType::Void);
            if matches!(toks.get(i), Some(Tok::Sym(s)) if s == "->") {
                i += 1;
                ret_rust_str = parse_rust_type_tokens(&toks, &mut i);
                ret_abi = WasmAbiKind::from_rust_str(&ret_rust_str);
            }
            let ret_type = ret_abi.return_wasm_type();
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
                abi_params,
                wasm_params,
                str_params,
                ret_rust_str,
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

const DATA_BASE_OFFSET: u32 = 64; // 0..64 reserved for WASI scratch iovec/clock buffers

struct DataPool {
    bytes: Vec<u8>,
    interned: FastMap<String, (u32, u32)>,
}

impl DataPool {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            interned: fast_map(),
        }
    }

    fn intern(&mut self, s: &str) -> (u32, u32) {
        if let Some(&entry) = self.interned.get(s) {
            return entry;
        }
        let ptr = DATA_BASE_OFFSET + (self.bytes.len() as u32);
        let len = s.len() as u32;
        self.bytes.extend_from_slice(s.as_bytes());
        self.interned.insert(s.to_string(), (ptr, len));
        (ptr, len)
    }

    fn heap_base(&self) -> u32 {
        let end = DATA_BASE_OFFSET + (self.bytes.len() as u32);
        let aligned = (end + 15) & !15;
        aligned.max(1024)
    }
}

struct RuntimeIndices {
    wasi_fd_write: Option<u32>,
    wasi_clock_time_get: Option<u32>,
    alloc_fn: u32,
    reset_heap_fn: u32,
    memcpy_fn: u32,
}

struct FnCompiler<'a> {
    toks: &'a [Tok],
    pos: usize,
    locals: Vec<(String, WasmValType)>,
    param_count: usize,
    str_params: &'a FastSet<String>,
    fn_sigs: &'a FastMap<String, (usize, Vec<WasmValType>, WasmValType)>,
    rt: &'a RuntimeIndices,
    data_pool: &'a mut DataPool,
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
                    let raw_ty = parse_rust_type_tokens(self.toks, &mut self.pos);
                    explicit_ty = Some(WasmAbiKind::from_rust_str(&raw_ty).return_wasm_type());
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
            } else if let Some(target_ty) = expect_value {
                self.emit_coerce(ety, target_ty);
                produced = target_ty;
            } else {
                if ety != WasmValType::Void {
                    self.code.push(0x1A); // drop
                }
                produced = WasmValType::Void;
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
                Some(Tok::Sym(s))
                    if matches!(s.as_str(), "==" | "!=" | "<" | "<=" | ">" | ">=") =>
                {
                    s.clone()
                }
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
                Some(Tok::Sym(s)) if matches!(s.as_str(), "&" | "|" | "^" | "<<" | ">>") => {
                    s.clone()
                }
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

    fn expect_call_arg_i32(&mut self, fn_name: &str) -> Result<(), String> {
        let ty = self.compile_expr()?;
        self.emit_coerce(ty, WasmValType::I32);
        let _ = fn_name;
        Ok(())
    }

    fn compile_builtin_intrinsic(&mut self, ident: &str) -> Result<Option<WasmValType>, String> {
        match ident {
            "mem_alloc" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_alloc(len)".to_string());
                }
                self.code.push(0x10); // call __zvelte_alloc
                write_uleb128(&mut self.code, self.rt.alloc_fn as u64);
                Ok(Some(WasmValType::I32))
            }
            "mem_reset_heap" => {
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_reset_heap()".to_string());
                }
                self.code.push(0x10);
                write_uleb128(&mut self.code, self.rt.reset_heap_fn as u64);
                Ok(Some(WasmValType::Void))
            }
            "mem_load_u8" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_load_u8(ptr)".to_string());
                }
                self.code.extend_from_slice(&[0x2D, 0x00, 0x00]); // i32.load8_u align=0 offset=0
                Ok(Some(WasmValType::I32))
            }
            "mem_store_u8" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(",") {
                    return Err("expected ',' in mem_store_u8(ptr, val)".to_string());
                }
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_store_u8(ptr, val)".to_string());
                }
                self.code.extend_from_slice(&[0x3A, 0x00, 0x00]); // i32.store8 align=0 offset=0
                Ok(Some(WasmValType::Void))
            }
            "mem_load_i32" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_load_i32(ptr)".to_string());
                }
                self.code.extend_from_slice(&[0x28, 0x02, 0x00]); // i32.load align=2 offset=0
                Ok(Some(WasmValType::I32))
            }
            "mem_store_i32" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(",") {
                    return Err("expected ',' in mem_store_i32(ptr, val)".to_string());
                }
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_store_i32(ptr, val)".to_string());
                }
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // i32.store align=2 offset=0
                Ok(Some(WasmValType::Void))
            }
            "mem_load_f64" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_load_f64(ptr)".to_string());
                }
                self.code.extend_from_slice(&[0x2B, 0x03, 0x00]); // f64.load align=3 offset=0
                Ok(Some(WasmValType::F64))
            }
            "mem_store_f64" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(",") {
                    return Err("expected ',' in mem_store_f64(ptr, val)".to_string());
                }
                let vty = self.compile_expr()?;
                self.emit_coerce(vty, WasmValType::F64);
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_store_f64(ptr, val)".to_string());
                }
                self.code.extend_from_slice(&[0x39, 0x03, 0x00]); // f64.store align=3 offset=0
                Ok(Some(WasmValType::Void))
            }
            "mem_copy" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(",") {
                    return Err("expected ',' in mem_copy(dst, src, len)".to_string());
                }
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(",") {
                    return Err("expected ',' in mem_copy(dst, src, len)".to_string());
                }
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_copy(dst, src, len)".to_string());
                }
                self.code.push(0x10); // call __zvelte_memcpy
                write_uleb128(&mut self.code, self.rt.memcpy_fn as u64);
                Ok(Some(WasmValType::Void))
            }
            "mem_copy_str" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(",") {
                    return Err("expected ',' in mem_copy_str(dst, \"...\")".to_string());
                }
                let lit = match self.peek().cloned() {
                    Some(Tok::Str(s)) => {
                        self.pos += 1;
                        s
                    }
                    _ => return Err("expected string literal in mem_copy_str(dst, \"...\")".to_string()),
                };
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_copy_str".to_string());
                }
                let (src_ptr, lit_len) = self.data_pool.intern(&lit);
                self.code.push(0x41);
                write_sleb128(&mut self.code, src_ptr as i64);
                self.code.push(0x41);
                write_sleb128(&mut self.code, lit_len as i64);
                self.code.push(0x10); // call __zvelte_memcpy
                write_uleb128(&mut self.code, self.rt.memcpy_fn as u64);
                Ok(Some(WasmValType::Void))
            }
            "mem_size" => {
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_size()".to_string());
                }
                self.code.extend_from_slice(&[0x3F, 0x00]); // memory.size 0
                Ok(Some(WasmValType::I32))
            }
            "mem_grow" => {
                self.expect_call_arg_i32(ident)?;
                if !self.eat_sym(")") {
                    return Err("expected ')' after mem_grow(pages)".to_string());
                }
                self.code.extend_from_slice(&[0x40, 0x00]); // memory.grow 0
                Ok(Some(WasmValType::I32))
            }
            "str_pack" => {
                self.expect_call_arg_i32(ident)?;
                self.code.push(0xAD); // i64.extend_i32_u
                self.code.push(0x42); // i64.const 32
                write_sleb128(&mut self.code, 32);
                self.code.push(0x86); // i64.shl
                if !self.eat_sym(",") {
                    return Err("expected ',' in str_pack(ptr, len)".to_string());
                }
                self.expect_call_arg_i32(ident)?;
                self.code.push(0xAD); // i64.extend_i32_u
                self.code.push(0x84); // i64.or
                if !self.eat_sym(")") {
                    return Err("expected ')' after str_pack(ptr, len)".to_string());
                }
                Ok(Some(WasmValType::I64))
            }
            "str_ptr" => {
                let ty = self.compile_expr()?;
                self.emit_coerce(ty, WasmValType::I64);
                if !self.eat_sym(")") {
                    return Err("expected ')' after str_ptr(packed)".to_string());
                }
                self.code.push(0x42);
                write_sleb128(&mut self.code, 32);
                self.code.push(0x88); // i64.shr_u
                self.code.push(0xA7); // i32.wrap_i64
                Ok(Some(WasmValType::I32))
            }
            "str_len" => {
                let ty = self.compile_expr()?;
                self.emit_coerce(ty, WasmValType::I64);
                if !self.eat_sym(")") {
                    return Err("expected ')' after str_len(packed)".to_string());
                }
                self.code.push(0xA7); // i32.wrap_i64
                Ok(Some(WasmValType::I32))
            }
            "str_lit_ptr" | "str_lit_len" => {
                let lit = match self.peek().cloned() {
                    Some(Tok::Str(s)) => {
                        self.pos += 1;
                        s
                    }
                    _ => return Err(format!("expected string literal in {}(...)", ident)),
                };
                if !self.eat_sym(")") {
                    return Err(format!("expected ')' after {}", ident));
                }
                let (ptr, len) = self.data_pool.intern(&lit);
                self.code.push(0x41);
                write_sleb128(&mut self.code, if ident == "str_lit_ptr" { ptr } else { len } as i64);
                Ok(Some(WasmValType::I32))
            }
            "wasi_log" => {
                // Scratch iovec at addr 0 (ptr) and addr 4 (len); nwritten at addr 8
                self.code.extend_from_slice(&[0x41, 0x00]); // i32.const 0
                self.expect_call_arg_i32(ident)?;
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // i32.store [0] = ptr
                if !self.eat_sym(",") {
                    return Err("expected ',' in wasi_log(ptr, len)".to_string());
                }
                self.code.extend_from_slice(&[0x41, 0x04]); // i32.const 4
                self.expect_call_arg_i32(ident)?;
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]); // i32.store [4] = len
                if !self.eat_sym(")") {
                    return Err("expected ')' after wasi_log(ptr, len)".to_string());
                }
                let fd_write_idx = self
                    .rt
                    .wasi_fd_write
                    .ok_or_else(|| "internal error: missing wasi fd_write import".to_string())?;
                // fd_write(fd=1, iovs=0, iovs_len=1, nwritten=8) -> errno
                self.code.extend_from_slice(&[0x41, 0x01, 0x41, 0x00, 0x41, 0x01, 0x41, 0x08]);
                self.code.push(0x10);
                write_uleb128(&mut self.code, fd_write_idx as u64);
                self.code.push(0x1A); // drop errno
                Ok(Some(WasmValType::Void))
            }
            "wasi_log_str" => {
                let lit = match self.peek().cloned() {
                    Some(Tok::Str(s)) => {
                        self.pos += 1;
                        s
                    }
                    _ => return Err("expected string literal in wasi_log_str(\"...\")".to_string()),
                };
                if !self.eat_sym(")") {
                    return Err("expected ')' after wasi_log_str".to_string());
                }
                let (ptr, len) = self.data_pool.intern(&lit);
                self.code.extend_from_slice(&[0x41, 0x00]);
                self.code.push(0x41);
                write_sleb128(&mut self.code, ptr as i64);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                self.code.extend_from_slice(&[0x41, 0x04]);
                self.code.push(0x41);
                write_sleb128(&mut self.code, len as i64);
                self.code.extend_from_slice(&[0x36, 0x02, 0x00]);
                let fd_write_idx = self
                    .rt
                    .wasi_fd_write
                    .ok_or_else(|| "internal error: missing wasi fd_write import".to_string())?;
                self.code.extend_from_slice(&[0x41, 0x01, 0x41, 0x00, 0x41, 0x01, 0x41, 0x08]);
                self.code.push(0x10);
                write_uleb128(&mut self.code, fd_write_idx as u64);
                self.code.push(0x1A);
                Ok(Some(WasmValType::Void))
            }
            "wasi_clock_ms" => {
                if !self.eat_sym(")") {
                    return Err("expected ')' after wasi_clock_ms()".to_string());
                }
                let clk_idx = self
                    .rt
                    .wasi_clock_time_get
                    .ok_or_else(|| "internal error: missing wasi clock_time_get import".to_string())?;
                // clock_time_get(clock_id=0, precision=1_000_000i64, out_ptr=16) -> errno
                self.code.extend_from_slice(&[0x41, 0x00]); // id = REALTIME (0)
                self.code.push(0x42);
                write_sleb128(&mut self.code, 1_000_000);
                self.code.extend_from_slice(&[0x41, 0x10]); // out_ptr = 16
                self.code.push(0x10);
                write_uleb128(&mut self.code, clk_idx as u64);
                self.code.push(0x1A); // drop errno
                self.code.extend_from_slice(&[0x41, 0x10, 0x29, 0x03, 0x00]); // i64.load [16]
                self.code.push(0x42);
                write_sleb128(&mut self.code, 1_000_000);
                self.code.push(0x80); // i64.div_u
                Ok(Some(WasmValType::I64))
            }
            _ => Ok(None),
        }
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
            let has_val =
                self.ret_type != WasmValType::Void && block_ends_with_value(self.toks, self.pos);
            let block_ty = if has_val {
                self.ret_type
            } else {
                WasmValType::Void
            };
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
            Some(Tok::Str(lit)) => {
                self.pos += 1;
                let (ptr, len) = self.data_pool.intern(&lit);
                let packed: i64 = (((ptr as u64) << 32) | (len as u64)) as i64;
                self.code.push(0x42); // i64.const packed fat-ptr
                write_sleb128(&mut self.code, packed);
                Ok(WasmValType::I64)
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

                // String / Json slice parameter method sugar: s.len(), s.as_ptr(), s.byte_at(i)
                if self.str_params.contains(&ident) && self.eat_sym(".") {
                    let method = match self.peek().cloned() {
                        Some(Tok::Ident(m)) => {
                            self.pos += 1;
                            m
                        }
                        _ => return Err(format!("expected method name after '{}.'", ident)),
                    };
                    if !self.eat_sym("(") {
                        return Err(format!("expected '(' after '{}.{}'", ident, method));
                    }
                    let ptr_name = format!("{}_ptr", ident);
                    let len_name = format!("{}_len", ident);
                    match method.as_str() {
                        "len" => {
                            if !self.eat_sym(")") {
                                return Err(format!("expected ')' after '{}.len()'", ident));
                            }
                            let (lidx, _) = self.lookup_local(&len_name).unwrap();
                            self.code.push(0x20);
                            write_uleb128(&mut self.code, lidx as u64);
                            return Ok(WasmValType::I32);
                        }
                        "as_ptr" => {
                            if !self.eat_sym(")") {
                                return Err(format!("expected ')' after '{}.as_ptr()'", ident));
                            }
                            let (lidx, _) = self.lookup_local(&ptr_name).unwrap();
                            self.code.push(0x20);
                            write_uleb128(&mut self.code, lidx as u64);
                            return Ok(WasmValType::I32);
                        }
                        "byte_at" => {
                            let (pidx, _) = self.lookup_local(&ptr_name).unwrap();
                            self.code.push(0x20);
                            write_uleb128(&mut self.code, pidx as u64);
                            let ity = self.compile_expr()?;
                            self.emit_coerce(ity, WasmValType::I32);
                            if !self.eat_sym(")") {
                                return Err(format!("expected ')' after '{}.byte_at(i)'", ident));
                            }
                            self.code.push(0x6A); // i32.add
                            self.code.extend_from_slice(&[0x2D, 0x00, 0x00]); // i32.load8_u
                            return Ok(WasmValType::I32);
                        }
                        _ => {
                            return Err(format!(
                                "unsupported method '{}.{}' in wasm block (supported: len, as_ptr, byte_at)",
                                ident, method
                            ));
                        }
                    }
                }

                // Function / intrinsic call
                if self.eat_sym("(") {
                    if let Some(res_ty) = self.compile_builtin_intrinsic(&ident)? {
                        return Ok(res_ty);
                    }
                    let sig = self
                        .fn_sigs
                        .get(&ident)
                        .ok_or_else(|| format!("unknown function '{}' in wasm module", ident))?
                        .clone();
                    let mut arg_idx = 0usize;
                    while !self.is_sym(")") && self.pos < self.toks.len() {
                        // Passing a string slice param directly forwards both (ptr, len)
                        if let Some(Tok::Ident(arg_ident)) = self.peek().cloned() {
                            if self.str_params.contains(&arg_ident)
                                && matches!(
                                    self.toks.get(self.pos + 1),
                                    Some(Tok::Sym(s)) if s == "," || s == ")"
                                )
                            {
                                self.pos += 1;
                                let (pidx, _) =
                                    self.lookup_local(&format!("{}_ptr", arg_ident)).unwrap();
                                let (lidx, _) =
                                    self.lookup_local(&format!("{}_len", arg_ident)).unwrap();
                                self.code.push(0x20);
                                write_uleb128(&mut self.code, pidx as u64);
                                self.code.push(0x20);
                                write_uleb128(&mut self.code, lidx as u64);
                                arg_idx += 2;
                                if !self.eat_sym(",") {
                                    break;
                                }
                                continue;
                            }
                        }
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

                // A slice expression uses the same packed return ABI as str_pack.
                // Forwarding an input slice requires no allocation or memory copy.
                if self.str_params.contains(&ident) {
                    let (ptr, _) = self.lookup_local(&format!("{}_ptr", ident)).unwrap();
                    let (len, _) = self.lookup_local(&format!("{}_len", ident)).unwrap();
                    self.code.push(0x20); // local.get ptr
                    write_uleb128(&mut self.code, ptr as u64);
                    self.code.extend_from_slice(&[0xad, 0x42, 32, 0x86]); // extend, shift by 32
                    self.code.push(0x20); // local.get len
                    write_uleb128(&mut self.code, len as u64);
                    self.code.extend_from_slice(&[0xad, 0x84]); // extend, or
                    return Ok(WasmValType::I64);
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
            (WasmValType::I64, "&") => 0x83,
            (WasmValType::I64, "|") => 0x84,
            (WasmValType::I64, "^") => 0x85,
            (WasmValType::I64, "<<") => 0x86,
            (WasmValType::I64, ">>") => 0x88,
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
        && last_significant.is_some()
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

fn write_type_sig(out: &mut Vec<u8>, params: &[WasmValType], ret: WasmValType) {
    out.push(0x60);
    write_uleb128(out, params.len() as u64);
    for pt in params {
        out.push(pt.encoding());
    }
    if ret == WasmValType::Void {
        out.push(0x00);
    } else {
        out.push(0x01);
        out.push(ret.encoding());
    }
}

fn write_export(out: &mut Vec<u8>, name: &str, kind: u8, idx: u32) {
    write_uleb128(out, name.len() as u64);
    out.extend_from_slice(name.as_bytes());
    out.push(kind);
    write_uleb128(out, idx as u64);
}

fn build_alloc_body() -> Vec<u8> {
    // fn __zvelte_alloc(len: i32) -> i32
    // local 0 = len, local 1 = ptr, local 2 = aligned_end, local 3 = cur_bytes
    let mut body = Vec::new();
    body.push(0x01); // 1 local decl group
    body.push(0x03); // 3 extra i32 locals (1, 2, 3)
    body.push(0x7F);

    // ptr = __heap_ptr (global 0)
    body.extend_from_slice(&[0x23, 0x00, 0x21, 0x01]);
    // aligned_end = ((ptr + len + 7) & -8); leave on stack via local.tee 2
    body.extend_from_slice(&[0x20, 0x01, 0x20, 0x00, 0x6A, 0x41, 0x07, 0x6A, 0x41, 0x78, 0x71, 0x22, 0x02]);
    // cur_bytes = memory.size(0) << 16; leave on stack via local.tee 3
    body.extend_from_slice(&[0x3F, 0x00, 0x41, 0x10, 0x74, 0x22, 0x03]);
    // if aligned_end >u cur_bytes
    body.extend_from_slice(&[0x4B, 0x04, 0x40]);
    // needed_pages = ((aligned_end - cur_bytes) + 65535) >>u 16
    body.extend_from_slice(&[0x20, 0x02, 0x20, 0x03, 0x6B]);
    body.push(0x41);
    write_sleb128(&mut body, 65535);
    body.extend_from_slice(&[0x6A, 0x41, 0x10, 0x76]);
    // memory.grow 0; drop
    body.extend_from_slice(&[0x40, 0x00, 0x1A]);
    // end if
    body.push(0x0B);
    // __heap_ptr = aligned_end
    body.extend_from_slice(&[0x20, 0x02, 0x24, 0x00]);
    // return ptr
    body.extend_from_slice(&[0x20, 0x01, 0x0B]);
    body
}

fn build_reset_heap_body(heap_base: u32) -> Vec<u8> {
    let mut body = Vec::new();
    body.push(0x00); // 0 extra locals
    body.push(0x41);
    write_sleb128(&mut body, heap_base as i64);
    body.extend_from_slice(&[0x24, 0x00, 0x0B]);
    body
}

fn build_memcpy_body() -> Vec<u8> {
    // local.get dst, src, len; memory.copy 0 0. Handles overlapping ranges.
    vec![0x00, 0x20, 0, 0x20, 1, 0x20, 2, 0xfc, 0x0a, 0, 0, 0x0b]
}

fn scan_wasi_usage(parsed_fns: &[ParsedWasmFn]) -> (bool, bool) {
    let mut uses_fd_write = false;
    let mut uses_clock = false;
    for f in parsed_fns {
        for tok in &f.body_tokens {
            if let Tok::Ident(id) = tok {
                if id == "wasi_log" || id == "wasi_log_str" {
                    uses_fd_write = true;
                } else if id == "wasi_clock_ms" {
                    uses_clock = true;
                }
            }
        }
    }
    (uses_fd_write, uses_clock)
}

/// Pure-Rust zero-dependency compiler from Rust `wasm` functions to spec-compliant `.wasm`
/// binary bytes with shared linear memory, bump allocator, static data segments, string/JSON
/// fat-pointer ABI, and optional WASI Preview 1 (`wasi_snapshot_preview1`) host imports.
pub fn compile_builtin_wasm_bytes(code: &str) -> Result<Vec<u8>, String> {
    let parsed_fns = parse_wasm_functions(code)?;
    let (uses_fd_write, uses_clock) = scan_wasi_usage(&parsed_fns);

    // Assign function & type indices in strict WebAssembly order:
    //   1) WASI imports (if used)
    //   2) Built-in runtime helpers: __zvelte_alloc, __zvelte_reset_heap, __zvelte_memcpy
    //   3) User exported functions
    let mut type_sigs: Vec<(Vec<WasmValType>, WasmValType)> = Vec::new();
    let mut imports: Vec<(&str, &str, u32)> = Vec::new();
    let mut next_fn_idx: u32 = 0;

    let wasi_fd_write = if uses_fd_write {
        let tid = type_sigs.len() as u32;
        type_sigs.push((
            vec![WasmValType::I32, WasmValType::I32, WasmValType::I32, WasmValType::I32],
            WasmValType::I32,
        ));
        imports.push(("wasi_snapshot_preview1", "fd_write", tid));
        let fid = next_fn_idx;
        next_fn_idx += 1;
        Some(fid)
    } else {
        None
    };

    let wasi_clock_time_get = if uses_clock {
        let tid = type_sigs.len() as u32;
        type_sigs.push((
            vec![WasmValType::I32, WasmValType::I64, WasmValType::I32],
            WasmValType::I32,
        ));
        imports.push(("wasi_snapshot_preview1", "clock_time_get", tid));
        let fid = next_fn_idx;
        next_fn_idx += 1;
        Some(fid)
    } else {
        None
    };

    let mut def_type_indices: Vec<u32> = Vec::new();

    // Runtime helper 0: __zvelte_alloc(i32) -> i32
    let alloc_tid = type_sigs.len() as u32;
    type_sigs.push((vec![WasmValType::I32], WasmValType::I32));
    def_type_indices.push(alloc_tid);
    let alloc_fn = next_fn_idx;
    next_fn_idx += 1;

    // Runtime helper 1: __zvelte_reset_heap() -> ()
    let reset_tid = type_sigs.len() as u32;
    type_sigs.push((vec![], WasmValType::Void));
    def_type_indices.push(reset_tid);
    let reset_heap_fn = next_fn_idx;
    next_fn_idx += 1;

    // Runtime helper 2: __zvelte_memcpy(i32, i32, i32) -> ()
    let memcpy_tid = type_sigs.len() as u32;
    type_sigs.push((
        vec![WasmValType::I32, WasmValType::I32, WasmValType::I32],
        WasmValType::Void,
    ));
    def_type_indices.push(memcpy_tid);
    let memcpy_fn = next_fn_idx;
    next_fn_idx += 1;

    let rt = RuntimeIndices {
        wasi_fd_write,
        wasi_clock_time_get,
        alloc_fn,
        reset_heap_fn,
        memcpy_fn,
    };

    // Register user function types & indices
    let user_fn_base = next_fn_idx;
    let mut fn_sigs: FastMap<String, (usize, Vec<WasmValType>, WasmValType)> = fast_map();
    for (idx, f) in parsed_fns.iter().enumerate() {
        let p_types: Vec<WasmValType> = f.wasm_params.iter().map(|(_, t)| *t).collect();
        let tid = type_sigs.len() as u32;
        type_sigs.push((p_types.clone(), f.ret_type));
        def_type_indices.push(tid);
        let fid = (user_fn_base + idx as u32) as usize;
        fn_sigs.insert(f.name.clone(), (fid, p_types, f.ret_type));
    }

    // Compile all user bodies first so DataPool knows final static data size & heap_base!
    let mut data_pool = DataPool::new();
    let mut user_bodies: Vec<Vec<u8>> = Vec::with_capacity(parsed_fns.len());
    for f in &parsed_fns {
        let mut fc = FnCompiler {
            toks: &f.body_tokens,
            pos: 0,
            locals: f.wasm_params.clone(),
            param_count: f.wasm_params.len(),
            str_params: &f.str_params,
            fn_sigs: &fn_sigs,
            rt: &rt,
            data_pool: &mut data_pool,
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
        user_bodies.push(body);
    }

    let heap_base = data_pool.heap_base();

    // Assemble spec-compliant WebAssembly 1.0 binary module
    let mut wasm = vec![0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00];

    // Section 1: Type section
    let mut type_sec = Vec::new();
    write_uleb128(&mut type_sec, type_sigs.len() as u64);
    for (params, ret) in &type_sigs {
        write_type_sig(&mut type_sec, params, *ret);
    }
    write_section(&mut wasm, 0x01, &type_sec);

    // Section 2: Import section (only if WASI imports were used)
    if !imports.is_empty() {
        let mut imp_sec = Vec::new();
        write_uleb128(&mut imp_sec, imports.len() as u64);
        for (module, name, tid) in &imports {
            write_uleb128(&mut imp_sec, module.len() as u64);
            imp_sec.extend_from_slice(module.as_bytes());
            write_uleb128(&mut imp_sec, name.len() as u64);
            imp_sec.extend_from_slice(name.as_bytes());
            imp_sec.push(0x00); // func import
            write_uleb128(&mut imp_sec, *tid as u64);
        }
        write_section(&mut wasm, 0x02, &imp_sec);
    }

    // Section 3: Function section
    let mut fn_sec = Vec::new();
    write_uleb128(&mut fn_sec, def_type_indices.len() as u64);
    for &tid in &def_type_indices {
        write_uleb128(&mut fn_sec, tid as u64);
    }
    write_section(&mut wasm, 0x03, &fn_sec);

    // Section 5: Memory section (1 page min = 64 KiB, 256 pages max = 16 MiB)
    let mut mem_sec = Vec::new();
    write_uleb128(&mut mem_sec, 1);
    mem_sec.push(0x01); // flags: has max
    write_uleb128(&mut mem_sec, 1);
    write_uleb128(&mut mem_sec, 256);
    write_section(&mut wasm, 0x05, &mem_sec);

    // Section 6: Global section (global 0 = mutable i32 __heap_ptr)
    let mut glob_sec = Vec::new();
    write_uleb128(&mut glob_sec, 1);
    glob_sec.push(0x7F); // i32
    glob_sec.push(0x01); // mutable
    glob_sec.push(0x41); // i32.const heap_base
    write_sleb128(&mut glob_sec, heap_base as i64);
    glob_sec.push(0x0B); // end init expr
    write_section(&mut wasm, 0x06, &glob_sec);

    // Section 7: Export section (memory + runtime helpers + user functions)
    let mut exp_sec = Vec::new();
    write_uleb128(&mut exp_sec, (4 + parsed_fns.len()) as u64);
    write_export(&mut exp_sec, "memory", 0x02, 0);
    write_export(&mut exp_sec, "__zvelte_alloc", 0x00, alloc_fn);
    write_export(&mut exp_sec, "__zvelte_reset_heap", 0x00, reset_heap_fn);
    write_export(&mut exp_sec, "__zvelte_memcpy", 0x00, memcpy_fn);
    for (idx, f) in parsed_fns.iter().enumerate() {
        write_export(&mut exp_sec, &f.name, 0x00, user_fn_base + idx as u32);
    }
    write_section(&mut wasm, 0x07, &exp_sec);

    // Section 10: Code section
    let mut code_sec = Vec::new();
    write_uleb128(&mut code_sec, (3 + user_bodies.len()) as u64);
    for rt_body in [
        build_alloc_body(),
        build_reset_heap_body(heap_base),
        build_memcpy_body(),
    ] {
        write_uleb128(&mut code_sec, rt_body.len() as u64);
        code_sec.extend_from_slice(&rt_body);
    }
    for body in &user_bodies {
        write_uleb128(&mut code_sec, body.len() as u64);
        code_sec.extend_from_slice(body);
    }
    write_section(&mut wasm, 0x0A, &code_sec);

    // Section 11: Data section (static UTF-8 string literals at offset 64)
    if !data_pool.bytes.is_empty() {
        let mut data_sec = Vec::new();
        write_uleb128(&mut data_sec, 1);
        data_sec.push(0x00); // active segment, memory 0
        data_sec.push(0x41); // i32.const DATA_BASE_OFFSET
        write_sleb128(&mut data_sec, DATA_BASE_OFFSET as i64);
        data_sec.push(0x0B); // end offset expr
        write_uleb128(&mut data_sec, data_pool.bytes.len() as u64);
        data_sec.extend_from_slice(&data_pool.bytes);
        write_section(&mut wasm, 0x0B, &data_sec);
    }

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

fn uses_builtin_wasm_dsl(code: &str) -> bool {
    code.contains("mem_alloc(")
        || code.contains("mem_load_")
        || code.contains("mem_store_")
        || code.contains("mem_copy")
        || code.contains("str_pack(")
        || code.contains("str_lit_")
        || code.contains("wasi_log")
        || code.contains("wasi_clock_ms")
        || code.contains(": Json")
        || code.contains("-> Json")
        || code.contains(".byte_at(")
}

/// Compiles `<script lang="rust" context="wasm">` using `rustc --target wasm32-unknown-unknown` if installed
/// (for standalone `#![no_std]` Rust modules), or Zvelte's zero-dependency built-in `.wasm` compiler with
/// shared linear memory, string/JSON marshaling, and WASI Preview 1 support.
pub fn compile_wasm_module(code: &str, out_dir: Option<&Path>) -> Result<WasmCompileOutput, String> {
    let mut exported = parse_exported_functions(code);
    if exported.is_empty() {
        if let Ok(parsed) = parse_wasm_functions(code) {
            exported = parsed
                .into_iter()
                .map(|f| NativeFunction {
                    name: f.name,
                    params: f
                        .abi_params
                        .into_iter()
                        .map(|(n, _, raw_ty)| super::native_compiler::NativeParam {
                            name: n,
                            type_name: raw_ty,
                        })
                        .collect(),
                    return_type: f.ret_rust_str,
                })
                .collect();
        }
    }

    if !uses_builtin_wasm_dsl(code) {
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

pub fn generate_wasm_js_bridge(
    funcs: &[NativeFunction],
    wasm_bytes: &[u8],
    wasm_url: &str,
) -> String {
    let b64 = base64_encode(wasm_bytes);
    let mut out = format!(
        r#"  // Zvelte v0.4.0 WebAssembly (wasm32) Runtime + Linear Memory String/JSON + WASI Shim
  const __wasm_b64 = "{}";
  let __wasm_exports = null;
  const __wasm_enc = typeof TextEncoder !== "undefined" ? new TextEncoder() : null;
  const __wasm_dec = typeof TextDecoder !== "undefined" ? new TextDecoder("utf-8") : null;
  const __zvelte_wasi_stdout = [];
  window.__zvelte_wasi_stdout = __zvelte_wasi_stdout;
  function __wasm_mem_u8() {{
    return (__wasm_exports && __wasm_exports.memory) ? new Uint8Array(__wasm_exports.memory.buffer) : null;
  }}
  function __wasm_mem_dv() {{
    return (__wasm_exports && __wasm_exports.memory) ? new DataView(__wasm_exports.memory.buffer) : null;
  }}
  function __wasm_write_str(str) {{
    const s = str == null ? "" : String(str);
    const bytes = __wasm_enc ? __wasm_enc.encode(s) : new Uint8Array(Array.from(s, function(c) {{ return c.charCodeAt(0) & 255; }}));
    if (!__wasm_exports || typeof __wasm_exports.__zvelte_alloc !== "function") return [0, 0];
    const ptr = __wasm_exports.__zvelte_alloc(bytes.length);
    const mem = __wasm_mem_u8();
    if (mem && bytes.length > 0) mem.set(bytes, ptr);
    return [ptr, bytes.length];
  }}
  function __wasm_read_str(ptr, len) {{
    const mem = __wasm_mem_u8();
    if (!mem || len <= 0) return "";
    const slice = mem.subarray(ptr >>> 0, (ptr >>> 0) + (len >>> 0));
    if (__wasm_dec) return __wasm_dec.decode(slice);
    let r = "";
    for (let i = 0; i < slice.length; i++) r += String.fromCharCode(slice[i]);
    return r;
  }}
  function __wasm_unpack_str(packed) {{
    const bi = typeof packed === "bigint" ? packed : BigInt(packed || 0);
    const ptr = Number((bi >> 32n) & 0xffffffffn);
    const len = Number(bi & 0xffffffffn);
    return __wasm_read_str(ptr, len);
  }}
  function __wasm_write_json(val) {{
    return __wasm_write_str(typeof val === "string" ? val : JSON.stringify(val == null ? null : val));
  }}
  function __wasm_unpack_json(packed) {{
    const txt = __wasm_unpack_str(packed);
    if (!txt) return null;
    try {{ return JSON.parse(txt); }} catch (_) {{ return txt; }}
  }}
  const __wasm_imports = {{
    wasi_snapshot_preview1: {{
      fd_write: function(fd, iovs, iovs_len, nwritten) {{
        const dv = __wasm_mem_dv();
        const mem = __wasm_mem_u8();
        if (!dv || !mem) return 0;
        let total = 0;
        let text = "";
        for (let i = 0; i < iovs_len; i++) {{
          const base = (iovs >>> 0) + i * 8;
          const p = dv.getUint32(base, true);
          const l = dv.getUint32(base + 4, true);
          text += __wasm_read_str(p, l);
          total += l;
        }}
        dv.setUint32(nwritten >>> 0, total, true);
        if (text) {{
          __zvelte_wasi_stdout.push(text);
          if (fd === 2 && typeof console !== "undefined") console.error("[WASI stderr]", text);
          else if (typeof console !== "undefined") console.log("[WASI stdout]", text);
        }}
        return 0;
      }},
      clock_time_get: function(_id, _prec, out_ptr) {{
        const dv = __wasm_mem_dv();
        if (dv && typeof dv.setBigUint64 === "function") {{
          dv.setBigUint64(out_ptr >>> 0, BigInt(Date.now()) * 1000000n, true);
        }}
        return 0;
      }},
      random_get: function(buf, buf_len) {{
        const mem = __wasm_mem_u8();
        if (!mem) return 0;
        const view = mem.subarray(buf >>> 0, (buf >>> 0) + (buf_len >>> 0));
        if (typeof crypto !== "undefined" && typeof crypto.getRandomValues === "function") crypto.getRandomValues(view);
        else for (let i = 0; i < view.length; i++) view[i] = (Math.random() * 256) | 0;
        return 0;
      }},
      proc_exit: function(code) {{ throw new Error("WASI proc_exit(" + code + ")"); }},
      environ_sizes_get: function(c, s) {{ const dv = __wasm_mem_dv(); if (dv) {{ dv.setUint32(c >>> 0, 0, true); dv.setUint32(s >>> 0, 0, true); }} return 0; }},
      environ_get: function() {{ return 0; }},
      args_sizes_get: function(c, s) {{ const dv = __wasm_mem_dv(); if (dv) {{ dv.setUint32(c >>> 0, 0, true); dv.setUint32(s >>> 0, 0, true); }} return 0; }},
      args_get: function() {{ return 0; }}
    }}
  }};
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
      __wasm_exports = new WebAssembly.Instance(mod, __wasm_imports).exports;
    }} catch (_) {{
      const prom = (typeof fetch === "function" && typeof WebAssembly.instantiateStreaming === "function")
        ? WebAssembly.instantiateStreaming(fetch("{}"), __wasm_imports).catch(function() {{ return WebAssembly.instantiate(bytes, __wasm_imports); }})
        : WebAssembly.instantiate(bytes, __wasm_imports);
      prom.then(function(res) {{
        __wasm_exports = (res.instance ? res.instance : res).exports;
        if (typeof update === "function") update();
      }}).catch(function(err) {{ console.error("[Zvelte WASM Error]", err); }});
    }}
  }})();
  window.__zvelte_wasm = function() {{ return __wasm_exports; }};
  window.__zvelte_wasm_memory = function() {{ return __wasm_exports ? __wasm_exports.memory : null; }};
  window.__zvelte_wasm_write_str = __wasm_write_str;
  window.__zvelte_wasm_read_str = __wasm_read_str;
  window.__zvelte_wasm_unpack_str = __wasm_unpack_str;
"#,
        b64, wasm_url
    );

    for f in funcs {
        let param_abikinds: Vec<WasmAbiKind> = f
            .params
            .iter()
            .map(|p| WasmAbiKind::from_rust_str(&p.type_name))
            .collect();
        let ret_abi = WasmAbiKind::from_rust_str(&f.return_type);
        let needs_marshal = param_abikinds
            .iter()
            .any(|k| matches!(k, WasmAbiKind::Str | WasmAbiKind::Json))
            || matches!(ret_abi, WasmAbiKind::Str | WasmAbiKind::Json);

        if !needs_marshal {
            let _ = write!(
                out,
                r#"  function {0}(...args) {{
    if (__wasm_exports && typeof __wasm_exports.{0} === "function") {{
      return __wasm_exports.{0}(...args);
    }}
    return 0;
  }}
  window.{0} = {0};
"#,
                f.name
            );
        } else {
            let fallback_ret = match ret_abi {
                WasmAbiKind::Str => "\"\"",
                WasmAbiKind::Json => "null",
                WasmAbiKind::Scalar(_) => "0",
            };
            let _ = writeln!(out, "  function {}(...args) {{", f.name);
            let _ = writeln!(
                out,
                "    if (!__wasm_exports || typeof __wasm_exports.{} !== \"function\") return {};",
                f.name, fallback_ret
            );
            out.push_str("    const __wargs = [];\n");
            for (idx, kind) in param_abikinds.iter().enumerate() {
                match kind {
                    WasmAbiKind::Str => {
                        let _ = writeln!(
                            out,
                            "    const __s{0} = __wasm_write_str(args[{0}]); __wargs.push(__s{0}[0], __s{0}[1]);",
                            idx
                        );
                    }
                    WasmAbiKind::Json => {
                        let _ = writeln!(
                            out,
                            "    const __j{0} = __wasm_write_json(args[{0}]); __wargs.push(__j{0}[0], __j{0}[1]);",
                            idx
                        );
                    }
                    WasmAbiKind::Scalar(_) => {
                        let _ = writeln!(out, "    __wargs.push(args[{}]);", idx);
                    }
                }
            }
            let _ = writeln!(
                out,
                "    const __wres = __wasm_exports.{}(...__wargs);",
                f.name
            );
            match ret_abi {
                WasmAbiKind::Str => out.push_str("    return __wasm_unpack_str(__wres);\n"),
                WasmAbiKind::Json => out.push_str("    return __wasm_unpack_json(__wres);\n"),
                WasmAbiKind::Scalar(_) => out.push_str("    return __wres;\n"),
            }
            out.push_str("  }\n");
            let _ = writeln!(out, "  window.{0} = {0};", f.name);
        }
    }

    out
}
