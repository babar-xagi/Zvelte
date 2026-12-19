const std = @import("std");
const Io = std.Io;
const native_mod = @import("native_compiler.zig");

var env_hints_set: bool = false;
var env_home: ?[]const u8 = null;
var env_rustup_home: ?[]const u8 = null;
var env_path: ?[]const u8 = null;

pub fn setEnvHints(home: ?[]const u8, rustup_home: ?[]const u8, path: ?[]const u8) void {
    env_home = home;
    env_rustup_home = rustup_home;
    env_path = path;
    env_hints_set = true;
}

fn dirExists(io: Io, p: []const u8) bool {
    var d = Io.Dir.cwd().openDir(io, p, .{}) catch return false;
    d.close(io);
    return true;
}

fn hasToolchainWasm32(alloc: std.mem.Allocator, io: Io, toolchains_dir: []const u8) bool {
    var tc_dir = Io.Dir.cwd().openDir(io, toolchains_dir, .{ .iterate = true }) catch return false;
    defer tc_dir.close(io);
    var it = tc_dir.iterate();
    while (it.next(io) catch null) |entry| {
        if (entry.kind != .directory and entry.kind != .sym_link) continue;
        const sub = Io.Dir.path.join(alloc, &.{ entry.name, "lib", "rustlib", "wasm32-unknown-unknown", "lib" }) catch continue;
        tc_dir.access(io, sub, .{}) catch continue;
        return true;
    }
    return false;
}

fn hasWasm32TargetSysroot(alloc: std.mem.Allocator, io: Io, rustc_cmd: []const u8) bool {
    if (!env_hints_set) return true;
    if (dirExists(io, "/usr/lib/rustlib/wasm32-unknown-unknown/lib")) return true;
    if (dirExists(io, "/usr/local/lib/rustlib/wasm32-unknown-unknown/lib")) return true;
    if (dirExists(io, "/lib/rustlib/wasm32-unknown-unknown/lib")) return true;

    if (Io.Dir.path.dirname(rustc_cmd)) |bin_dir| {
        if (Io.Dir.path.dirname(bin_dir)) |prefix_dir| {
            const p = Io.Dir.path.join(alloc, &.{ prefix_dir, "lib", "rustlib", "wasm32-unknown-unknown", "lib" }) catch "";
            if (p.len > 0 and dirExists(io, p)) return true;
        }
    }

    if (env_rustup_home) |rh| {
        const tc = Io.Dir.path.join(alloc, &.{ rh, "toolchains" }) catch "";
        if (tc.len > 0 and hasToolchainWasm32(alloc, io, tc)) return true;
    } else if (env_home) |home| {
        const tc = Io.Dir.path.join(alloc, &.{ home, ".rustup", "toolchains" }) catch "";
        if (tc.len > 0 and hasToolchainWasm32(alloc, io, tc)) return true;
    }

    if (std.mem.endsWith(u8, rustc_cmd, "/.cargo/bin/rustc")) {
        const base = rustc_cmd[0 .. rustc_cmd.len - "/.cargo/bin/rustc".len];
        const tc = Io.Dir.path.join(alloc, &.{ base, ".rustup", "toolchains" }) catch "";
        if (tc.len > 0 and hasToolchainWasm32(alloc, io, tc)) return true;
    }

    if (std.mem.eql(u8, rustc_cmd, "rustc")) if (env_path) |path_str| {
        var it = std.mem.splitScalar(u8, path_str, ':');
        while (it.next()) |dir| {
            if (dir.len == 0 or std.mem.startsWith(u8, dir, "/mnt/")) continue;
            if (std.mem.endsWith(u8, dir, "/.cargo/bin")) continue;
            if (std.mem.eql(u8, dir, "/usr/bin") or std.mem.eql(u8, dir, "/usr/local/bin")) continue;
            const rc = Io.Dir.path.join(alloc, &.{ dir, "rustc" }) catch continue;
            Io.Dir.cwd().access(io, rc, .{}) catch continue;
            return true;
        }
    };

    return false;
}

pub const WasmValType = enum {
    i32,
    i64,
    f32,
    f64,
    void_ty,

    const map = std.StaticStringMap(WasmValType).initComptime(.{
        .{ "i32", .i32 },
        .{ "u32", .i32 },
        .{ "isize", .i32 },
        .{ "usize", .i32 },
        .{ "bool", .i32 },
        .{ "i64", .i64 },
        .{ "u64", .i64 },
        .{ "f32", .f32 },
        .{ "f64", .f64 },
        .{ "", .void_ty },
        .{ "()", .void_ty },
        .{ "void", .void_ty },
    });

    pub fn fromRustStr(s: []const u8) WasmValType {
        return map.get(std.mem.trim(u8, s, " \t\r\n")) orelse .i32;
    }

    pub fn encoding(self: WasmValType) u8 {
        return switch (self) {
            .i32 => 0x7F,
            .i64 => 0x7E,
            .f32 => 0x7D,
            .f64 => 0x7C,
            .void_ty => 0x40,
        };
    }

    pub fn rustName(self: WasmValType) []const u8 {
        return switch (self) {
            .i32 => "i32",
            .i64 => "i64",
            .f32 => "f32",
            .f64 => "f64",
            .void_ty => "void",
        };
    }
};

pub const WasmCompileOutput = struct {
    wasm_bytes: []const u8,
    exported_functions: []const native_mod.NativeFunction,
    used_builtin: bool,
};

const Tok = union(enum) {
    ident: []const u8,
    int: i64,
    float: f64,
    sym: []const u8,
};

fn eq(a: []const u8, b: []const u8) bool {
    return std.mem.eql(u8, a, b);
}
fn abi(ty: []const u8) enum { scalar, str, json } {
    const t = std.mem.trimStart(u8, ty, " &");
    if (eq(t, "String") or eq(t, "str") or eq(t, "Str")) return .str;
    if (eq(t, "Json") or eq(t, "JSON")) return .json;
    return .scalar;
}
const ParamPair = struct { slice: bool = false, name: []const u8, ty: WasmValType };

const ParsedWasmFn = struct {
    name: []const u8,
    params: []const ParamPair,
    ret_type: WasmValType,
    body_tokens: []const Tok,
};

const two_char_ops = std.StaticStringMap(void).initComptime(.{
    .{ "==", {} }, .{ "!=", {} }, .{ "<=", {} }, .{ ">=", {} },
    .{ "&&", {} }, .{ "||", {} }, .{ "<<", {} }, .{ ">>", {} },
    .{ "->", {} }, .{ "+=", {} }, .{ "-=", {} }, .{ "*=", {} },
    .{ "/=", {} },
});

fn isWs(b: u8) bool {
    return b == ' ' or b == '\t' or b == '\n' or b == '\r';
}

fn lexRustTokens(alloc: std.mem.Allocator, src: []const u8) ![]const Tok {
    var out: std.ArrayList(Tok) = .empty;
    var i: usize = 0;

    while (i < src.len) {
        const c = src[i];
        if (c == 'b' and i + 3 < src.len and src[i + 1] == '\'') {
            i += 2;
            var b = src[i];
            i += 1;
            if (b == '\\' and i < src.len) {
                b = switch (src[i]) {
                    't' => '\t',
                    'n' => '\n',
                    'r' => '\r',
                    '0' => 0,
                    else => src[i],
                };
                i += 1;
            }
            if (i >= src.len or src[i] != '\'') return error.InvalidWasmSyntax;
            i += 1;
            try out.append(alloc, .{ .int = b });
            continue;
        }
        if (isWs(c)) {
            i += 1;
            continue;
        }
        if (c == '/' and i + 1 < src.len and src[i + 1] == '/') {
            while (i < src.len and src[i] != '\n') i += 1;
            continue;
        }
        if (c == '/' and i + 1 < src.len and src[i + 1] == '*') {
            i += 2;
            while (i + 1 < src.len and !(src[i] == '*' and src[i + 1] == '/')) i += 1;
            i = @min(i + 2, src.len);
            continue;
        }
        if (c == '#' and i + 1 < src.len and src[i + 1] == '[') {
            while (i < src.len and src[i] != ']') i += 1;
            if (i < src.len) i += 1;
            continue;
        }
        if (c == '"') {
            const start = i;
            i += 1;
            while (i < src.len) {
                if (src[i] == '\\' and i + 1 < src.len) {
                    i += 2;
                    continue;
                }
                if (src[i] == '"') {
                    i += 1;
                    break;
                }
                i += 1;
            }
            try out.append(alloc, .{ .sym = src[start..i] });
            continue;
        }
        if (std.ascii.isDigit(c)) {
            const start = i;
            var is_float = false;
            var stripped: std.ArrayList(u8) = .empty;
            while (i < src.len and (std.ascii.isAlphanumeric(src[i]) or src[i] == '.' or src[i] == '_')) {
                if (src[i] == '.') is_float = true;
                if (src[i] != '_') try stripped.append(alloc, src[i]);
                i += 1;
            }
            _ = start;
            var clean = stripped.items;
            inline for (.{ "i32", "i64", "u32", "f32", "f64" }) |sfx| {
                if (std.mem.endsWith(u8, clean, sfx)) {
                    clean = clean[0 .. clean.len - sfx.len];
                }
            }
            if (is_float) {
                if (std.fmt.parseFloat(f64, clean)) |v| try out.append(alloc, .{ .float = v }) else |_| {}
            } else {
                if (std.fmt.parseInt(i64, clean, 10)) |v| try out.append(alloc, .{ .int = v }) else |_| {}
            }
            continue;
        }
        if (std.ascii.isAlphabetic(c) or c == '_') {
            const start = i;
            while (i < src.len and (std.ascii.isAlphanumeric(src[i]) or src[i] == '_')) i += 1;
            try out.append(alloc, .{ .ident = src[start..i] });
            continue;
        }
        if (i + 1 < src.len and two_char_ops.has(src[i .. i + 2])) {
            try out.append(alloc, .{ .sym = src[i .. i + 2] });
            i += 2;
            continue;
        }
        try out.append(alloc, .{ .sym = src[i .. i + 1] });
        i += 1;
    }
    return out.items;
}

fn parseWasmFunctions(alloc: std.mem.Allocator, code: []const u8) ![]const ParsedWasmFn {
    const toks = try lexRustTokens(alloc, code);
    var fns: std.ArrayList(ParsedWasmFn) = .empty;
    var i: usize = 0;

    while (i < toks.len) {
        if (toks[i] == .ident and std.mem.eql(u8, toks[i].ident, "fn")) {
            i += 1;
            if (i >= toks.len or toks[i] != .ident) continue;
            const name = toks[i].ident;
            i += 1;
            if (i >= toks.len or toks[i] != .sym or !std.mem.eql(u8, toks[i].sym, "(")) continue;
            i += 1;

            var params: std.ArrayList(ParamPair) = .empty;
            while (i < toks.len and !(toks[i] == .sym and std.mem.eql(u8, toks[i].sym, ")"))) {
                if (toks[i] == .sym and std.mem.eql(u8, toks[i].sym, ",")) {
                    i += 1;
                    continue;
                }
                if (toks[i] != .ident) {
                    i += 1;
                    continue;
                }
                const p_name = toks[i].ident;
                i += 1;
                if (i < toks.len and toks[i] == .sym and std.mem.eql(u8, toks[i].sym, ":")) i += 1;
                var p_ty: WasmValType = .i32;
                if (i < toks.len and toks[i] == .sym and eq(toks[i].sym, "&")) i += 1;
                if (i < toks.len and toks[i] == .ident and abi(toks[i].ident) != .scalar) {
                    try params.append(alloc, .{ .name = p_name, .ty = .i32, .slice = true });
                    try params.append(alloc, .{ .name = try std.mem.concat(alloc, u8, &.{ p_name, "_len" }), .ty = .i32 });
                    i += 1;
                    continue;
                }
                if (i < toks.len and toks[i] == .ident) {
                    p_ty = WasmValType.fromRustStr(toks[i].ident);
                    i += 1;
                }
                try params.append(alloc, .{ .name = p_name, .ty = p_ty });
            }
            if (i < toks.len and toks[i] == .sym and std.mem.eql(u8, toks[i].sym, ")")) i += 1;

            var ret_type: WasmValType = .void_ty;
            if (i < toks.len and toks[i] == .sym and std.mem.eql(u8, toks[i].sym, "->")) {
                i += 1;
                if (i < toks.len and toks[i] == .ident) {
                    ret_type = if (abi(toks[i].ident) != .scalar) .i64 else WasmValType.fromRustStr(toks[i].ident);
                    i += 1;
                } else if (i < toks.len and toks[i] == .sym and std.mem.eql(u8, toks[i].sym, "(")) {
                    i += 1;
                    if (i < toks.len and toks[i] == .sym and std.mem.eql(u8, toks[i].sym, ")")) i += 1;
                }
            }
            if (i >= toks.len or toks[i] != .sym or !std.mem.eql(u8, toks[i].sym, "{")) continue;
            i += 1;
            const body_start = i;
            var depth: usize = 1;
            while (i < toks.len and depth > 0) {
                if (toks[i] == .sym) {
                    if (std.mem.eql(u8, toks[i].sym, "{")) depth += 1 else if (std.mem.eql(u8, toks[i].sym, "}")) {
                        depth -= 1;
                        if (depth == 0) break;
                    }
                }
                i += 1;
            }
            const body_tokens = toks[body_start..i];
            if (i < toks.len) i += 1;
            try fns.append(alloc, .{
                .name = name,
                .params = params.items,
                .ret_type = ret_type,
                .body_tokens = body_tokens,
            });
        } else {
            i += 1;
        }
    }

    if (fns.items.len == 0) return error.NoWasmFunctionsFound;
    return fns.items;
}

const FnSig = struct {
    idx: usize,
    param_types: []const WasmValType,
    ret_type: WasmValType,
};

fn promoteType(a: WasmValType, b: WasmValType) WasmValType {
    if (a == .f64 or b == .f64) return .f64;
    if (a == .f32 or b == .f32) return .f32;
    if (a == .i64 or b == .i64) return .i64;
    return .i32;
}

fn blockEndsWithValue(toks: []const Tok, start_pos: usize) bool {
    var pos = start_pos;
    var depth: usize = 1;
    var last_sig: ?Tok = null;
    while (pos < toks.len and depth > 0) : (pos += 1) {
        if (toks[pos] == .sym) {
            if (std.mem.eql(u8, toks[pos].sym, "{")) {
                depth += 1;
            } else if (std.mem.eql(u8, toks[pos].sym, "}")) {
                depth -= 1;
                if (depth == 0) {
                    pos += 1;
                    break;
                }
            }
        }
        last_sig = toks[pos];
    }
    const has_else = pos < toks.len and toks[pos] == .ident and std.mem.eql(u8, toks[pos].ident, "else");
    if (!has_else) return false;
    const last = last_sig orelse return false;
    return !(last == .sym and std.mem.eql(u8, last.sym, ";"));
}

fn writeUleb128(alloc: std.mem.Allocator, out: *std.ArrayList(u8), val_in: u64) !void {
    var val = val_in;
    while (true) {
        var byte: u8 = @intCast(val & 0x7F);
        val >>= 7;
        if (val != 0) byte |= 0x80;
        try out.append(alloc, byte);
        if (val == 0) break;
    }
}

fn writeSleb128(alloc: std.mem.Allocator, out: *std.ArrayList(u8), val_in: i64) !void {
    var val = val_in;
    while (true) {
        var byte: u8 = @intCast(val & 0x7F);
        val >>= 7;
        const done = (val == 0 and (byte & 0x40) == 0) or (val == -1 and (byte & 0x40) != 0);
        if (!done) byte |= 0x80;
        try out.append(alloc, byte);
        if (done) break;
    }
}

const FnCompiler = struct {
    alloc: std.mem.Allocator,
    toks: []const Tok,
    pos: usize = 0,
    locals: std.ArrayList(ParamPair),
    param_count: usize,
    fn_sigs: *const std.StringHashMap(FnSig),
    ret_type: WasmValType,
    code: std.ArrayList(u8) = .empty,

    data: *std.ArrayList(u8),
    imports: u8,
    clock_index: u8,
    fn emit(self: *FnCompiler, bytes: []const u8) !void {
        try self.code.appendSlice(self.alloc, bytes);
    }
    fn get(self: *FnCompiler, idx: usize) !void {
        try self.emit("\x20");
        try writeUleb128(self.alloc, &self.code, idx);
    }
    fn literal(self: *FnCompiler) WasmCompileError!struct { ptr: usize, len: usize } {
        const tok = self.peek() orelse return error.InvalidWasmSyntax;
        if (tok != .sym or tok.sym[0] != '"') return error.InvalidWasmSyntax;
        self.pos += 1;
        const text = std.json.parseFromSliceLeaky([]const u8, self.alloc, tok.sym, .{}) catch return error.InvalidWasmSyntax;
        const ptr = self.data.items.len + 64;
        try self.data.appendSlice(self.alloc, text);
        return .{ .ptr = ptr, .len = text.len };
    }
    fn constant(self: *FnCompiler, n: usize) !void {
        try self.emit("\x41");
        try writeSleb128(self.alloc, &self.code, @intCast(n));
    }
    fn arg(self: *FnCompiler, ty: WasmValType) WasmCompileError!void {
        try self.emitCoerce(try self.compileExpr(), ty);
    }
    fn expect(self: *FnCompiler, sym: []const u8) WasmCompileError!void {
        if (!self.eatSym(sym)) return error.InvalidWasmSyntax;
    }
    fn builtinCall(self: *FnCompiler, id: []const u8) WasmCompileError!?WasmValType {
        const Op = struct { name: []const u8, count: usize, bytes: []const u8, result: WasmValType };
        const ops = [_]Op{
            .{ .name = "mem_size", .count = 0, .bytes = "\x3f\x00", .result = .i32 },
            .{ .name = "mem_grow", .count = 1, .bytes = "\x40\x00", .result = .i32 },
            .{ .name = "mem_load_u8", .count = 1, .bytes = "\x2d\x00\x00", .result = .i32 },
            .{ .name = "mem_load_i32", .count = 1, .bytes = "\x28\x02\x00", .result = .i32 },
            .{ .name = "mem_load_f64", .count = 1, .bytes = "\x2b\x03\x00", .result = .f64 },
            .{ .name = "mem_store_u8", .count = 2, .bytes = "\x3a\x00\x00", .result = .void_ty },
            .{ .name = "mem_store_i32", .count = 2, .bytes = "\x36\x02\x00", .result = .void_ty },
            .{ .name = "mem_store_f64", .count = 2, .bytes = "\x39\x03\x00", .result = .void_ty },
            .{ .name = "str_ptr", .count = 1, .bytes = "\x42\x20\x88\xa7", .result = .i32 },
            .{ .name = "str_len", .count = 1, .bytes = "\xa7", .result = .i32 },
        };
        for (ops) |op| if (eq(op.name, id)) {
            for (0..op.count) |i| {
                if (i != 0) try self.expect(",");
                try self.arg(if (i == 1 and eq(id, "mem_store_f64")) .f64 else if (id[0] == 's') .i64 else .i32);
            }
            try self.expect(")");
            try self.emit(op.bytes);
            return op.result;
        };
        var ty: WasmValType = .void_ty;
        if (eq(id, "mem_alloc")) {
            try self.arg(.i32);
            try self.emit(&.{ 0x10, self.imports });
            ty = .i32;
        } else if (eq(id, "mem_reset_heap")) {
            try self.emit(&.{ 0x10, self.imports + 1 });
        } else if (eq(id, "mem_copy") or eq(id, "mem_copy_str")) {
            try self.arg(.i32);
            try self.expect(",");
            if (eq(id, "mem_copy")) {
                try self.arg(.i32);
                try self.expect(",");
                try self.arg(.i32);
            } else {
                const lit = try self.literal();
                try self.constant(lit.ptr);
                try self.constant(lit.len);
            }
            try self.emit(&.{ 0x10, self.imports + 2 });
        } else if (eq(id, "str_pack")) {
            try self.arg(.i32);
            try self.emit("\xad\x42\x20\x86");
            try self.expect(",");
            try self.arg(.i32);
            try self.emit("\xad\x84");
            ty = .i64;
        } else if (eq(id, "str_lit_ptr") or eq(id, "str_lit_len")) {
            const lit = try self.literal();
            try self.constant(if (eq(id, "str_lit_ptr")) lit.ptr else lit.len);
            ty = .i32;
        } else if (eq(id, "wasi_log") or eq(id, "wasi_log_str")) {
            const lit = if (eq(id, "wasi_log_str")) try self.literal() else null;
            try self.constant(0);
            if (lit) |l| try self.constant(l.ptr) else try self.arg(.i32);
            try self.emit("\x36\x02\x00\x41\x04");
            if (lit) |l| try self.constant(l.len) else {
                try self.expect(",");
                try self.arg(.i32);
            }
            try self.emit("\x36\x02\x00\x41\x01\x41\x00\x41\x01\x41\x08\x10\x00\x1a");
        } else if (eq(id, "wasi_clock_ms")) {
            try self.emit("\x41\x00\x42");
            try writeSleb128(self.alloc, &self.code, 1_000_000);
            try self.emit(&.{ 0x41, 16, 0x10, self.clock_index, 0x1a, 0x41, 16, 0x29, 3, 0, 0x42 });
            try writeSleb128(self.alloc, &self.code, 1_000_000);
            try self.emit("\x80");
            ty = .i64;
        } else return null;
        try self.expect(")");
        return ty;
    }
    fn peek(self: *const FnCompiler) ?Tok {
        if (self.pos < self.toks.len) return self.toks[self.pos];
        return null;
    }

    fn isSym(self: *const FnCompiler, sym: []const u8) bool {
        const t = self.peek() orelse return false;
        return t == .sym and std.mem.eql(u8, t.sym, sym);
    }

    fn isIdent(self: *const FnCompiler, kw: []const u8) bool {
        const t = self.peek() orelse return false;
        return t == .ident and std.mem.eql(u8, t.ident, kw);
    }

    fn eatSym(self: *FnCompiler, sym: []const u8) bool {
        if (self.isSym(sym)) {
            self.pos += 1;
            return true;
        }
        return false;
    }

    fn lookupLocal(self: *const FnCompiler, name: []const u8) ?struct { idx: u32, ty: WasmValType } {
        var i = self.locals.items.len;
        while (i > 0) {
            i -= 1;
            if (std.mem.eql(u8, self.locals.items[i].name, name)) {
                return .{ .idx = @intCast(i), .ty = self.locals.items[i].ty };
            }
        }
        return null;
    }

    fn allocLocal(self: *FnCompiler, name: []const u8, ty: WasmValType) !u32 {
        const idx: u32 = @intCast(self.locals.items.len);
        try self.locals.append(self.alloc, .{ .name = name, .ty = ty });
        return idx;
    }

    fn emitCoerce(self: *FnCompiler, from: WasmValType, to: WasmValType) !void {
        if (from == to or to == .void_ty) return;
        const op: ?u8 = switch (from) {
            .i32 => switch (to) {
                .i64 => 0xAC,
                .f64 => 0xB7,
                .f32 => 0xB2,
                else => null,
            },
            .i64 => switch (to) {
                .i32 => 0xA7,
                else => null,
            },
            .f32 => switch (to) {
                .f64 => 0xBB,
                else => null,
            },
            .f64 => switch (to) {
                .i32 => 0xAA,
                .f32 => 0xB6,
                else => null,
            },
            .void_ty => null,
        };
        if (op) |b| try self.code.append(self.alloc, b);
    }

    fn coercePair(self: *FnCompiler, lhs: WasmValType, after_lhs: usize, rhs: WasmValType) !WasmValType {
        const common = promoteType(lhs, rhs);
        if (rhs != common) try self.emitCoerce(rhs, common);
        if (lhs != common) {
            const tail = try self.alloc.dupe(u8, self.code.items[after_lhs..]);
            self.code.shrinkRetainingCapacity(after_lhs);
            try self.emitCoerce(lhs, common);
            try self.code.appendSlice(self.alloc, tail);
        }
        return common;
    }

    const WasmCompileError = error{
        InvalidWasmSyntax,
        UnknownFunction,
        UnknownVariable,
        UnsupportedOp,
        OutOfMemory,
    };

    fn compileBlock(self: *FnCompiler, expect_value: ?WasmValType) WasmCompileError!WasmValType {
        var produced: WasmValType = .void_ty;
        while (self.pos < self.toks.len) {
            if (self.isSym("}")) break;
            if (self.eatSym(";")) continue;

            if (self.isIdent("let")) {
                self.pos += 1;
                if (self.isIdent("mut")) self.pos += 1;
                const name_tok = self.peek() orelse return error.InvalidWasmSyntax;
                if (name_tok != .ident) return error.InvalidWasmSyntax;
                const name = name_tok.ident;
                self.pos += 1;

                var explicit_ty: ?WasmValType = null;
                if (self.eatSym(":")) {
                    if (self.peek()) |tt| {
                        if (tt == .ident) {
                            explicit_ty = WasmValType.fromRustStr(tt.ident);
                            self.pos += 1;
                        }
                    }
                }
                if (!self.eatSym("=")) return error.InvalidWasmSyntax;
                const expr_ty = try self.compileExpr();
                const local_ty = explicit_ty orelse expr_ty;
                try self.emitCoerce(expr_ty, local_ty);
                const lidx = try self.allocLocal(name, local_ty);
                try self.code.append(self.alloc, 0x21); // local.set
                try writeUleb128(self.alloc, &self.code, lidx);
                _ = self.eatSym(";");
                produced = .void_ty;
                continue;
            }

            if (self.isIdent("return")) {
                self.pos += 1;
                if (self.ret_type != .void_ty and !self.isSym(";")) {
                    const ety = try self.compileExpr();
                    try self.emitCoerce(ety, self.ret_type);
                }
                try self.code.append(self.alloc, 0x0F); // return
                _ = self.eatSym(";");
                produced = self.ret_type;
                continue;
            }

            if (self.isIdent("while")) {
                self.pos += 1;
                try self.code.appendSlice(self.alloc, &.{ 0x02, 0x40, 0x03, 0x40 });
                const cty = try self.compileExpr();
                try self.emitCoerce(cty, .i32);
                try self.code.appendSlice(self.alloc, &.{ 0x45, 0x0D, 0x01 });
                if (!self.eatSym("{")) return error.InvalidWasmSyntax;
                _ = try self.compileBlock(null);
                if (!self.eatSym("}")) return error.InvalidWasmSyntax;
                try self.code.appendSlice(self.alloc, &.{ 0x0C, 0x00, 0x0B, 0x0B });
                produced = .void_ty;
                continue;
            }

            if (self.pos + 1 < self.toks.len and self.toks[self.pos] == .ident and self.toks[self.pos + 1] == .sym) {
                const name = self.toks[self.pos].ident;
                const op = self.toks[self.pos + 1].sym;
                if (std.mem.eql(u8, op, "=") or std.mem.eql(u8, op, "+=") or
                    std.mem.eql(u8, op, "-=") or std.mem.eql(u8, op, "*="))
                {
                    const loc = self.lookupLocal(name) orelse return error.UnknownVariable;
                    self.pos += 2;
                    if (!std.mem.eql(u8, op, "=")) {
                        try self.code.append(self.alloc, 0x20);
                        try writeUleb128(self.alloc, &self.code, loc.idx);
                    }
                    const rhs_ty = try self.compileExpr();
                    try self.emitCoerce(rhs_ty, loc.ty);
                    if (std.mem.eql(u8, op, "+=")) try self.emitBinop("+", loc.ty) else if (std.mem.eql(u8, op, "-=")) try self.emitBinop("-", loc.ty) else if (std.mem.eql(u8, op, "*=")) try self.emitBinop("*", loc.ty);
                    try self.code.append(self.alloc, 0x21);
                    try writeUleb128(self.alloc, &self.code, loc.idx);
                    _ = self.eatSym(";");
                    produced = .void_ty;
                    continue;
                }
            }

            const ety = try self.compileExpr();
            if (self.eatSym(";")) {
                if (ety != .void_ty) try self.code.append(self.alloc, 0x1A);
                produced = .void_ty;
            } else if (expect_value) |target_ty| {
                try self.emitCoerce(ety, target_ty);
                produced = target_ty;
            } else {
                if (ety != .void_ty) try self.code.append(self.alloc, 0x1A);
                produced = .void_ty;
            }
        }
        return produced;
    }

    fn compileExpr(self: *FnCompiler) WasmCompileError!WasmValType {
        return self.compileOr();
    }

    fn compileOr(self: *FnCompiler) WasmCompileError!WasmValType {
        var lhs = try self.compileAnd();
        while (self.eatSym("||")) {
            try self.emitCoerce(lhs, .i32);
            const rhs = try self.compileAnd();
            try self.emitCoerce(rhs, .i32);
            try self.code.append(self.alloc, 0x72);
            lhs = .i32;
        }
        return lhs;
    }

    fn compileAnd(self: *FnCompiler) WasmCompileError!WasmValType {
        var lhs = try self.compileCmp();
        while (self.eatSym("&&")) {
            try self.emitCoerce(lhs, .i32);
            const rhs = try self.compileCmp();
            try self.emitCoerce(rhs, .i32);
            try self.code.append(self.alloc, 0x71);
            lhs = .i32;
        }
        return lhs;
    }

    fn compileCmp(self: *FnCompiler) WasmCompileError!WasmValType {
        var lhs = try self.compileBit();
        while (self.peek()) |t| {
            if (t != .sym) break;
            const op = t.sym;
            if (!(std.mem.eql(u8, op, "==") or std.mem.eql(u8, op, "!=") or
                std.mem.eql(u8, op, "<") or std.mem.eql(u8, op, "<=") or
                std.mem.eql(u8, op, ">") or std.mem.eql(u8, op, ">=")))
            {
                break;
            }
            self.pos += 1;
            const after_lhs = self.code.items.len;
            const rhs = try self.compileBit();
            const common = try self.coercePair(lhs, after_lhs, rhs);
            const op_code: u8 = switch (common) {
                .i32 => if (std.mem.eql(u8, op, "==")) 0x46 else if (std.mem.eql(u8, op, "!=")) 0x47 else if (std.mem.eql(u8, op, "<")) 0x48 else if (std.mem.eql(u8, op, ">")) 0x4A else if (std.mem.eql(u8, op, "<=")) 0x4C else 0x4E,
                .i64 => if (std.mem.eql(u8, op, "==")) 0x51 else if (std.mem.eql(u8, op, "!=")) 0x52 else if (std.mem.eql(u8, op, "<")) 0x53 else if (std.mem.eql(u8, op, ">")) 0x55 else if (std.mem.eql(u8, op, "<=")) 0x57 else 0x59,
                .f64 => if (std.mem.eql(u8, op, "==")) 0x61 else if (std.mem.eql(u8, op, "!=")) 0x62 else if (std.mem.eql(u8, op, "<")) 0x63 else if (std.mem.eql(u8, op, ">")) 0x64 else if (std.mem.eql(u8, op, "<=")) 0x65 else 0x66,
                else => return error.UnsupportedOp,
            };
            try self.code.append(self.alloc, op_code);
            lhs = .i32;
        }
        return lhs;
    }

    fn compileBit(self: *FnCompiler) WasmCompileError!WasmValType {
        var lhs = try self.compileAdd();
        while (self.peek()) |t| {
            if (t != .sym) break;
            const op = t.sym;
            if (!(std.mem.eql(u8, op, "&") or std.mem.eql(u8, op, "|") or
                std.mem.eql(u8, op, "^") or std.mem.eql(u8, op, "<<") or std.mem.eql(u8, op, ">>")))
            {
                break;
            }
            self.pos += 1;
            const after_lhs = self.code.items.len;
            const rhs = try self.compileAdd();
            const common = try self.coercePair(lhs, after_lhs, rhs);
            try self.emitBinop(op, common);
            lhs = common;
        }
        return lhs;
    }

    fn compileAdd(self: *FnCompiler) WasmCompileError!WasmValType {
        var lhs = try self.compileMul();
        while (self.peek()) |t| {
            if (t != .sym) break;
            const op = t.sym;
            if (!std.mem.eql(u8, op, "+") and !std.mem.eql(u8, op, "-")) break;
            self.pos += 1;
            const after_lhs = self.code.items.len;
            const rhs = try self.compileMul();
            const common = try self.coercePair(lhs, after_lhs, rhs);
            try self.emitBinop(op, common);
            lhs = common;
        }
        return lhs;
    }

    fn compileMul(self: *FnCompiler) WasmCompileError!WasmValType {
        var lhs = try self.compileCast();
        while (self.peek()) |t| {
            if (t != .sym) break;
            const op = t.sym;
            if (!std.mem.eql(u8, op, "*") and !std.mem.eql(u8, op, "/") and !std.mem.eql(u8, op, "%")) break;
            self.pos += 1;
            const after_lhs = self.code.items.len;
            const rhs = try self.compileCast();
            const common = try self.coercePair(lhs, after_lhs, rhs);
            try self.emitBinop(op, common);
            lhs = common;
        }
        return lhs;
    }

    fn compileCast(self: *FnCompiler) WasmCompileError!WasmValType {
        var ty = try self.compileUnary();
        while (self.isIdent("as")) {
            self.pos += 1;
            const tt = self.peek() orelse return error.InvalidWasmSyntax;
            if (tt != .ident) return error.InvalidWasmSyntax;
            const target = WasmValType.fromRustStr(tt.ident);
            self.pos += 1;
            try self.emitCoerce(ty, target);
            ty = target;
        }
        return ty;
    }

    fn compileUnary(self: *FnCompiler) WasmCompileError!WasmValType {
        if (self.eatSym("-")) {
            if (self.peek()) |t| {
                if (t == .int) {
                    self.pos += 1;
                    try self.code.append(self.alloc, 0x41);
                    try writeSleb128(self.alloc, &self.code, -t.int);
                    return .i32;
                }
            }
            const zero_patch = self.code.items.len;
            try self.code.appendSlice(self.alloc, &.{ 0x41, 0x00 });
            const ty = try self.compileUnary();
            if (ty == .f64) {
                self.code.shrinkRetainingCapacity(zero_patch);
                const ty2 = try self.compileUnary();
                try self.code.append(self.alloc, 0x9A);
                return ty2;
            }
            try self.code.append(self.alloc, 0x6B);
            return .i32;
        }
        if (self.eatSym("!")) {
            const ty = try self.compileUnary();
            try self.emitCoerce(ty, .i32);
            try self.code.append(self.alloc, 0x45);
            return .i32;
        }
        return self.compilePrimary();
    }

    fn compilePrimary(self: *FnCompiler) WasmCompileError!WasmValType {
        if (self.isIdent("if")) {
            self.pos += 1;
            const cty = try self.compileExpr();
            try self.emitCoerce(cty, .i32);
            if (!self.eatSym("{")) return error.InvalidWasmSyntax;
            const has_val = self.ret_type != .void_ty and blockEndsWithValue(self.toks, self.pos);
            const block_ty: WasmValType = if (has_val) self.ret_type else .void_ty;
            try self.code.appendSlice(self.alloc, &.{ 0x04, block_ty.encoding() });
            _ = try self.compileBlock(if (has_val) block_ty else null);
            if (!self.eatSym("}")) return error.InvalidWasmSyntax;
            if (self.isIdent("else")) {
                self.pos += 1;
                if (self.eatSym("{")) {
                    try self.code.append(self.alloc, 0x05);
                    _ = try self.compileBlock(if (has_val) block_ty else null);
                    if (!self.eatSym("}")) return error.InvalidWasmSyntax;
                } else if (self.isIdent("if")) {
                    try self.code.append(self.alloc, 0x05);
                    const ety = try self.compilePrimary();
                    if (has_val) try self.emitCoerce(ety, block_ty);
                }
            }
            try self.code.append(self.alloc, 0x0B);
            return block_ty;
        }

        if (self.eatSym("(")) {
            const ty = try self.compileExpr();
            if (!self.eatSym(")")) return error.InvalidWasmSyntax;
            return ty;
        }

        const tok = self.peek() orelse return error.InvalidWasmSyntax;
        switch (tok) {
            .int => |v| {
                self.pos += 1;
                if (v >= std.math.minInt(i32) and v <= std.math.maxInt(i32)) {
                    try self.code.append(self.alloc, 0x41);
                    try writeSleb128(self.alloc, &self.code, v);
                    return .i32;
                }
                try self.code.append(self.alloc, 0x42);
                try writeSleb128(self.alloc, &self.code, v);
                return .i64;
            },
            .float => |v| {
                self.pos += 1;
                try self.code.append(self.alloc, 0x44);
                const bytes = @as([8]u8, @bitCast(v));
                try self.code.appendSlice(self.alloc, &bytes);
                return .f64;
            },
            .ident => |ident| {
                self.pos += 1;
                if (std.mem.eql(u8, ident, "true")) {
                    try self.code.append(self.alloc, 0x41);
                    try writeSleb128(self.alloc, &self.code, 1);
                    return .i32;
                }
                if (std.mem.eql(u8, ident, "false")) {
                    try self.code.append(self.alloc, 0x41);
                    try writeSleb128(self.alloc, &self.code, 0);
                    return .i32;
                }
                if (self.eatSym("(")) {
                    if (try self.builtinCall(ident)) |result| return result;
                    const sig = self.fn_sigs.get(ident) orelse return error.UnknownFunction;
                    var arg_idx: usize = 0;
                    while (!self.isSym(")") and self.pos < self.toks.len) {
                        if (self.peek()) |next| {
                            if (next == .ident and self.pos + 1 < self.toks.len and self.toks[self.pos + 1] == .sym and (eq(self.toks[self.pos + 1].sym, ",") or eq(self.toks[self.pos + 1].sym, ")"))) {
                                if (self.lookupLocal(next.ident)) |local| {
                                    if (self.locals.items[local.idx].slice) {
                                        try self.get(local.idx);
                                        try self.get(local.idx + 1);
                                        self.pos += 1;
                                        arg_idx += 2;
                                        if (!self.eatSym(",")) break;
                                        continue;
                                    }
                                }
                            }
                        }
                        const aty = try self.compileExpr();
                        if (arg_idx < sig.param_types.len) {
                            try self.emitCoerce(aty, sig.param_types[arg_idx]);
                        }
                        arg_idx += 1;
                        if (!self.eatSym(",")) break;
                    }
                    if (!self.eatSym(")")) return error.InvalidWasmSyntax;
                    try self.code.append(self.alloc, 0x10);
                    try writeUleb128(self.alloc, &self.code, sig.idx);
                    return sig.ret_type;
                }
                const loc = self.lookupLocal(ident) orelse return error.UnknownVariable;
                if (self.locals.items[loc.idx].slice) {
                    if (self.eatSym(".")) {
                        const method = self.peek() orelse return error.InvalidWasmSyntax;
                        if (method != .ident) return error.InvalidWasmSyntax;
                        self.pos += 1;
                        try self.expect("(");
                        if (eq(method.ident, "len")) try self.get(loc.idx + 1) else if (eq(method.ident, "as_ptr")) try self.get(loc.idx) else if (eq(method.ident, "byte_at")) {
                            try self.get(loc.idx);
                            try self.arg(.i32);
                            try self.emit("\x6a\x2d\x00\x00");
                        } else return error.UnsupportedOp;
                        try self.expect(")");
                        return .i32;
                    }
                    try self.get(loc.idx);
                    try self.emit("\xad\x42\x20\x86");
                    try self.get(loc.idx + 1);
                    try self.emit("\xad\x84");
                    return .i64;
                }
                try self.code.append(self.alloc, 0x20);
                try writeUleb128(self.alloc, &self.code, loc.idx);
                return loc.ty;
            },
            .sym => {
                const lit = try self.literal();
                try self.emit("\x42");
                try writeSleb128(self.alloc, &self.code, @intCast((lit.ptr << 32) | lit.len));
                return .i64;
            },
        }
    }

    fn emitBinop(self: *FnCompiler, op: []const u8, ty: WasmValType) WasmCompileError!void {
        const code_byte: ?u8 = switch (ty) {
            .i32 => if (std.mem.eql(u8, op, "+")) 0x6A else if (std.mem.eql(u8, op, "-")) 0x6B else if (std.mem.eql(u8, op, "*")) 0x6C else if (std.mem.eql(u8, op, "/")) 0x6D else if (std.mem.eql(u8, op, "%")) 0x6F else if (std.mem.eql(u8, op, "&")) 0x71 else if (std.mem.eql(u8, op, "|")) 0x72 else if (std.mem.eql(u8, op, "^")) 0x73 else if (std.mem.eql(u8, op, "<<")) 0x74 else if (std.mem.eql(u8, op, ">>")) 0x75 else null,
            .i64 => if (std.mem.eql(u8, op, "+")) 0x7C else if (std.mem.eql(u8, op, "-")) 0x7D else if (std.mem.eql(u8, op, "*")) 0x7E else if (std.mem.eql(u8, op, "/")) 0x7F else if (std.mem.eql(u8, op, "%")) 0x81 else null,
            .f32 => if (std.mem.eql(u8, op, "+")) 0x92 else if (std.mem.eql(u8, op, "-")) 0x93 else if (std.mem.eql(u8, op, "*")) 0x94 else if (std.mem.eql(u8, op, "/")) 0x95 else null,
            .f64 => if (std.mem.eql(u8, op, "+")) 0xA0 else if (std.mem.eql(u8, op, "-")) 0xA1 else if (std.mem.eql(u8, op, "*")) 0xA2 else if (std.mem.eql(u8, op, "/")) 0xA3 else null,
            .void_ty => null,
        };
        try self.code.append(self.alloc, code_byte orelse return error.UnsupportedOp);
    }
};

fn writeSection(alloc: std.mem.Allocator, out: *std.ArrayList(u8), sec_id: u8, payload: []const u8) !void {
    try out.append(alloc, sec_id);
    try writeUleb128(alloc, out, payload.len);
    try out.appendSlice(alloc, payload);
}

fn exportFn(a: std.mem.Allocator, s: *std.ArrayList(u8), name: []const u8, idx: usize) !void {
    try writeUleb128(a, s, name.len);
    try s.appendSlice(a, name);
    try s.append(a, 0);
    try writeUleb128(a, s, idx);
}
pub fn compileBuiltinWasmBytes(alloc: std.mem.Allocator, code: []const u8) ![]const u8 {
    const parsed_fns = try parseWasmFunctions(alloc, code);
    const log = std.mem.find(u8, code, "wasi_log") != null;
    const clock = std.mem.find(u8, code, "wasi_clock_ms") != null;
    const imports: u8 = @as(u8, @intFromBool(log)) + @as(u8, @intFromBool(clock));
    const base = imports + 3;
    var fn_sigs = std.StringHashMap(FnSig).init(alloc);

    for (parsed_fns, 0..) |f, idx| {
        const pt = try alloc.alloc(WasmValType, f.params.len);
        for (f.params, 0..) |p, pi| pt[pi] = p.ty;
        try fn_sigs.put(f.name, .{ .idx = idx + base, .param_types = pt, .ret_type = f.ret_type });
    }

    var wasm: std.ArrayList(u8) = .empty;
    try wasm.appendSlice(alloc, &.{ 0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00 });

    var type_sec: std.ArrayList(u8) = .empty;
    try writeUleb128(alloc, &type_sec, parsed_fns.len + base);
    if (log) try type_sec.appendSlice(alloc, "\x60\x04\x7f\x7f\x7f\x7f\x01\x7f");
    if (clock) try type_sec.appendSlice(alloc, "\x60\x03\x7f\x7e\x7f\x01\x7f");
    try type_sec.appendSlice(alloc, "\x60\x01\x7f\x01\x7f\x60\x00\x00\x60\x03\x7f\x7f\x7f\x00");
    for (parsed_fns) |f| {
        try type_sec.append(alloc, 0x60);
        try writeUleb128(alloc, &type_sec, f.params.len);
        for (f.params) |p| try type_sec.append(alloc, p.ty.encoding());
        if (f.ret_type == .void_ty) {
            try type_sec.append(alloc, 0x00);
        } else {
            try type_sec.appendSlice(alloc, &.{ 0x01, f.ret_type.encoding() });
        }
    }
    try writeSection(alloc, &wasm, 0x01, type_sec.items);

    if (imports != 0) {
        var imp: std.ArrayList(u8) = .empty;
        try imp.append(alloc, imports);
        if (log) try imp.appendSlice(alloc, "\x16wasi_snapshot_preview1\x08fd_write\x00\x00");
        if (clock) {
            try imp.appendSlice(alloc, "\x16wasi_snapshot_preview1\x0eclock_time_get\x00");
            try imp.append(alloc, @intFromBool(log));
        }
        try writeSection(alloc, &wasm, 2, imp.items);
    }
    var fn_sec: std.ArrayList(u8) = .empty;
    try writeUleb128(alloc, &fn_sec, parsed_fns.len + 3);
    for (0..parsed_fns.len + 3) |idx| try writeUleb128(alloc, &fn_sec, idx + imports);
    try writeSection(alloc, &wasm, 3, fn_sec.items);
    // Compile once to determine static data size before laying out the heap.
    var data: std.ArrayList(u8) = .empty;
    var code_sec: std.ArrayList(u8) = .empty;
    for (parsed_fns) |f| {
        var locals: std.ArrayList(ParamPair) = .empty;
        try locals.appendSlice(alloc, f.params);
        var fc = FnCompiler{
            .alloc = alloc,
            .toks = f.body_tokens,
            .data = &data,
            .imports = imports,
            .clock_index = @intFromBool(log),
            .locals = locals,
            .param_count = f.params.len,
            .fn_sigs = &fn_sigs,
            .ret_type = f.ret_type,
        };
        const expect_ret: ?WasmValType = if (f.ret_type == .void_ty) null else f.ret_type;
        const produced = try fc.compileBlock(expect_ret);
        if (expect_ret != null and produced == .void_ty and
            (fc.code.items.len == 0 or fc.code.items[fc.code.items.len - 1] != 0x0F))
        {
            switch (f.ret_type) {
                .i32 => try fc.code.appendSlice(alloc, &.{ 0x41, 0x00 }),
                .i64 => try fc.code.appendSlice(alloc, &.{ 0x42, 0x00 }),
                .f32 => {
                    try fc.code.append(alloc, 0x43);
                    const b = @as([4]u8, @bitCast(@as(f32, 0)));
                    try fc.code.appendSlice(alloc, &b);
                },
                .f64 => {
                    try fc.code.append(alloc, 0x44);
                    const b = @as([8]u8, @bitCast(@as(f64, 0)));
                    try fc.code.appendSlice(alloc, &b);
                },
                .void_ty => {},
            }
        }
        try fc.code.append(alloc, 0x0B);

        const extra_locals = fc.locals.items[fc.param_count..];
        var body: std.ArrayList(u8) = .empty;
        try writeUleb128(alloc, &body, extra_locals.len);
        for (extra_locals) |el| try body.appendSlice(alloc, &.{ 0x01, el.ty.encoding() });
        try body.appendSlice(alloc, fc.code.items);

        try writeUleb128(alloc, &code_sec, body.items.len);
        try code_sec.appendSlice(alloc, body.items);
    }

    const heap: usize = @max(1024, std.mem.alignForward(usize, 64 + data.items.len, 8));
    var section: std.ArrayList(u8) = .empty;
    try section.appendSlice(alloc, "\x01\x00");
    try writeUleb128(alloc, &section, (heap + 65535) / 65536);
    try writeSection(alloc, &wasm, 5, section.items);
    section.clearRetainingCapacity();
    try section.appendSlice(alloc, "\x01\x7f\x01\x41");
    try writeSleb128(alloc, &section, @intCast(heap));
    try section.append(alloc, 0x0b);
    try writeSection(alloc, &wasm, 6, section.items);
    section.clearRetainingCapacity();
    try writeUleb128(alloc, &section, parsed_fns.len + 4);
    try section.appendSlice(alloc, "\x06memory\x02\x00");
    for ([_][]const u8{ "__zvelte_alloc", "__zvelte_reset_heap", "__zvelte_memcpy" }, 0..) |name, i| try exportFn(alloc, &section, name, imports + i);
    for (parsed_fns, 0..) |f, i| try exportFn(alloc, &section, f.name, base + i);
    try writeSection(alloc, &wasm, 7, section.items);
    section.clearRetainingCapacity();
    try writeUleb128(alloc, &section, parsed_fns.len + 3);
    // Bump pointer, eight-byte alignment and memory.grow on demand.
    const alloc_body = "\x01\x03\x7f\x23\x00\x21\x01\x20\x01\x20\x00\x6a\x41\x07\x6a\x41\x78\x71\x22\x02\x3f\x00\x41\x10\x74\x22\x03\x4b\x04\x40\x20\x02\x20\x03\x6b\x41\xff\xff\x03\x6a\x41\x10\x76\x40\x00\x1a\x0b\x20\x02\x24\x00\x20\x01\x0b";
    try writeUleb128(alloc, &section, alloc_body.len);
    try section.appendSlice(alloc, alloc_body);
    var reset: std.ArrayList(u8) = .empty;
    try reset.appendSlice(alloc, "\x00\x41");
    try writeSleb128(alloc, &reset, @intCast(heap));
    try reset.appendSlice(alloc, "\x24\x00\x0b");
    try writeUleb128(alloc, &section, reset.items.len);
    try section.appendSlice(alloc, reset.items);
    // Use the bulk-memory instruction instead of a byte loop.
    try section.appendSlice(alloc, "\x0c\x00\x20\x00\x20\x01\x20\x02\xfc\x0a\x00\x00\x0b");
    try section.appendSlice(alloc, code_sec.items);
    try writeSection(alloc, &wasm, 10, section.items);
    if (data.items.len != 0) {
        section.clearRetainingCapacity();
        try section.appendSlice(alloc, "\x01\x00\x41\xc0\x00\x0b");
        try writeUleb128(alloc, &section, data.items.len);
        try section.appendSlice(alloc, data.items);
        try writeSection(alloc, &wasm, 11, section.items);
    }

    return wasm.items;
}

pub fn compileWasmModule(
    alloc: std.mem.Allocator,
    io: ?Io,
    code: []const u8,
    out_dir_path: ?[]const u8,
) !WasmCompileOutput {
    var exported = try native_mod.parseExportedFunctions(alloc, code);
    if (exported.len == 0) {
        if (parseWasmFunctions(alloc, code)) |parsed| {
            const list = try alloc.alloc(native_mod.NativeFunction, parsed.len);
            for (parsed, 0..) |f, fi| {
                const params = try alloc.alloc(native_mod.NativeParam, f.params.len);
                for (f.params, 0..) |p, pi| {
                    params[pi] = .{ .name = p.name, .type_name = p.ty.rustName() };
                }
                list[fi] = .{ .name = f.name, .params = params, .return_type = f.ret_type.rustName() };
            }
            exported = list;
        } else |_| {}
    }

    if (io) |io_val| {
        if (out_dir_path) |dir_p| {
            const rustc_cmd = native_mod.resolveRustcCmd(alloc, io_val);
            const dsl = for ([_][]const u8{ "mem_", "str_", "wasi_", "Json", "String", "&str", ".byte_at(" }) |needle| {
                if (std.mem.find(u8, code, needle) != null) break true;
            } else false;
            if (!dsl and hasWasm32TargetSysroot(alloc, io_val, rustc_cmd)) {
                if (std.process.run(alloc, io_val, .{
                    .argv = &.{ rustc_cmd, "--print", "target-libdir", "--target", "wasm32-unknown-unknown" },
                })) |chk| {
                    if (chk.term == .exited and chk.term.exited == 0) {
                        const libdir = std.mem.trim(u8, chk.stdout, " \t\r\n");
                        const cwd = Io.Dir.cwd();
                        var has_core = false;
                        if (cwd.openDir(io_val, libdir, .{ .iterate = true })) |d_val| {
                            var d = d_val;
                            defer d.close(io_val);
                            var it = d.iterate();
                            while (it.next(io_val) catch null) |ent| {
                                if (std.mem.startsWith(u8, ent.name, "libcore-")) {
                                    has_core = true;
                                    break;
                                }
                            }
                        } else |_| {}

                        if (has_core) {
                            const wrapped = if (std.mem.find(u8, code, "#![no_std]") != null)
                                code
                            else
                                try std.fmt.allocPrint(
                                    alloc,
                                    "#![no_std]\n#[panic_handler]\nfn __zv_panic(_info: &core::panic::PanicInfo) -> ! {{ loop {{}} }}\n{s}",
                                    .{code},
                                );
                            const src_path = try Io.Dir.path.join(alloc, &.{ dir_p, "wasm_mod.rs" });
                            const wasm_path = try Io.Dir.path.join(alloc, &.{ dir_p, "app.wasm" });
                            if (cwd.writeFile(io_val, .{ .sub_path = src_path, .data = wrapped })) |_| {
                                if (std.process.run(alloc, io_val, .{
                                    .argv = &.{
                                        rustc_cmd, "--target", "wasm32-unknown-unknown", "--crate-type",
                                        "cdylib",  "-C",       "opt-level=z",            src_path,
                                        "-o",      wasm_path,
                                    },
                                })) |comp_res| {
                                    if (comp_res.term == .exited and comp_res.term.exited == 0) {
                                        if (cwd.readFileAlloc(io_val, wasm_path, alloc, .unlimited)) |bytes| {
                                            cwd.deleteFile(io_val, src_path) catch {};
                                            return .{
                                                .wasm_bytes = bytes,
                                                .exported_functions = exported,
                                                .used_builtin = false,
                                            };
                                        } else |_| {}
                                    }
                                } else |_| {}
                                cwd.deleteFile(io_val, src_path) catch {};
                            } else |_| {}
                        }
                    }
                } else |_| {}
            }
        }
    }

    const wasm_bytes = try compileBuiltinWasmBytes(alloc, code);
    return .{
        .wasm_bytes = wasm_bytes,
        .exported_functions = exported,
        .used_builtin = true,
    };
}

pub fn base64Encode(alloc: std.mem.Allocator, input: []const u8) ![]const u8 {
    const encoder = std.base64.standard.Encoder;
    const out = try alloc.alloc(u8, encoder.calcSize(input.len));
    return encoder.encode(out, input);
}

pub fn generateWasmJsBridge(
    alloc: std.mem.Allocator,
    funcs: []const native_mod.NativeFunction,
    wasm_bytes: []const u8,
    wasm_url: []const u8,
) ![]const u8 {
    const b64 = try base64Encode(alloc, wasm_bytes);
    var out: std.ArrayList(u8) = .empty;

    try out.print(alloc, @embedFile("wasm.js.fmt"), .{ b64, wasm_url });
    for (funcs) |f| {
        const ret = abi(f.return_type);
        const fallback: []const u8 = switch (ret) {
            .scalar => "0",
            .str => "\"\"",
            .json => "null",
        };
        try out.print(alloc, "  function {0s}(...args) {{\n    if (!__wasm_exports || typeof __wasm_exports.{0s} !== \"function\") return {1s};\n    const __wargs = [];\n", .{ f.name, fallback });
        for (f.params, 0..) |p, i| {
            const kind = abi(p.type_name);
            if (kind == .scalar) try out.print(alloc, "    __wargs.push(args[{d}]);\n", .{i}) else {
                const k: []const u8 = if (kind == .str) "s" else "j";
                try out.print(alloc, "    const __{0s}{1d} = __wasm_write_{2s}(args[{1d}]); __wargs.push(__{0s}{1d}[0], __{0s}{1d}[1]);\n", .{ k, i, @tagName(kind) });
            }
        }
        try out.print(alloc, "    const __wres = __wasm_exports.{s}(...__wargs);\n", .{f.name});
        try out.appendSlice(alloc, switch (ret) {
            .scalar => "    return __wres;\n",
            .str => "    return __wasm_unpack_str(__wres);\n",
            .json => "    return __wasm_unpack_json(__wres);\n",
        });
        try out.print(alloc, "  }}\n  window.{0s} = {0s};\n", .{f.name});
    }
    return out.items;
}

test "builtin wasm32 emitter compiles recursive fib" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    const code =
        \\#[no_mangle]
        \\pub extern "C" fn fib(n: i32) -> i32 {
        \\    if n <= 1 { n } else { fib(n - 1) + fib(n - 2) }
        \\}
    ;
    const bytes = try compileBuiltinWasmBytes(alloc, code);
    try std.testing.expectEqualSlices(u8, &.{ 0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00 }, bytes[0..8]);
    try std.testing.expect(std.mem.find(u8, bytes, "fib") != null);
}
