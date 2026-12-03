const std = @import("std");
const Io = std.Io;
const ast = @import("../source/ast.zig");
const cfg_types = @import("../config/types.zig");
const components = @import("components.zig");
const tw = @import("tailwind.zig");
const uno = @import("unocss.zig");

pub const CodegenOutput = struct {
    html: []const u8,
    js: []const u8,
    source_map: ?[]const u8,
};

fn trimAscii(s: []const u8) []const u8 {
    return std.mem.trim(u8, s, " \t\r\n");
}

fn isWs(b: u8) bool {
    return b == ' ' or b == '\t' or b == '\n' or b == '\r';
}

fn isIdentStart(b: u8) bool {
    return std.ascii.isAlphabetic(b) or b == '_' or b >= 0x80;
}

fn isIdentCont(b: u8) bool {
    return std.ascii.isAlphanumeric(b) or b == '_' or b >= 0x80;
}

pub const JsCodegen = struct {
    alloc: std.mem.Allocator,
    component: *const ast.Component,
    project_name: []const u8,
    var_id: usize = 0,
    expand_variant_groups: bool = true,
    local_vars: std.ArrayList([]const u8) = .empty,
    scope_attr: ?[]const u8 = null,
    component_map: std.StringHashMap(usize),
    extra_rpc_python: []const []const u8 = &.{},
    extra_rpc_rust: []const []const u8 = &.{},
    extra_wasm_bridge: []const u8 = "",
    src_idx: usize = 0,
    line_mappings: std.ArrayList(components.LineMapping) = .empty,
    lookups_ready: bool = false,
    state_only_names: std.StringHashMap(void),
    state_prop_names: std.StringHashMap(void),
    state_names: std.StringHashMap(void),
    rpc_funcs: std.StringHashMap(void),
    client_funcs: std.StringHashMap(bool),

    pub fn init(alloc: std.mem.Allocator, component: *const ast.Component, project_name: []const u8) JsCodegen {
        return .{
            .alloc = alloc,
            .component = component,
            .project_name = project_name,
            .component_map = std.StringHashMap(usize).init(alloc),
            .state_only_names = std.StringHashMap(void).init(alloc),
            .state_prop_names = std.StringHashMap(void).init(alloc),
            .state_names = std.StringHashMap(void).init(alloc),
            .rpc_funcs = std.StringHashMap(void).init(alloc),
            .client_funcs = std.StringHashMap(bool).init(alloc),
        };
    }

    fn prepareLookups(self: *JsCodegen) !void {
        if (self.lookups_ready) return;
        self.lookups_ready = true;
        const total_states = self.component.states.len + self.component.props.len + self.component.derived.len;
        if (total_states > 0) {
            try self.state_names.ensureTotalCapacity(@intCast(total_states));
            try self.state_prop_names.ensureTotalCapacity(@intCast(self.component.states.len + self.component.props.len));
            try self.state_only_names.ensureTotalCapacity(@intCast(self.component.states.len));
            for (self.component.states) |s| {
                try self.state_only_names.put(s.name, {});
                try self.state_prop_names.put(s.name, {});
                try self.state_names.put(s.name, {});
            }
            for (self.component.props) |p| {
                try self.state_prop_names.put(p.name, {});
                try self.state_names.put(p.name, {});
            }
            for (self.component.derived) |d| {
                try self.state_names.put(d.name, {});
            }
        }
        for (self.component.scripts) |sc| {
            if (sc.lang == .python and sc.context == .server) {
                for (try extractPythonFunctionNames(self.alloc, sc.code)) |n| {
                    try self.rpc_funcs.put(try std.fmt.allocPrint(self.alloc, "{s}_stream", .{n}), {});
                    try self.rpc_funcs.put(n, {});
                }
            } else if (sc.lang == .rust and sc.context == .native) {
                for (try extractRustFunctionNames(self.alloc, sc.code)) |n| try self.rpc_funcs.put(n, {});
            } else if (sc.lang == .js and sc.context == .client) {
                for (try extractJsFunctions(self.alloc, sc.code)) |fi| try self.client_funcs.put(fi.name, fi.pass_event);
            }
        }
        for (self.extra_rpc_python) |code| {
            for (try extractPythonFunctionNames(self.alloc, code)) |n| {
                try self.rpc_funcs.put(try std.fmt.allocPrint(self.alloc, "{s}_stream", .{n}), {});
                try self.rpc_funcs.put(n, {});
            }
        }
        for (self.extra_rpc_rust) |code| {
            for (try extractRustFunctionNames(self.alloc, code)) |n| try self.rpc_funcs.put(n, {});
        }
    }

    fn isActiveStateVar(self: *const JsCodegen, ident: []const u8, extra_locals: ?*const std.StringHashMap(void)) bool {
        if (extra_locals) |el| {
            if (el.contains(ident)) return false;
        }
        for (self.local_vars.items) |lv| {
            if (std.mem.eql(u8, lv, ident)) return false;
        }
        return self.state_names.contains(ident);
    }

    fn pushJs(self: *JsCodegen, sb: *std.ArrayList(u8), s: []const u8, src_line: ?usize) !void {
        if (s.len == 0) return;
        try sb.appendSlice(self.alloc, s);
        const mapping: components.LineMapping = if (src_line) |l|
            .{ .src_idx = self.src_idx, .src_line = if (l > 0) l - 1 else 0 }
        else
            null;
        for (s) |b| {
            if (b == '\n') try self.line_mappings.append(self.alloc, mapping);
        }
    }

    fn pushFmt(self: *JsCodegen, sb: *std.ArrayList(u8), src_line: ?usize, comptime fmt: []const u8, args: anytype) !void {
        var stack_buf: [2048]u8 = undefined;
        if (std.fmt.bufPrint(&stack_buf, fmt, args)) |slice| {
            try self.pushJs(sb, slice, src_line);
        } else |err| switch (err) {
            error.NoSpaceLeft => {
                const tmp = try std.fmt.allocPrint(self.alloc, fmt, args);
                try self.pushJs(sb, tmp, src_line);
            },
        }
    }

    fn nextVar(self: *JsCodegen, prefix: []const u8) ![]const u8 {
        const id = self.var_id;
        self.var_id += 1;
        return try std.fmt.allocPrint(self.alloc, "{s}_{d}", .{ prefix, id });
    }

    fn escapeJsString(alloc: std.mem.Allocator, s: []const u8) ![]const u8 {
        if (std.mem.findAny(u8, s, "\\\"\n\r\t") == null) return s;
        var out: std.ArrayList(u8) = .empty;
        try out.ensureTotalCapacity(alloc, s.len + 8);
        for (s) |c| {
            switch (c) {
                '\\' => try out.appendSlice(alloc, "\\\\"),
                '"' => try out.appendSlice(alloc, "\\\""),
                '\n' => try out.appendSlice(alloc, "\\n"),
                '\r' => try out.appendSlice(alloc, "\\r"),
                '\t' => try out.appendSlice(alloc, "\\t"),
                else => try out.append(alloc, c),
            }
        }
        return out.items;
    }

    fn escapeHtml(alloc: std.mem.Allocator, s: []const u8) ![]const u8 {
        if (std.mem.findAny(u8, s, "&<>\"") == null) return s;
        var out: std.ArrayList(u8) = .empty;
        try out.ensureTotalCapacity(alloc, s.len);
        for (s) |c| {
            switch (c) {
                '&' => try out.appendSlice(alloc, "&amp;"),
                '<' => try out.appendSlice(alloc, "&lt;"),
                '>' => try out.appendSlice(alloc, "&gt;"),
                '"' => try out.appendSlice(alloc, "&quot;"),
                else => try out.append(alloc, c),
            }
        }
        return out.items;
    }

    pub fn formatExpr(self: *const JsCodegen, expr: []const u8) ![]const u8 {
        return self.formatExprWithLocals(expr, null);
    }

    fn ensureScopedLocals(
        self: *const JsCodegen,
        scoped: *?std.StringHashMap(void),
        extra_locals: ?*const std.StringHashMap(void),
    ) error{OutOfMemory}!*std.StringHashMap(void) {
        if (scoped.*) |*m| return m;
        var m = std.StringHashMap(void).init(self.alloc);
        if (extra_locals) |el| {
            var elit = el.keyIterator();
            while (elit.next()) |k| try m.put(k.*, {});
        }
        scoped.* = m;
        return &scoped.*.?;
    }

    fn formatExprWithLocals(
        self: *const JsCodegen,
        expr: []const u8,
        extra_locals: ?*const std.StringHashMap(void),
    ) error{OutOfMemory}![]const u8 {
        if (self.lookups_ready and self.state_names.count() == 0) return expr;
        var out: std.ArrayList(u8) = .empty;
        try out.ensureTotalCapacity(self.alloc, expr.len + 16);
        var scoped_locals: ?std.StringHashMap(void) = null;

        var i: usize = 0;
        var prev_ident: ?[]const u8 = null;

        while (i < expr.len) {
            const c = expr[i];
            if (c == '"' or c == '\'' or c == '`') {
                const quote = c;
                try out.append(self.alloc, quote);
                i += 1;
                while (i < expr.len) {
                    const sc = expr[i];
                    if (sc == '\\' and i + 1 < expr.len) {
                        try out.append(self.alloc, sc);
                        try out.append(self.alloc, expr[i + 1]);
                        i += 2;
                        continue;
                    }
                    if (quote == '`' and sc == '$' and i + 1 < expr.len and expr[i + 1] == '{') {
                        try out.appendSlice(self.alloc, "${");
                        i += 2;
                        const inner_start = i;
                        var inner_end = i;
                        var depth: usize = 1;
                        var in_q: ?u8 = null;
                        var esc = false;
                        while (i < expr.len) {
                            const ic = expr[i];
                            if (in_q) |iq| {
                                if (esc) {
                                    esc = false;
                                } else if (ic == '\\') {
                                    esc = true;
                                } else if (ic == iq) {
                                    in_q = null;
                                }
                            } else if (ic == '"' or ic == '\'' or ic == '`') {
                                in_q = ic;
                            } else if (ic == '{') {
                                depth += 1;
                            } else if (ic == '}') {
                                depth -= 1;
                                if (depth == 0) {
                                    inner_end = i;
                                    i += 1;
                                    break;
                                }
                            }
                            i += 1;
                            inner_end = i;
                        }
                        const sub_locals: ?*const std.StringHashMap(void) = if (scoped_locals) |*sl| sl else extra_locals;
                        try out.appendSlice(self.alloc, try self.formatExprWithLocals(expr[inner_start..inner_end], sub_locals));
                        try out.append(self.alloc, '}');
                        continue;
                    }
                    try out.append(self.alloc, sc);
                    i += 1;
                    if (sc == quote) break;
                }
                continue;
            }

            if (c == '(') {
                var p = i + 1;
                var depth: usize = 1;
                while (p < expr.len and depth > 0) : (p += 1) {
                    if (expr[p] == '(') depth += 1 else if (expr[p] == ')') depth -= 1;
                }
                if (depth == 0) {
                    var after = p;
                    while (after < expr.len and isWs(expr[after])) after += 1;
                    if (after + 1 < expr.len and expr[after] == '=' and expr[after + 1] == '>') {
                        const inner = expr[i + 1 .. p - 1];
                        var pit = std.mem.splitScalar(u8, inner, ',');
                        while (pit.next()) |param| {
                            const eq = std.mem.findScalar(u8, param, '=') orelse param.len;
                            const name = trimAscii(param[0..eq]);
                            if (name.len > 0) {
                                var ok = true;
                                for (name) |b| {
                                    if (!isIdentCont(b)) {
                                        ok = false;
                                        break;
                                    }
                                }
                                if (ok) try (try self.ensureScopedLocals(&scoped_locals, extra_locals)).put(name, {});
                            }
                        }
                    }
                }
                prev_ident = null;
                try out.append(self.alloc, c);
                i += 1;
                continue;
            }

            if (isIdentStart(c)) {
                const start = i;
                while (i < expr.len and isIdentCont(expr[i])) i += 1;
                const ident = expr[start..i];
                const is_prop_access = start > 0 and expr[start - 1] == '.';

                if (prev_ident) |prev| {
                    if (std.mem.eql(u8, prev, "let") or
                        std.mem.eql(u8, prev, "const") or
                        std.mem.eql(u8, prev, "var") or
                        std.mem.eql(u8, prev, "function"))
                    {
                        try (try self.ensureScopedLocals(&scoped_locals, extra_locals)).put(ident, {});
                    }
                }

                var peek_idx = i;
                while (peek_idx < expr.len and isWs(expr[peek_idx])) peek_idx += 1;
                if (peek_idx + 1 < expr.len and expr[peek_idx] == '=' and expr[peek_idx + 1] == '>') {
                    try (try self.ensureScopedLocals(&scoped_locals, extra_locals)).put(ident, {});
                }

                var prev_sig: ?u8 = null;
                var bi = start;
                while (bi > 0) {
                    bi -= 1;
                    if (!isWs(expr[bi])) {
                        prev_sig = expr[bi];
                        break;
                    }
                }
                const is_object_key = peek_idx < expr.len and expr[peek_idx] == ':' and
                    (prev_sig == '{' or prev_sig == ',');

                const active_map: ?*const std.StringHashMap(void) = if (scoped_locals) |*sl| sl else extra_locals;
                if (!is_prop_access and !is_object_key and self.isActiveStateVar(ident, active_map)) {
                    try out.appendSlice(self.alloc, "state.");
                }
                try out.appendSlice(self.alloc, ident);
                prev_ident = ident;
            } else {
                if (!isWs(c) and (c == ';' or c == '{' or c == '}' or c == '(' or c == ')' or c == ',')) {
                    prev_ident = null;
                }
                try out.append(self.alloc, c);
                i += 1;
            }
        }

        return out.items;
    }

    const JsFuncInfo = struct {
        name: []const u8,
        pass_event: bool,
    };

    pub fn extractJsFunctions(alloc: std.mem.Allocator, code: []const u8) ![]const JsFuncInfo {
        var funcs: std.ArrayList(JsFuncInfo) = .empty;
        var lines = std.mem.splitScalar(u8, code, '\n');
        while (lines.next()) |raw_line| {
            const line = trimAscii(raw_line);
            const after_fn: ?[]const u8 = if (std.mem.startsWith(u8, line, "function "))
                line["function ".len..]
            else if (std.mem.startsWith(u8, line, "async function "))
                line["async function ".len..]
            else
                null;
            if (after_fn) |r| {
                if (std.mem.findScalar(u8, r, '(')) |lp| {
                    if (std.mem.findScalar(u8, r[lp + 1 ..], ')')) |rp_rel| {
                        const rp = lp + 1 + rp_rel;
                        const fn_name = trimAscii(r[0..lp]);
                        const params = trimAscii(r[lp + 1 .. rp]);
                        const first_p = if (std.mem.findScalar(u8, params, ',')) |ci| params[0..ci] else params;
                        const pass_event = params.len > 0 and std.mem.findScalar(u8, first_p, '=') == null;
                        if (fn_name.len > 0) {
                            try funcs.append(alloc, .{ .name = fn_name, .pass_event = pass_event });
                        }
                    }
                }
            } else {
                const after_decl: ?[]const u8 = if (std.mem.startsWith(u8, line, "const "))
                    line["const ".len..]
                else if (std.mem.startsWith(u8, line, "let "))
                    line["let ".len..]
                else
                    null;
                if (after_decl) |r| {
                    if (std.mem.findScalar(u8, r, '=')) |eq_idx| {
                        const rhs = trimAscii(r[eq_idx + 1 ..]);
                        if (std.mem.startsWith(u8, rhs, "function") or
                            std.mem.startsWith(u8, rhs, "async ") or
                            std.mem.find(u8, rhs, "=>") != null)
                        {
                            const fn_name = trimAscii(r[0..eq_idx]);
                            var pass_event = false;
                            if (std.mem.findScalar(u8, rhs, '(')) |lp| {
                                if (std.mem.findScalar(u8, rhs[lp + 1 ..], ')')) |rp_rel| {
                                    const params = trimAscii(rhs[lp + 1 .. lp + 1 + rp_rel]);
                                    const first_p = if (std.mem.findScalar(u8, params, ',')) |ci| params[0..ci] else params;
                                    pass_event = params.len > 0 and std.mem.findScalar(u8, first_p, '=') == null;
                                }
                            }
                            if (fn_name.len > 0) {
                                try funcs.append(alloc, .{ .name = fn_name, .pass_event = pass_event });
                            }
                        }
                    }
                }
            }
        }
        return funcs.items;
    }

    fn rewriteRpcCallsWithAwait(
        alloc: std.mem.Allocator,
        expr: []const u8,
        rpc_funcs: *const std.StringHashMap(void),
    ) ![]const u8 {
        if (rpc_funcs.count() == 0) return expr;

        var out: std.ArrayList(u8) = .empty;
        try out.ensureTotalCapacity(alloc, expr.len + 16);
        var i: usize = 0;
        while (i < expr.len) {
            const c = expr[i];
            if (c == '"' or c == '\'' or c == '`') {
                const q = c;
                try out.append(alloc, q);
                i += 1;
                while (i < expr.len) {
                    const sc = expr[i];
                    if (sc == '\\' and i + 1 < expr.len) {
                        try out.append(alloc, sc);
                        try out.append(alloc, expr[i + 1]);
                        i += 2;
                        continue;
                    }
                    try out.append(alloc, sc);
                    i += 1;
                    if (sc == q) break;
                }
                continue;
            }
            if (isIdentStart(c)) {
                const start = i;
                while (i < expr.len and isIdentCont(expr[i])) i += 1;
                const ident = expr[start..i];
                const is_prop = start > 0 and expr[start - 1] == '.';
                var peek_idx = i;
                while (peek_idx < expr.len and isWs(expr[peek_idx])) peek_idx += 1;

                if (!is_prop and rpc_funcs.contains(ident) and peek_idx < expr.len and expr[peek_idx] == '(') {
                    var p = peek_idx + 1;
                    var depth: usize = 1;
                    var in_q: ?u8 = null;
                    var esc = false;
                    while (p < expr.len and depth > 0) : (p += 1) {
                        const pc = expr[p];
                        if (in_q) |iq| {
                            if (esc) {
                                esc = false;
                            } else if (pc == '\\') {
                                esc = true;
                            } else if (pc == iq) {
                                in_q = null;
                            }
                        } else if (pc == '"' or pc == '\'' or pc == '`') {
                            in_q = pc;
                        } else if (pc == '(') {
                            depth += 1;
                        } else if (pc == ')') {
                            depth -= 1;
                        }
                    }
                    var after = p;
                    while (after < expr.len and isWs(expr[after])) after += 1;
                    const rest_after = expr[after..];
                    const chained_promise = std.mem.startsWith(u8, rest_after, ".then(") or
                        std.mem.startsWith(u8, rest_after, ".catch(") or
                        std.mem.startsWith(u8, rest_after, ".finally(");
                    const trimmed_out = std.mem.trimEnd(u8, out.items, " \t\r\n");
                    const already_awaited = std.mem.endsWith(u8, trimmed_out, "await");
                    if (!chained_promise and !already_awaited) {
                        try out.appendSlice(alloc, "await ");
                    }
                }
                try out.appendSlice(alloc, ident);
            } else {
                try out.append(alloc, c);
                i += 1;
            }
        }
        return out.items;
    }

    fn countBracesOutsideQuotes(line: []const u8) i32 {
        var delta: i32 = 0;
        var i: usize = 0;
        while (i < line.len) {
            const c = line[i];
            if (c == '"' or c == '\'' or c == '`') {
                const q = c;
                i += 1;
                while (i < line.len) {
                    if (line[i] == '\\' and i + 1 < line.len) {
                        i += 2;
                        continue;
                    }
                    if (line[i] == q) {
                        i += 1;
                        break;
                    }
                    i += 1;
                }
                continue;
            }
            if (c == '{') delta += 1 else if (c == '}') delta -= 1;
            i += 1;
        }
        return delta;
    }

    const FnScope = struct {
        entry_depth: i32,
        params: std.StringHashMap(void),
        mutated: bool,
        auto_update: bool,
    };

    fn compileClientScript(self: *const JsCodegen, code: []const u8) ![]const u8 {
        var out: std.ArrayList(u8) = .empty;
        var brace_depth: i32 = 0;
        var fn_scopes: std.ArrayList(FnScope) = .empty;
        var skip_effect_depth: i32 = 0;

        var lines = std.mem.splitScalar(u8, code, '\n');
        while (lines.next()) |raw_untrimmed| {
            const raw_line = std.mem.trimEnd(u8, raw_untrimmed, "\r");
            const trimmed = trimAscii(raw_line);
            if (skip_effect_depth > 0) {
                skip_effect_depth += countBracesOutsideQuotes(raw_line);
                if (skip_effect_depth < 0) skip_effect_depth = 0;
                continue;
            }
            if (brace_depth == 0) {
                if (std.mem.startsWith(u8, trimmed, "$:")) {
                    const after_label = trimmed[2..];
                    const eff_delta = countBracesOutsideQuotes(after_label);
                    if (eff_delta > 0) skip_effect_depth = eff_delta;
                    continue;
                }
                if (std.mem.find(u8, trimmed, "$props()") != null) continue;
                if (std.mem.startsWith(u8, trimmed, "import ") and
                    std.mem.find(u8, trimmed, " from ") != null and
                    (std.mem.find(u8, trimmed, ".zvelte") != null or
                        std.mem.find(u8, trimmed, "'zvelte'") != null or
                        std.mem.find(u8, trimmed, "\"zvelte\"") != null or
                        std.mem.find(u8, trimmed, "'svelte'") != null or
                        std.mem.find(u8, trimmed, "\"svelte\"") != null))
                {
                    continue;
                }
                if (std.mem.startsWith(u8, trimmed, "export let ")) {
                    const after_exp = trimmed["export let ".len..];
                    const no_semi = std.mem.trimEnd(u8, after_exp, "; \t");
                    const before_eq = if (std.mem.findScalar(u8, no_semi, '=')) |ei| no_semi[0..ei] else no_semi;
                    const before_col = if (std.mem.findScalar(u8, before_eq, ':')) |ci| before_eq[0..ci] else before_eq;
                    const prop_name = trimAscii(before_col);
                    var is_prop = false;
                    for (self.component.props) |p| {
                        if (std.mem.eql(u8, p.name, prop_name)) {
                            is_prop = true;
                            break;
                        }
                    }
                    if (is_prop) continue;
                }
                const stripped_decl: ?[]const u8 = if (std.mem.startsWith(u8, trimmed, "let "))
                    trimAscii(trimmed["let ".len..])
                else if (std.mem.startsWith(u8, trimmed, "var "))
                    trimAscii(trimmed["var ".len..])
                else if (std.mem.startsWith(u8, trimmed, "const "))
                    trimAscii(trimmed["const ".len..])
                else
                    null;
                if (stripped_decl) |decl_body| {
                    if (std.mem.findScalar(u8, decl_body, '=')) |eq_idx| {
                        const lhs = trimAscii(decl_body[0..eq_idx]);
                        var is_state = false;
                        for (self.component.states) |s| {
                            if (std.mem.eql(u8, s.name, lhs)) {
                                is_state = true;
                                break;
                            }
                        }
                        if (is_state) {
                            const rhs_trim = trimAscii(decl_body[eq_idx + 1 ..]);
                            const is_fn_expr = std.mem.startsWith(u8, rhs_trim, "function") or
                                std.mem.find(u8, decl_body[eq_idx + 1 ..], "=>") != null;
                            if (!is_fn_expr and countBracesOutsideQuotes(trimmed) == 0) continue;
                        }
                    }
                }
            }

            var fn_entry: ?struct { params: std.StringHashMap(void), auto_update: bool } = null;
            const after_fn_kw: ?[]const u8 = if (std.mem.startsWith(u8, trimmed, "async function "))
                trimmed["async function ".len..]
            else if (std.mem.startsWith(u8, trimmed, "function "))
                trimmed["function ".len..]
            else
                null;
            if (after_fn_kw) |ak| {
                if (std.mem.findScalar(u8, ak, '(')) |lp| {
                    if (std.mem.findScalar(u8, ak, ')')) |rp| {
                        if (lp < rp) {
                            var params = std.StringHashMap(void).init(self.alloc);
                            var pit = std.mem.splitScalar(u8, ak[lp + 1 .. rp], ',');
                            while (pit.next()) |p| {
                                const eq = std.mem.findScalar(u8, p, '=') orelse p.len;
                                const pn = trimAscii(p[0..eq]);
                                if (pn.len > 0) try params.put(pn, {});
                            }
                            fn_entry = .{ .params = params, .auto_update = true };
                        }
                    }
                }
            } else if ((std.mem.startsWith(u8, trimmed, "const ") or std.mem.startsWith(u8, trimmed, "let ")) and
                std.mem.find(u8, trimmed, "=>") != null and std.mem.endsWith(u8, trimmed, "{"))
            {
                var params = std.StringHashMap(void).init(self.alloc);
                if (std.mem.findScalar(u8, trimmed, '(')) |lp| {
                    if (std.mem.findScalar(u8, trimmed, ')')) |rp| {
                        if (lp < rp) {
                            var pit = std.mem.splitScalar(u8, trimmed[lp + 1 .. rp], ',');
                            while (pit.next()) |p| {
                                const eq = std.mem.findScalar(u8, p, '=') orelse p.len;
                                const pn = trimAscii(p[0..eq]);
                                if (pn.len > 0) try params.put(pn, {});
                            }
                        }
                    }
                }
                fn_entry = .{ .params = params, .auto_update = true };
            } else if ((std.mem.startsWith(u8, trimmed, "onMount(") or
                std.mem.startsWith(u8, trimmed, "onDestroy(") or
                std.mem.startsWith(u8, trimmed, "$effect(")) and countBracesOutsideQuotes(trimmed) > 0)
            {
                fn_entry = .{ .params = std.StringHashMap(void).init(self.alloc), .auto_update = false };
            }

            if (fn_entry) |fe| {
                const next_depth = brace_depth + countBracesOutsideQuotes(raw_line);
                if (next_depth > brace_depth) {
                    try fn_scopes.append(self.alloc, .{
                        .entry_depth = brace_depth,
                        .params = fe.params,
                        .mutated = false,
                        .auto_update = fe.auto_update,
                    });
                    try out.appendSlice(self.alloc, try self.formatExpr(raw_line));
                    try out.append(self.alloc, '\n');
                    brace_depth = next_depth;
                    continue;
                }
            }

            var active_locals = std.StringHashMap(void).init(self.alloc);
            for (fn_scopes.items) |fs| {
                var pit = fs.params.keyIterator();
                while (pit.next()) |k| try active_locals.put(k.*, {});
            }

            if (brace_depth > 0) {
                const decl: ?[]const u8 = if (std.mem.startsWith(u8, trimmed, "let "))
                    trimmed["let ".len..]
                else if (std.mem.startsWith(u8, trimmed, "const "))
                    trimmed["const ".len..]
                else if (std.mem.startsWith(u8, trimmed, "var "))
                    trimmed["var ".len..]
                else
                    null;
                if (decl) |d| {
                    const dt = trimAscii(d);
                    var nend: usize = 0;
                    while (nend < dt.len and isIdentCont(dt[nend])) nend += 1;
                    if (nend > 0 and fn_scopes.items.len > 0) {
                        try fn_scopes.items[fn_scopes.items.len - 1].params.put(dt[0..nend], {});
                    }
                }
            }

            const delta = countBracesOutsideQuotes(raw_line);
            const closing_fn = delta < 0 and fn_scopes.items.len > 0 and
                (brace_depth + delta <= fn_scopes.items[fn_scopes.items.len - 1].entry_depth);

            if (closing_fn and std.mem.eql(u8, trimmed, "}")) {
                const popped = fn_scopes.pop().?;
                if (popped.mutated and popped.auto_update) {
                    try out.appendSlice(self.alloc, "    if (typeof update === \"function\") update();\n");
                }
                try out.appendSlice(self.alloc, raw_line);
                try out.append(self.alloc, '\n');
                brace_depth += delta;
                continue;
            }

            const rewritten = try self.formatExprWithLocals(raw_line, &active_locals);
            if (fn_scopes.items.len > 0 and std.mem.find(u8, rewritten, "state.") != null) {
                fn_scopes.items[fn_scopes.items.len - 1].mutated = true;
            }
            try out.appendSlice(self.alloc, rewritten);
            try out.append(self.alloc, '\n');
            brace_depth += delta;
            if (closing_fn and fn_scopes.items.len > 0) {
                _ = fn_scopes.pop();
            }
        }
        return trimAscii(out.items);
    }

    fn minifyHtmlAndCss(alloc: std.mem.Allocator, html: []const u8) ![]const u8 {
        var out: std.ArrayList(u8) = .empty;
        var lines = std.mem.splitScalar(u8, html, '\n');
        var first = true;
        while (lines.next()) |raw| {
            const t = trimAscii(raw);
            if (t.len == 0) continue;
            if (!first) try out.append(alloc, '\n');
            first = false;
            try out.appendSlice(alloc, t);
        }
        return out.items;
    }

    pub fn extractPythonFunctionNames(alloc: std.mem.Allocator, code: []const u8) ![]const []const u8 {
        var names: std.ArrayList([]const u8) = .empty;
        var lines = std.mem.splitScalar(u8, code, '\n');
        while (lines.next()) |raw_line| {
            const line = trimAscii(raw_line);
            const rest: ?[]const u8 = if (std.mem.startsWith(u8, line, "def "))
                line["def ".len..]
            else if (std.mem.startsWith(u8, line, "async def "))
                line["async def ".len..]
            else
                null;
            if (rest) |r| {
                if (std.mem.findScalar(u8, r, '(')) |pi| {
                    const fn_name = trimAscii(r[0..pi]);
                    if (fn_name.len > 0) try names.append(alloc, fn_name);
                }
            }
        }
        return names.items;
    }

    pub fn extractRustFunctionNames(alloc: std.mem.Allocator, code: []const u8) ![]const []const u8 {
        var names: std.ArrayList([]const u8) = .empty;
        var lines = std.mem.splitScalar(u8, code, '\n');
        while (lines.next()) |raw_line| {
            const line = trimAscii(raw_line);
            if (std.mem.find(u8, line, "extern \"C\" fn ") != null or
                std.mem.find(u8, line, "extern fn ") != null)
            {
                if (std.mem.find(u8, line, "fn ")) |fi| {
                    const after_fn = line[fi + 3 ..];
                    if (std.mem.findScalar(u8, after_fn, '(')) |pi| {
                        const fn_name = trimAscii(after_fn[0..pi]);
                        if (fn_name.len > 0) try names.append(alloc, fn_name);
                    }
                }
            }
        }
        return names.items;
    }

    pub fn generateHtmlWithCss(
        self: *const JsCodegen,
        tailwind_base: ?[]const u8,
        custom_styles: []const u8,
        tailwind_utilities: ?[]const u8,
    ) ![]const u8 {
        var combined_css: std.ArrayList(u8) = .empty;
        if (tailwind_base) |base| {
            const tb = trimAscii(base);
            if (tb.len > 0) {
                try combined_css.appendSlice(self.alloc, tb);
                try combined_css.append(self.alloc, '\n');
            }
        }
        const tc = trimAscii(custom_styles);
        if (tc.len > 0) {
            try combined_css.appendSlice(self.alloc, tc);
            try combined_css.append(self.alloc, '\n');
        }
        if (tailwind_utilities) |utils| {
            const tu = trimAscii(utils);
            if (tu.len > 0) {
                try combined_css.appendSlice(self.alloc, tu);
                try combined_css.append(self.alloc, '\n');
            }
        }

        const css_trimmed = std.mem.trimEnd(u8, combined_css.items, " \t\r\n");
        const style_block = if (trimAscii(css_trimmed).len > 0)
            try std.fmt.allocPrint(self.alloc, "  <style>\n{s}\n  </style>\n", .{css_trimmed})
        else
            "";

        return try std.fmt.allocPrint(self.alloc,
            \\<!DOCTYPE html>
            \\<html lang="en">
            \\<head>
            \\  <meta charset="UTF-8">
            \\  <meta name="viewport" content="width=device-width, initial-scale=1.0">
            \\  <title>{s} - Zvelte</title>
            \\{s}</head>
            \\<body>
            \\  <div id="app"></div>
            \\  <script src="app.js"></script>
            \\</body>
            \\</html>
            \\
        , .{ try escapeHtml(self.alloc, self.project_name), style_block });
    }

    pub fn generateJs(self: *JsCodegen) ![]const u8 {
        try self.prepareLookups();
        self.line_mappings.clearRetainingCapacity();
        var sb: std.ArrayList(u8) = .empty;

        try self.pushJs(&sb,
            \\(function() {
            \\  "use strict";
            \\
            \\  // Zvelte Reactive Runtime (Fine-Grained DOM Updates)
            \\  const __slots = null;
            \\  const __cleanups = [];
            \\  function __on_scope_cleanup(fn) {
            \\    __cleanups.push({ fn: fn, scope: __curr_scope });
            \\  }
            \\  const state = {
            \\
        , null);

        for (self.component.states) |st| {
            try self.pushFmt(&sb, st.line, "    {s}: {s},\n", .{ st.name, st.initial_value });
        }
        for (self.component.props) |prop| {
            if (!self.state_only_names.contains(prop.name)) {
                const def = prop.default_value orelse "undefined";
                try self.pushFmt(&sb, prop.line, "    {s}: {s},\n", .{ prop.name, def });
            }
        }
        for (self.component.derived) |der| {
            if (!self.state_prop_names.contains(der.name)) {
                try self.pushFmt(&sb, der.line, "    {s}: null,\n", .{der.name});
            }
        }

        try self.pushJs(&sb, "  };\n\n  function __recompute_derived() {\n", null);
        for (self.component.derived) |der| {
            const formatted = try self.formatExpr(der.expression);
            try self.pushFmt(&sb, der.line, "    state.{s} = {s};\n", .{ der.name, formatted });
        }

        try self.pushJs(&sb,
            \\  }
            \\  __recompute_derived();
            \\
            \\  let subscribers = [];
            \\  let __curr_scope = "root";
            \\  let __scope_seq = 0;
            \\  let __updating = false;
            \\  function subscribe(fn) {
            \\    subscribers.push({ fn: fn, scope: __curr_scope });
            \\  }
            \\  function __clear_scope(prefix) {
            \\    for (let i = __cleanups.length - 1; i >= 0; i--) {
            \\      if (__cleanups[i].scope === prefix || __cleanups[i].scope.startsWith(prefix + "/")) {
            \\        try { __cleanups[i].fn(); } catch (_) {}
            \\        __cleanups.splice(i, 1);
            \\      }
            \\    }
            \\    subscribers = subscribers.filter(function(s) {
            \\      return s.scope !== prefix && !s.scope.startsWith(prefix + "/");
            \\    });
            \\  }
            \\  function update() {
            \\    if (__updating) return;
            \\    __updating = true;
            \\    __recompute_derived();
            \\    try {
            \\      const snapshot = subscribers.slice();
            \\      for (let i = 0; i < snapshot.length; i++) {
            \\        snapshot[i].fn();
            \\      }
            \\    } finally {
            \\      __updating = false;
            \\    }
            \\  }
            \\
            \\  // Zvelte v0.2.0 Security, Transitions & Lifecycle Runtime
            \\  function __safeUrl(url) {
            \\    if (url == null) return "";
            \\    const s = String(url).trim();
            \\    const compact = s.replace(/[\s\u0000-\u001F]+/g, "").toLowerCase();
            \\    if (compact.startsWith("javascript:") || compact.startsWith("vbscript:") || compact.startsWith("data:text/html")) {
            \\      return "#blocked";
            \\    }
            \\    return s;
            \\  }
            \\  function __sanitizeHtml(raw) {
            \\    if (raw == null) return "";
            \\    let out = String(raw);
            \\    out = out.replace(/<\s*(script|iframe|object|embed|link|meta)[^>]*>[\s\S]*?<\s*\/\s*\1\s*>/gi, "");
            \\    out = out.replace(/<\s*(script|iframe|object|embed|link|meta)[^>]*\/?\s*>/gi, "");
            \\    out = out.replace(/\son[a-z]+\s*=\s*(?:"[^"]*"|'[^']*'|[^\s>]+)/gi, "");
            \\    out = out.replace(/(href|src|action|formaction)\s*=\s*(["'])\s*(?:javascript|vbscript|data\s*:\s*text\/html):[\s\S]*?\2/gi, "$1=\"#blocked\"");
            \\    out = out.replace(/(href|src|action|formaction)\s*=\s*(?:javascript|vbscript|data\s*:\s*text\/html):[^\s>]*/gi, "$1=\"#blocked\"");
            \\    return out;
            \\  }
            \\  function __zvelte_transition(el, kind, dir, opts) {
            \\    opts = opts || {};
            \\    const duration = typeof opts.duration === "number" ? opts.duration : 220;
            \\    const x = typeof opts.x === "number" ? opts.x : 0;
            \\    const y = typeof opts.y === "number" ? opts.y : (kind === "fly" ? 16 : 0);
            \\    const startScale = typeof opts.start === "number" ? opts.start : 0.92;
            \\    const isOut = dir === "out";
            \\    let from = { opacity: 0 };
            \\    let to = { opacity: 1 };
            \\    if (kind === "fly") {
            \\      from = { opacity: 0, transform: "translate(" + x + "px," + y + "px)" };
            \\      to = { opacity: 1, transform: "translate(0px,0px)" };
            \\    } else if (kind === "scale") {
            \\      from = { opacity: 0, transform: "scale(" + startScale + ")" };
            \\      to = { opacity: 1, transform: "scale(1)" };
            \\    } else if (kind === "slide") {
            \\      from = { opacity: 0, transform: "translateY(-8px)" };
            \\      to = { opacity: 1, transform: "translateY(0px)" };
            \\    }
            \\    const frames = isOut ? [to, from] : [from, to];
            \\    if (el && typeof el.animate === "function") {
            \\      try { return el.animate(frames, { duration: duration, easing: "ease-out", fill: "both" }); } catch (_) {}
            \\    }
            \\    if (el && el.style) {
            \\      el.style.transition = "opacity " + duration + "ms ease, transform " + duration + "ms ease";
            \\      el.style.opacity = isOut ? "0" : "1";
            \\    }
            \\    return null;
            \\  }
            \\  let __root_mounted = false;
            \\  const __post_mount_queue = [];
            \\  function __schedule_mount(fn) {
            \\    if (__root_mounted) fn();
            \\    else __post_mount_queue.push(fn);
            \\  }
            \\  function __flush_post_mounts() {
            \\    __root_mounted = true;
            \\    while (__post_mount_queue.length > 0) {
            \\      const f = __post_mount_queue.shift();
            \\      try { f(); } catch (e) { console.error("[Zvelte Lifecycle Error]", e); }
            \\    }
            \\  }
            \\  const __mount_callbacks = [];
            \\  const __destroy_callbacks = [];
            \\  function onMount(fn) { __mount_callbacks.push(fn); }
            \\  function onDestroy(fn) { __destroy_callbacks.push(fn); }
            \\  function $effect(fn) {
            \\    let __c = null;
            \\    let __init_done = false;
            \\    const __run = function() {
            \\      __init_done = true;
            \\      if (typeof __c === "function") { try { __c(); } catch (_) {} }
            \\      __c = fn();
            \\    };
            \\    __on_scope_cleanup(function() {
            \\      if (typeof __c === "function") { try { __c(); } catch (_) {} }
            \\      __c = null;
            \\    });
            \\    subscribe(__run);
            \\    if (__root_mounted) __schedule_mount(function() { if (!__init_done) __run(); });
            \\  }
            \\  __schedule_mount(function() {
            \\    while (__mount_callbacks.length > 0) {
            \\      const mf = __mount_callbacks.shift();
            \\      const cleanup = mf();
            \\      if (typeof cleanup === "function") __destroy_callbacks.push(cleanup);
            \\    }
            \\  });
            \\  function __run_destroys() {
            \\    while (__destroy_callbacks.length > 0) {
            \\      const df = __destroy_callbacks.pop();
            \\      try { df(); } catch (_) {}
            \\    }
            \\  }
            \\  if (typeof window !== "undefined" && window && typeof window.addEventListener === "function") {
            \\    window.addEventListener("beforeunload", __run_destroys);
            \\  }
            \\
            \\
        , null);

        if (trimAscii(self.extra_wasm_bridge).len > 0) {
            try self.pushJs(&sb, self.extra_wasm_bridge, null);
        }

        var py_rpc: std.ArrayList([]const u8) = .empty;
        var py_seen = std.StringHashMap(void).init(self.alloc);
        var rs_rpc: std.ArrayList([]const u8) = .empty;
        var rs_seen = std.StringHashMap(void).init(self.alloc);

        for (self.component.scripts) |sc| {
            if (sc.lang == .python and sc.context == .server) {
                for (try extractPythonFunctionNames(self.alloc, sc.code)) |fn_name| {
                    if (!py_seen.contains(fn_name)) {
                        try py_seen.put(fn_name, {});
                        try py_rpc.append(self.alloc, fn_name);
                    }
                }
            } else if (sc.lang == .rust and sc.context == .native) {
                for (try extractRustFunctionNames(self.alloc, sc.code)) |fn_name| {
                    if (!rs_seen.contains(fn_name)) {
                        try rs_seen.put(fn_name, {});
                        try rs_rpc.append(self.alloc, fn_name);
                    }
                }
            }
        }
        for (self.extra_rpc_python) |code| {
            for (try extractPythonFunctionNames(self.alloc, code)) |fn_name| {
                if (!py_seen.contains(fn_name)) {
                    try py_seen.put(fn_name, {});
                    try py_rpc.append(self.alloc, fn_name);
                }
            }
        }
        for (self.extra_rpc_rust) |code| {
            for (try extractRustFunctionNames(self.alloc, code)) |fn_name| {
                if (!rs_seen.contains(fn_name)) {
                    try rs_seen.put(fn_name, {});
                    try rs_rpc.append(self.alloc, fn_name);
                }
            }
        }

        if (py_rpc.items.len > 0 or rs_rpc.items.len > 0) {
            try self.pushJs(&sb,
                \\  // Zvelte Server & Native RPC Bridge
                \\  async function __zvelte_rpc(method, params) {
                \\    try {
                \\      const response = await fetch("/api/rpc", {
                \\        method: "POST",
                \\        headers: { "Content-Type": "application/json" },
                \\        body: JSON.stringify({ method: method, params: params || [] })
                \\      });
                \\      const data = await response.json();
                \\      if (data && data.error) {
                \\        console.error("[Zvelte RPC Error]", data.error);
                \\        return "RPC Error: " + data.error;
                \\      }
                \\      return data ? data.result : "No response data";
                \\    } catch (err) {
                \\      console.error("[Zvelte RPC Network Error]", err);
                \\      return "Network Error: " + err;
                \\    }
                \\  }
                \\  window.__zvelte_rpc = __zvelte_rpc;
                \\
                \\  async function __zvelte_rpc_stream(method, params, onChunk) {
                \\    const response = await fetch("/api/rpc/stream", {
                \\      method: "POST",
                \\      headers: { "Content-Type": "application/json" },
                \\      body: JSON.stringify({ method: method, params: params || [], stream: true })
                \\    });
                \\    if (!response.body || typeof response.body.getReader !== "function") {
                \\      const text = typeof response.text === "function" ? await response.text() : "";
                \\      let acc = "";
                \\      for (const line of text.split(/\r?\n/)) {
                \\        const trimmed = line.trim();
                \\        if (!trimmed.startsWith("data:")) continue;
                \\        const payload = JSON.parse(trimmed.slice(5).trim());
                \\        if (payload.error) throw new Error(payload.error);
                \\        if (Object.prototype.hasOwnProperty.call(payload, "chunk")) {
                \\          const chunkStr = payload.chunk != null ? String(payload.chunk) : "";
                \\          acc += chunkStr;
                \\          if (typeof onChunk === "function") { onChunk(payload.chunk, acc); update(); }
                \\        }
                \\      }
                \\      return acc;
                \\    }
                \\    const reader = response.body.getReader();
                \\    const decoder = new TextDecoder();
                \\    let buffer = "";
                \\    let fullText = "";
                \\    while (true) {
                \\      const step = await reader.read();
                \\      if (step.done) break;
                \\      buffer += decoder.decode(step.value, { stream: true });
                \\      const frames = buffer.split("\n\n");
                \\      buffer = frames.pop() || "";
                \\      for (const frame of frames) {
                \\        for (const rawLine of frame.split(/\r?\n/)) {
                \\          const line = rawLine.trim();
                \\          if (!line.startsWith("data:")) continue;
                \\          const payload = JSON.parse(line.slice(5).trim());
                \\          if (payload.error) throw new Error(payload.error);
                \\          if (Object.prototype.hasOwnProperty.call(payload, "chunk")) {
                \\            const c = payload.chunk != null ? String(payload.chunk) : "";
                \\            fullText += c;
                \\            if (typeof onChunk === "function") { onChunk(payload.chunk, fullText); update(); }
                \\          }
                \\        }
                \\      }
                \\    }
                \\    return fullText;
                \\  }
                \\  window.__zvelte_rpc_stream = __zvelte_rpc_stream;
                \\
                \\
            , null);

            for (py_rpc.items) |fn_name| {
                const wrapper = try std.fmt.allocPrint(self.alloc,
                    \\  async function {s}(...args) {{
                    \\    return await __zvelte_rpc("{s}", args);
                    \\  }}
                    \\  async function {s}_stream(...args) {{
                    \\    const cb = typeof args[args.length - 1] === "function" ? args.pop() : null;
                    \\    return await __zvelte_rpc_stream("{s}", args, cb);
                    \\  }}
                    \\  window.{s} = {s};
                    \\  window.{s}_stream = {s}_stream;
                    \\
                    \\
                , .{ fn_name, fn_name, fn_name, fn_name, fn_name, fn_name, fn_name, fn_name });
                try self.pushJs(&sb, wrapper, null);
            }

            for (rs_rpc.items) |fn_name| {
                const wrapper = try std.fmt.allocPrint(self.alloc,
                    \\  async function {s}(...args) {{
                    \\    return await __zvelte_rpc("{s}", args);
                    \\  }}
                    \\  window.{s} = {s};
                    \\
                    \\
                , .{ fn_name, fn_name, fn_name, fn_name });
                try self.pushJs(&sb, wrapper, null);
            }
        }

        for (self.component.scripts) |sc| {
            if (sc.lang == .js and sc.context == .client) {
                const compiled_client = try self.compileClientScript(sc.code);
                if (compiled_client.len > 0) {
                    try self.pushJs(&sb, "\n  // User Client Script\n", sc.line);
                    var cl_it = std.mem.splitScalar(u8, compiled_client, '\n');
                    var offset: usize = 0;
                    while (cl_it.next()) |cline| : (offset += 1) {
                        try self.pushJs(&sb, try std.fmt.allocPrint(self.alloc, "  {s}\n", .{cline}), sc.line + offset);
                    }
                }
            }
        }

        for (self.component.effects) |eff| {
            const formatted = try self.compileClientEffectBlock(eff.code);
            try self.pushJs(&sb, try std.fmt.allocPrint(self.alloc, "  $effect(function() {{\n{s}\n  }});\n", .{formatted}), eff.line);
        }

        try self.pushJs(&sb,
            \\  document.addEventListener("DOMContentLoaded", function() {
            \\    const root = document.getElementById("app");
            \\    if (!root) return;
            \\
            \\    function __setNodeText(node, val) {
            \\      if (val && typeof val.then === "function") {
            \\        val.then(res => { node.data = res != null ? res : ""; });
            \\      } else {
            \\        node.data = val != null ? val : "";
            \\      }
            \\    }
            \\
            \\
        , null);

        for (self.component.root_nodes) |node| {
            const nvar = try self.emitNode(&sb, &node);
            try self.pushJs(&sb, try std.fmt.allocPrint(self.alloc, "    root.appendChild({s});\n", .{nvar}), node.line);
        }

        try self.pushJs(&sb, "    __flush_post_mounts();\n    update();\n  });\n})();\n", null);
        return sb.items;
    }

    fn compileClientEffectBlock(self: *const JsCodegen, code: []const u8) ![]const u8 {
        const trimmed = trimAscii(code);
        const body = if (trimmed.len >= 2 and trimmed[0] == '{' and trimmed[trimmed.len - 1] == '}')
            trimAscii(trimmed[1 .. trimmed.len - 1])
        else
            trimmed;
        const compiled = try self.compileClientScript(body);
        var out: std.ArrayList(u8) = .empty;
        var it = std.mem.splitScalar(u8, compiled, '\n');
        var first = true;
        while (it.next()) |line| {
            if (!first) try out.append(self.alloc, '\n');
            first = false;
            try out.appendSlice(self.alloc, "    ");
            try out.appendSlice(self.alloc, line);
        }
        return out.items;
    }

    fn isUrlAttr(name: []const u8) bool {
        return std.ascii.eqlIgnoreCase(name, "href") or
            std.ascii.eqlIgnoreCase(name, "src") or
            std.ascii.eqlIgnoreCase(name, "action") or
            std.ascii.eqlIgnoreCase(name, "formaction");
    }

    fn sanitizeUrlLiteral(alloc: std.mem.Allocator, val: []const u8) ![]const u8 {
        var compact: std.ArrayList(u8) = .empty;
        for (val) |c| {
            if (!isWs(c) and c >= 0x20 and c != 0x7F) {
                try compact.append(alloc, std.ascii.toLower(c));
            }
        }
        if (std.mem.startsWith(u8, compact.items, "javascript:") or
            std.mem.startsWith(u8, compact.items, "vbscript:") or
            std.mem.startsWith(u8, compact.items, "data:text/html"))
        {
            return "#blocked";
        }
        return val;
    }

    fn emitNode(self: *JsCodegen, sb: *std.ArrayList(u8), node: *const ast.Node) error{OutOfMemory}![]const u8 {
        switch (node.node_type) {
            .element => {
                if (self.component_map.get(node.tag)) |comp_id| {
                    return try self.emitComponentInstance(sb, node, comp_id);
                }
                const el_var = try self.nextVar("el");
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = document.createElement(\"{s}\");\n", .{ el_var, node.tag }), node.line);
                if (self.scope_attr) |sa| {
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}.setAttribute(\"{s}\", \"\");\n", .{ el_var, sa }), node.line);
                }

                for (node.attributes) |attr| {
                    const expand_attr = self.expand_variant_groups and
                        (std.mem.eql(u8, attr.name, "class") or (try uno.isGroupedAttributifyAttr(self.alloc, node.tag, attr.name)));
                    const attr_name_esc = try escapeJsString(self.alloc, attr.name);
                    const is_url = isUrlAttr(attr.name);

                    if (attr.value.len >= 2 and attr.value[0] == '{' and attr.value[attr.value.len - 1] == '}') {
                        const expr = attr.value[1 .. attr.value.len - 1];
                        const norm_expr = if (expand_attr) try uno.expandVariantGroupsInExpr(self.alloc, expr) else expr;
                        const formatted = try self.formatExpr(norm_expr);
                        const emitted_val = if (is_url) try std.fmt.allocPrint(self.alloc, "__safeUrl({s})", .{formatted}) else formatted;
                        try self.pushFmt(sb, node.line, "    {s}.setAttribute(\"{s}\", {s});\n", .{ el_var, attr_name_esc, emitted_val });
                        try self.pushFmt(sb, node.line, "    subscribe(() => {{ {s}.setAttribute(\"{s}\", {s}); }});\n", .{ el_var, attr_name_esc, emitted_val });
                    } else {
                        const raw_val = if (expand_attr and attr.value.len > 0)
                            try uno.expandVariantGroups(self.alloc, attr.value)
                        else
                            attr.value;
                        const val = if (is_url) try sanitizeUrlLiteral(self.alloc, raw_val) else raw_val;
                        try self.pushFmt(sb, node.line, "    {s}.setAttribute(\"{s}\", \"{s}\");\n", .{
                            el_var, attr_name_esc, try escapeJsString(self.alloc, val),
                        });
                    }
                }

                for (node.bindings) |binding| {
                    const var_name = binding.variable;
                    var is_local = false;
                    for (self.local_vars.items) |lv| {
                        if (std.mem.eql(u8, lv, var_name)) {
                            is_local = true;
                            break;
                        }
                    }
                    const is_sp = !is_local and self.state_prop_names.contains(var_name);
                    const target_expr = if (is_sp) try std.fmt.allocPrint(self.alloc, "state.{s}", .{var_name}) else var_name;

                    if (std.mem.eql(u8, binding.property, "value")) {
                        try self.pushFmt(sb, binding.line, "    {s}.value = {s};\n", .{ el_var, target_expr });
                        try self.pushFmt(sb, binding.line, "    subscribe(() => {{ if ({s}.value !== {s}) {s}.value = {s} != null ? {s} : \"\"; }});\n", .{ el_var, target_expr, el_var, target_expr, target_expr });
                        try self.pushFmt(sb, binding.line, "    {s}.addEventListener(\"input\", function(e) {{ {s} = e.target.value; update(); }});\n", .{ el_var, target_expr });
                    } else if (std.mem.eql(u8, binding.property, "checked")) {
                        try self.pushFmt(sb, binding.line, "    {s}.checked = Boolean({s});\n", .{ el_var, target_expr });
                        try self.pushFmt(sb, binding.line, "    subscribe(() => {{ {s}.checked = Boolean({s}); }});\n", .{ el_var, target_expr });
                        try self.pushFmt(sb, binding.line, "    {s}.addEventListener(\"change\", function(e) {{ {s} = e.target.checked; update(); }});\n", .{ el_var, target_expr });
                    }
                }

                for (node.events) |event| {
                    const raw_trim = trimAscii(event.expression);
                    var mod_prefix: std.ArrayList(u8) = .empty;
                    var is_once = false;
                    for (event.modifiers) |m| {
                        if (std.mem.eql(u8, m, "preventDefault")) {
                            try mod_prefix.appendSlice(self.alloc, "event.preventDefault(); ");
                        } else if (std.mem.eql(u8, m, "stopPropagation")) {
                            try mod_prefix.appendSlice(self.alloc, "event.stopPropagation(); ");
                        } else if (std.mem.eql(u8, m, "once")) {
                            is_once = true;
                        }
                    }

                    const formatted_base: []const u8 = if (self.rpc_funcs.contains(raw_trim))
                        try std.fmt.allocPrint(self.alloc, "await {s}()", .{raw_trim})
                    else if (self.client_funcs.get(raw_trim)) |pass_ev|
                        if (pass_ev)
                            try std.fmt.allocPrint(self.alloc, "{s}(event)", .{raw_trim})
                        else
                            try std.fmt.allocPrint(self.alloc, "{s}()", .{raw_trim})
                    else blk: {
                        const f = try self.formatExpr(event.expression);
                        var first_word_end: usize = 0;
                        while (first_word_end < raw_trim.len and !isWs(raw_trim[first_word_end])) first_word_end += 1;
                        const after_fw = std.mem.trimStart(u8, raw_trim[first_word_end..], " \t\r\n");
                        const is_arrow = (std.mem.startsWith(u8, raw_trim, "(") and std.mem.find(u8, raw_trim, "=>") != null) or
                            (first_word_end > 0 and std.mem.startsWith(u8, after_fw, "=>"));
                        const awaited = try rewriteRpcCallsWithAwait(self.alloc, f, &self.rpc_funcs);
                        if (is_arrow) {
                            const has_aw = std.mem.find(u8, awaited, "await ") != null;
                            const is_asy = std.mem.startsWith(u8, std.mem.trimStart(u8, awaited, " \t"), "async ");
                            if (has_aw and !is_asy) {
                                break :blk try std.fmt.allocPrint(self.alloc, "await (async {s})(event)", .{awaited});
                            } else if (has_aw) {
                                break :blk try std.fmt.allocPrint(self.alloc, "await ({s})(event)", .{awaited});
                            } else {
                                break :blk try std.fmt.allocPrint(self.alloc, "({s})(event)", .{awaited});
                            }
                        }
                        break :blk awaited;
                    };

                    const async_kw: []const u8 = if (std.mem.find(u8, formatted_base, "await ") != null) "async " else "";
                    const opts_arg: []const u8 = if (is_once) ", { once: true }" else "";
                    try self.pushFmt(
                        sb,
                        event.line,
                        "    {s}.addEventListener(\"{s}\", {s}function(event) {{ {s}{s}; update(); }}{s});\n",
                        .{ el_var, event.event_name, async_kw, mod_prefix.items, formatted_base, opts_arg },
                    );
                }

                for (node.children) |child| {
                    const child_var = try self.emitNode(sb, &child);
                    try self.pushFmt(sb, child.line, "    {s}.appendChild({s});\n", .{ el_var, child_var });
                }

                for (node.actions) |act| {
                    const act_var = try self.nextVar("__act");
                    const param_expr = if (act.param) |p| try self.formatExpr(p) else "undefined";
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = typeof {s} === \"function\" ? {s}({s}, {s}) : null;\n", .{
                        act_var, act.name, act.name, el_var, param_expr,
                    }), act.line);
                    if (act.param != null) {
                        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    subscribe(function() {{ if ({s} && typeof {s}.update === \"function\") {s}.update({s}); }});\n", .{
                            act_var, act_var, act_var, param_expr,
                        }), act.line);
                    }
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    __on_scope_cleanup(function() {{ if ({s} && typeof {s}.destroy === \"function\") {s}.destroy(); }});\n", .{
                        act_var, act_var, act_var,
                    }), act.line);
                }

                for (node.transitions) |tr| {
                    const opts_expr = if (tr.params) |p| try self.formatExpr(p) else "null";
                    const k_esc = try escapeJsString(self.alloc, tr.kind);
                    const d_esc = try escapeJsString(self.alloc, tr.direction);
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}.setAttribute(\"data-zvelte-transition\", \"{s}\");\n", .{ el_var, k_esc }), tr.line);
                    if (!std.mem.eql(u8, tr.direction, "out")) {
                        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    __zvelte_transition({s}, \"{s}\", \"in\", {s});\n", .{ el_var, k_esc, opts_expr }), tr.line);
                    }
                    if (std.mem.eql(u8, tr.direction, "out") or std.mem.eql(u8, tr.direction, "both")) {
                        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    __on_scope_cleanup(function() {{ __zvelte_transition({s}, \"{s}\", \"{s}\", {s}); }});\n", .{
                            el_var, k_esc, d_esc, opts_expr,
                        }), tr.line);
                    }
                }
                return el_var;
            },
            .text => {
                const txt_var = try self.nextVar("txt");
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = document.createTextNode(\"{s}\");\n", .{
                    txt_var, try escapeJsString(self.alloc, node.content),
                }), node.line);
                return txt_var;
            },
            .dynamic_text => {
                const dyn_var = try self.nextVar("txt_dyn");
                const formatted = try self.formatExpr(node.content);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = document.createTextNode(\"\");\n", .{dyn_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    __setNodeText({s}, {s});\n", .{ dyn_var, formatted }), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    subscribe(() => {{ __setNodeText({s}, {s}); }});\n", .{ dyn_var, formatted }), node.line);
                return dyn_var;
            },
            .if_block => {
                const if_cont = try self.nextVar("if_cont");
                const scope_var = try self.nextVar("__scope");
                const render_fn = try self.nextVar("__render_if");
                const prev_scope = try self.nextVar("__prev_scope");
                const cond_expr = try self.formatExpr(node.condition orelse "true");

                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = document.createElement(\"span\");\n", .{if_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}.style.display = \"contents\";\n", .{if_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = __curr_scope + \"/if_\" + (++__scope_seq);\n", .{scope_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    function {s}() {{\n", .{render_fn}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __clear_scope({s});\n", .{scope_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      const {s} = __curr_scope;\n", .{prev_scope}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __curr_scope = {s};\n", .{scope_var}), node.line);
                try self.pushJs(sb, "      try {\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      {s}.innerHTML = \"\";\n", .{if_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      if ({s}) {{\n", .{cond_expr}), node.line);
                for (node.consequent) |child| {
                    const cv = try self.emitNode(sb, &child);
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.appendChild({s});\n", .{ if_cont, cv }), child.line);
                }
                if (node.alternate.len > 0) {
                    try self.pushJs(sb, "      } else {\n", node.line);
                    for (node.alternate) |child| {
                        const cv = try self.emitNode(sb, &child);
                        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.appendChild({s});\n", .{ if_cont, cv }), child.line);
                    }
                }
                try self.pushJs(sb, "      }\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      }} finally {{ __curr_scope = {s}; }}\n", .{prev_scope}), node.line);
                try self.pushJs(sb, "    }\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}();\n", .{render_fn}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    subscribe({s});\n", .{render_fn}), node.line);
                return if_cont;
            },
            .each_block => {
                const each_cont = try self.nextVar("each_cont");
                const scope_var = try self.nextVar("__scope");
                const render_fn = try self.nextVar("__render_each");
                const prev_scope = try self.nextVar("__prev_scope");
                const col_expr = try self.formatExpr(node.collection orelse "[]");
                const item_name = node.item_name orelse "item";

                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = document.createElement(\"span\");\n", .{each_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}.style.display = \"contents\";\n", .{each_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = __curr_scope + \"/each_\" + (++__scope_seq);\n", .{scope_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    function {s}() {{\n", .{render_fn}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __clear_scope({s});\n", .{scope_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      const {s} = __curr_scope;\n", .{prev_scope}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __curr_scope = {s};\n", .{scope_var}), node.line);
                try self.pushJs(sb, "      try {\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      {s}.innerHTML = \"\";\n", .{each_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      const __list = {s} || [];\n", .{col_expr}), node.line);
                try self.pushJs(sb, "      for (let __idx = 0; __idx < __list.length; __idx++) {\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        const {s} = __list[__idx];\n", .{item_name}), node.line);
                if (node.index_name) |idx_name| {
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        const {s} = __idx;\n", .{idx_name}), node.line);
                }

                try self.local_vars.append(self.alloc, item_name);
                if (node.index_name) |idx_name| try self.local_vars.append(self.alloc, idx_name);
                for (node.children) |child| {
                    const cv = try self.emitNode(sb, &child);
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.appendChild({s});\n", .{ each_cont, cv }), child.line);
                }
                if (node.index_name != null) _ = self.local_vars.pop();
                _ = self.local_vars.pop();

                try self.pushJs(sb, "      }\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      }} finally {{ __curr_scope = {s}; }}\n", .{prev_scope}), node.line);
                try self.pushJs(sb, "    }\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}();\n", .{render_fn}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    subscribe({s});\n", .{render_fn}), node.line);
                return each_cont;
            },
            .slot => {
                const slot_var = try self.nextVar("slot_cont");
                const sname = if (node.content.len == 0) "default" else node.content;
                const s_esc = try escapeJsString(self.alloc, sname);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = document.createElement(\"span\");\n", .{slot_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}.style.display = \"contents\";\n", .{slot_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    if (__slots && __slots[\"{s}\"]) {{\n", .{s_esc}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __slots[\"{s}\"]({s});\n", .{ s_esc, slot_var }), node.line);
                if (node.children.len > 0) {
                    try self.pushJs(sb, "    } else {\n", node.line);
                    for (node.children) |child| {
                        const cv = try self.emitNode(sb, &child);
                        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      {s}.appendChild({s});\n", .{ slot_var, cv }), child.line);
                    }
                }
                try self.pushJs(sb, "    }\n", node.line);
                return slot_var;
            },
            .raw_html => {
                const html_cont = try self.nextVar("html_cont");
                const formatted = try self.formatExpr(node.content);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = document.createElement(\"span\");\n", .{html_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}.style.display = \"contents\";\n", .{html_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}.innerHTML = __sanitizeHtml({s});\n", .{ html_cont, formatted }), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    subscribe(() => {{ {s}.innerHTML = __sanitizeHtml({s}); }});\n", .{ html_cont, formatted }), node.line);
                return html_cont;
            },
            .await_block => {
                const await_cont = try self.nextVar("await_cont");
                const scope_var = try self.nextVar("__scope");
                const tok_var = try self.nextVar("__await_tok");
                const has_var = try self.nextVar("__await_has");
                const last_var = try self.nextVar("__await_last");
                const check_fn = try self.nextVar("__check_await");
                const prev_scope = try self.nextVar("__prev_scope");

                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = document.createElement(\"span\");\n", .{await_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    {s}.style.display = \"contents\";\n", .{await_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = __curr_scope + \"/await_\" + (++__scope_seq);\n", .{scope_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    let {s} = 0;\n", .{tok_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    let {s} = false;\n", .{has_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    let {s} = undefined;\n", .{last_var}), node.line);

                const formatted_prom = try self.formatExpr(node.await_expr orelse "Promise.resolve(undefined)");
                const val_ident = node.then_binding orelse "__await_val";
                const err_ident = node.catch_binding orelse "__await_err";

                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    function {s}_render_then(__resolved_val) {{\n", .{check_fn}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __clear_scope({s});\n", .{scope_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      const {s} = __curr_scope;\n", .{prev_scope}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __curr_scope = {s};\n", .{scope_var}), node.line);
                try self.pushJs(sb, "      try {\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.innerHTML = \"\";\n", .{await_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        const {s} = __resolved_val;\n", .{val_ident}), node.line);
                try self.local_vars.append(self.alloc, val_ident);
                for (node.consequent) |child| {
                    const cv = try self.emitNode(sb, &child);
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.appendChild({s});\n", .{ await_cont, cv }), child.line);
                }
                _ = self.local_vars.pop();
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      }} finally {{ __curr_scope = {s}; }}\n", .{prev_scope}), node.line);
                try self.pushJs(sb, "    }\n", node.line);

                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    function {s}_render_catch(__rejected_err) {{\n", .{check_fn}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __clear_scope({s});\n", .{scope_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      const {s} = __curr_scope;\n", .{prev_scope}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __curr_scope = {s};\n", .{scope_var}), node.line);
                try self.pushJs(sb, "      try {\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.innerHTML = \"\";\n", .{await_cont}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        const {s} = __rejected_err;\n", .{err_ident}), node.line);
                try self.local_vars.append(self.alloc, err_ident);
                for (node.alternate) |child| {
                    const cv = try self.emitNode(sb, &child);
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.appendChild({s});\n", .{ await_cont, cv }), child.line);
                }
                _ = self.local_vars.pop();
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      }} finally {{ __curr_scope = {s}; }}\n", .{prev_scope}), node.line);
                try self.pushJs(sb, "    }\n", node.line);

                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    function {s}_render_pending() {{\n", .{check_fn}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __clear_scope({s});\n", .{scope_var}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      const {s} = __curr_scope;\n", .{prev_scope}), node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      __curr_scope = {s};\n", .{scope_var}), node.line);
                try self.pushJs(sb, "      try {\n", node.line);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.innerHTML = \"\";\n", .{await_cont}), node.line);
                for (node.children) |child| {
                    const cv = try self.emitNode(sb, &child);
                    try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        {s}.appendChild({s});\n", .{ await_cont, cv }), child.line);
                }
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      }} finally {{ __curr_scope = {s}; }}\n", .{prev_scope}), node.line);
                try self.pushJs(sb, "    }\n", node.line);

                const body = try std.fmt.allocPrint(self.alloc,
                    \\    function {s}() {{
                    \\      const __next = {s};
                    \\      if ({s} && __next === {s}) return;
                    \\      {s} = true;
                    \\      {s} = __next;
                    \\      const __my_tok = ++{s};
                    \\      if (__next && typeof __next.then === "function") {{
                    \\        {s}_render_pending();
                    \\        __next.then(
                    \\          function(__v) {{ if (__my_tok === {s}) {s}_render_then(__v); }},
                    \\          function(__e) {{ if (__my_tok === {s}) {s}_render_catch(__e); }}
                    \\        );
                    \\      }} else {{
                    \\        {s}_render_then(__next);
                    \\      }}
                    \\    }}
                    \\    {s}();
                    \\    subscribe({s});
                    \\
                , .{ check_fn, formatted_prom, has_var, last_var, has_var, last_var, tok_var, check_fn, tok_var, check_fn, tok_var, check_fn, check_fn, check_fn, check_fn });
                try self.pushJs(sb, body, node.line);
                return await_cont;
            },
        }
    }

    fn emitComponentInstance(
        self: *JsCodegen,
        sb: *std.ArrayList(u8),
        node: *const ast.Node,
        comp_id: usize,
    ) error{OutOfMemory}![]const u8 {
        const inst_var = try self.nextVar("comp");
        const props_var = try self.nextVar("props");
        const slots_var = try self.nextVar("slots");
        const binds_var = try self.nextVar("binds");

        var named_slots = std.StringHashMap(std.ArrayList(ast.Node)).init(self.alloc);
        var slot_keys: std.ArrayList([]const u8) = .empty;
        for (node.children) |child| {
            var sname: []const u8 = "default";
            for (child.attributes) |a| {
                if (std.mem.eql(u8, a.name, "slot")) {
                    sname = a.value;
                    break;
                }
            }
            if (named_slots.getPtr(sname)) |list| {
                try list.append(self.alloc, child);
            } else {
                var list: std.ArrayList(ast.Node) = .empty;
                try list.append(self.alloc, child);
                try named_slots.put(sname, list);
                try slot_keys.append(self.alloc, sname);
            }
        }
        std.mem.sort([]const u8, slot_keys.items, {}, struct {
            fn lt(_: void, a: []const u8, b: []const u8) bool {
                return std.mem.order(u8, a, b) == .lt;
            }
        }.lt);

        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = {{\n", .{props_var}), node.line);
        var reactive_props: std.ArrayList(struct { name: []const u8, expr: []const u8 }) = .empty;
        for (node.attributes) |attr| {
            if (std.mem.eql(u8, attr.name, "slot")) continue;
            const pname = try escapeJsString(self.alloc, attr.name);
            if (attr.value.len >= 2 and attr.value[0] == '{' and attr.value[attr.value.len - 1] == '}') {
                const expr = attr.value[1 .. attr.value.len - 1];
                const formatted = try self.formatExpr(expr);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      \"{s}\": {s},\n", .{ pname, formatted }), node.line);
                try reactive_props.append(self.alloc, .{ .name = pname, .expr = formatted });
            } else if (attr.value.len == 0) {
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      \"{s}\": true,\n", .{pname}), node.line);
            } else {
                const val_esc = try escapeJsString(self.alloc, attr.value);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      \"{s}\": \"{s}\",\n", .{ pname, val_esc }), node.line);
            }
        }
        try self.pushJs(sb, "    };\n", node.line);

        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = {{\n", .{binds_var}), node.line);
        var bound_props: std.ArrayList(struct { name: []const u8, expr: []const u8 }) = .empty;
        for (node.bindings) |binding| {
            const var_name = binding.variable;
            var is_local = false;
            for (self.local_vars.items) |lv| {
                if (std.mem.eql(u8, lv, var_name)) {
                    is_local = true;
                    break;
                }
            }
            var is_sp = false;
            if (!is_local) {
                for (self.component.states) |s| {
                    if (std.mem.eql(u8, s.name, var_name)) {
                        is_sp = true;
                        break;
                    }
                }
                if (!is_sp) {
                    for (self.component.props) |p| {
                        if (std.mem.eql(u8, p.name, var_name)) {
                            is_sp = true;
                            break;
                        }
                    }
                }
            }
            const target_expr = if (is_sp) try std.fmt.allocPrint(self.alloc, "state.{s}", .{var_name}) else var_name;
            const bprop = try escapeJsString(self.alloc, binding.property);
            try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      \"{s}\": {{ get: function() {{ return {s}; }}, set: function(__v) {{ if ({s} !== __v) {{ {s} = __v; update(); }} }} }},\n", .{
                bprop, target_expr, target_expr, target_expr,
            }), binding.line);
            try bound_props.append(self.alloc, .{ .name = bprop, .expr = target_expr });
        }
        try self.pushJs(sb, "    };\n", node.line);

        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = {{\n", .{slots_var}), node.line);
        for (slot_keys.items) |sname| {
            const children = named_slots.get(sname).?;
            try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "      \"{s}\": function(__slot_target) {{\n", .{try escapeJsString(self.alloc, sname)}), node.line);
            for (children.items) |c| {
                const cv = try self.emitNode(sb, &c);
                try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "        __slot_target.appendChild({s});\n", .{cv}), c.line);
            }
            try self.pushJs(sb, "      },\n", node.line);
        }
        try self.pushJs(sb, "    };\n", node.line);

        const fn_name = try std.fmt.allocPrint(self.alloc, "__comp_{d}", .{comp_id});
        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    const {s} = {s}({s}, {s}, {s});\n", .{ inst_var, fn_name, props_var, slots_var, binds_var }), node.line);
        try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    __on_scope_cleanup(function() {{ if ({s} && {s}.destroy) {s}.destroy(); }});\n", .{ inst_var, inst_var, inst_var }), node.line);

        for (reactive_props.items) |rp| {
            try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    subscribe(function() {{ {s}.setProp(\"{s}\", {s}); }});\n", .{ inst_var, rp.name, rp.expr }), node.line);
        }
        for (bound_props.items) |bp| {
            try self.pushJs(sb, try std.fmt.allocPrint(self.alloc, "    subscribe(function() {{ {s}.setProp(\"{s}\", {s}); }});\n", .{ inst_var, bp.name, bp.expr }), node.line);
        }
        return try std.fmt.allocPrint(self.alloc, "{s}.el", .{inst_var});
    }

    fn emitChildComponentFactory(
        self: *JsCodegen,
        comp_id: usize,
        scope_attr_opt: ?[]const u8,
        src_idx: usize,
    ) !struct { js: []const u8, mappings: []const components.LineMapping } {
        try self.prepareLookups();
        self.src_idx = src_idx;
        self.scope_attr = scope_attr_opt;
        self.line_mappings.clearRetainingCapacity();
        var sb: std.ArrayList(u8) = .empty;

        const head = try std.fmt.allocPrint(self.alloc,
            \\  function __comp_{d}(__init_props, __slots, __bindings) {{
            \\    __init_props = __init_props || {{}};
            \\    __bindings = __bindings || {{}};
            \\    function __setNodeText(node, val) {{
            \\      if (val && typeof val.then === "function") {{
            \\        val.then(res => {{ node.data = res != null ? res : ""; }});
            \\      }} else {{
            \\        node.data = val != null ? val : "";
            \\      }}
            \\    }}
            \\    const __comp_root = document.createElement("span");
            \\    __comp_root.style.display = "contents";
            \\    const __cleanups = [];
            \\    const __mount_callbacks = [];
            \\    const __destroy_callbacks = [];
            \\    function onMount(fn) {{ __mount_callbacks.push(fn); }}
            \\    function onDestroy(fn) {{ __destroy_callbacks.push(fn); }}
            \\    function __on_scope_cleanup(fn) {{
            \\      __cleanups.push({{ fn: fn, scope: __curr_scope }});
            \\    }}
            \\    let subscribers = [];
            \\    let __curr_scope = "root";
            \\    let __scope_seq = 0;
            \\    let __updating = false;
            \\    let __syncing_props = false;
            \\    function $effect(fn) {{
            \\      let __c = null;
            \\      let __init_done = false;
            \\      const __run = function() {{
            \\        __init_done = true;
            \\        if (typeof __c === "function") {{ try {{ __c(); }} catch (_) {{}} }}
            \\        __c = fn();
            \\      }};
            \\      __on_scope_cleanup(function() {{
            \\        if (typeof __c === "function") {{ try {{ __c(); }} catch (_) {{}} }}
            \\        __c = null;
            \\      }});
            \\      subscribe(__run);
            \\      if (__root_mounted) __schedule_mount(function() {{ if (!__init_done) __run(); }});
            \\    }}
            \\    const state = {{
            \\
        , .{comp_id});
        try self.pushJs(&sb, head, null);

        for (self.component.states) |st| {
            try self.pushFmt(&sb, st.line, "      {s}: {s},\n", .{ st.name, st.initial_value });
        }
        for (self.component.props) |prop| {
            const def = prop.default_value orelse "undefined";
            try self.pushFmt(
                &sb,
                prop.line,
                "      {s}: (__bindings[\"{s}\"] ? __bindings[\"{s}\"].get() : (__init_props[\"{s}\"] !== undefined ? __init_props[\"{s}\"] : {s})),\n",
                .{ prop.name, prop.name, prop.name, prop.name, prop.name, def },
            );
        }
        for (self.component.derived) |der| {
            if (!self.state_prop_names.contains(der.name)) {
                try self.pushFmt(&sb, der.line, "      {s}: null,\n", .{der.name});
            }
        }

        try self.pushJs(&sb, "    };\n\n    function __recompute_derived() {\n", null);
        for (self.component.derived) |der| {
            const formatted = try self.formatExpr(der.expression);
            try self.pushFmt(&sb, der.line, "      state.{s} = {s};\n", .{ der.name, formatted });
        }

        try self.pushJs(&sb,
            \\    }
            \\    __recompute_derived();
            \\
            \\    function subscribe(fn) {
            \\      subscribers.push({ fn: fn, scope: __curr_scope });
            \\    }
            \\    function __clear_scope(prefix) {
            \\      for (let i = __cleanups.length - 1; i >= 0; i--) {
            \\        if (__cleanups[i].scope === prefix || __cleanups[i].scope.startsWith(prefix + "/")) {
            \\          try { __cleanups[i].fn(); } catch (_) {}
            \\          __cleanups.splice(i, 1);
            \\        }
            \\      }
            \\      subscribers = subscribers.filter(function(s) {
            \\        return s.scope !== prefix && !s.scope.startsWith(prefix + "/");
            \\      });
            \\    }
            \\    function update() {
            \\      if (__updating) return;
            \\      __updating = true;
            \\      __recompute_derived();
            \\      try {
            \\        if (!__syncing_props) {
            \\          for (const __bk of Object.keys(__bindings)) {
            \\            if (Object.prototype.hasOwnProperty.call(state, __bk)) {
            \\              __bindings[__bk].set(state[__bk]);
            \\            }
            \\          }
            \\        }
            \\        const snapshot = subscribers.slice();
            \\        for (let i = 0; i < snapshot.length; i++) {
            \\          snapshot[i].fn();
            \\        }
            \\      } finally {
            \\        __updating = false;
            \\      }
            \\    }
            \\
            \\
        , null);

        for (self.component.scripts) |sc| {
            if (sc.lang == .js and sc.context == .client) {
                const compiled_client = try self.compileClientScript(sc.code);
                if (compiled_client.len > 0) {
                    try self.pushJs(&sb, "    // Component Client Script\n", sc.line);
                    var it = std.mem.splitScalar(u8, compiled_client, '\n');
                    var off: usize = 0;
                    while (it.next()) |cl| : (off += 1) {
                        try self.pushJs(&sb, try std.fmt.allocPrint(self.alloc, "    {s}\n", .{cl}), sc.line + off);
                    }
                }
            }
        }

        for (self.component.effects) |eff| {
            const formatted = try self.compileClientEffectBlock(eff.code);
            try self.pushJs(&sb, try std.fmt.allocPrint(self.alloc, "    $effect(function() {{\n{s}\n    }});\n", .{formatted}), eff.line);
        }

        for (self.component.root_nodes) |node| {
            const nv = try self.emitNode(sb_ptr(&sb), &node);
            try self.pushJs(&sb, try std.fmt.allocPrint(self.alloc, "    __comp_root.appendChild({s});\n", .{nv}), node.line);
        }

        try self.pushJs(&sb,
            \\    __schedule_mount(function() {
            \\      let __ran = false;
            \\      while (__mount_callbacks.length > 0) {
            \\        __ran = true;
            \\        const mf = __mount_callbacks.shift();
            \\        const cleanup = mf();
            \\        if (typeof cleanup === "function") __destroy_callbacks.push(cleanup);
            \\      }
            \\      if (__ran) update();
            \\    });
            \\    return {
            \\      el: __comp_root,
            \\      setProp: function(k, v) {
            \\        if (state[k] === v) return;
            \\        __syncing_props = true;
            \\        try {
            \\          state[k] = v;
            \\          update();
            \\        } finally {
            \\          __syncing_props = false;
            \\        }
            \\      },
            \\      destroy: function() {
            \\        while (__destroy_callbacks.length > 0) {
            \\          const df = __destroy_callbacks.pop();
            \\          try { df(); } catch (_) {}
            \\        }
            \\        __clear_scope("root");
            \\        subscribers = [];
            \\      }
            \\    };
            \\  }
            \\
            \\
        , null);

        return .{ .js = sb.items, .mappings = try self.alloc.dupe(components.LineMapping, self.line_mappings.items) };
    }

    inline fn sb_ptr(sb: *std.ArrayList(u8)) *std.ArrayList(u8) {
        return sb;
    }

    pub fn generateGraphBundle(
        alloc: std.mem.Allocator,
        project_name: []const u8,
        graph: *const components.ResolvedComponentGraph,
        styles: *const uno.UnifiedCssOutput,
        unocss_cfg: *const cfg_types.UnoCssConfig,
        minify: bool,
        emit_source_map: bool,
    ) !CodegenOutput {
        return generateGraphBundleWithWasm(alloc, project_name, graph, styles, unocss_cfg, minify, emit_source_map, "");
    }

    pub fn generateGraphBundleWithWasm(
        alloc: std.mem.Allocator,
        project_name: []const u8,
        graph: *const components.ResolvedComponentGraph,
        styles: *const uno.UnifiedCssOutput,
        unocss_cfg: *const cfg_types.UnoCssConfig,
        minify: bool,
        emit_source_map: bool,
        wasm_bridge_js: []const u8,
    ) !CodegenOutput {
        const expand_groups = unocss_cfg.enabled and !std.mem.eql(u8, unocss_cfg.mode, "off") and unocss_cfg.variant_group;
        const root_loaded = &graph.components[0];

        var all_py: std.ArrayList([]const u8) = .empty;
        var all_rs: std.ArrayList([]const u8) = .empty;
        for (graph.components) |comp_entry| {
            for (comp_entry.component.scripts) |s| {
                if (s.lang == .python and s.context == .server) {
                    try all_py.append(alloc, s.code);
                } else if (s.lang == .rust and s.context == .native) {
                    try all_rs.append(alloc, s.code);
                }
            }
        }

        var root_gen = JsCodegen.init(alloc, &root_loaded.component, project_name);
        root_gen.expand_variant_groups = expand_groups;
        root_gen.component_map = root_loaded.child_imports;
        root_gen.extra_rpc_python = all_py.items;
        root_gen.extra_rpc_rust = all_rs.items;
        root_gen.extra_wasm_bridge = wasm_bridge_js;
        if (trimAscii(root_loaded.component.styles).len > 0) {
            root_gen.scope_attr = root_loaded.scope_attr;
        }

        const html = try root_gen.generateHtmlWithCss(
            styles.base_css,
            styles.processed_custom_style,
            styles.utilities_css,
        );

        var full_js_buf: std.ArrayList(u8) = .empty;
        try full_js_buf.appendSlice(alloc, try root_gen.generateJs());
        var full_mappings: std.ArrayList(components.LineMapping) = .empty;
        try full_mappings.appendSlice(alloc, root_gen.line_mappings.items);

        if (graph.components.len > 1) {
            const closing_marker = "})();\n";
            if (std.mem.findLast(u8, full_js_buf.items, closing_marker)) |pos| {
                var removed_tail_lines: usize = 0;
                for (full_js_buf.items[pos..]) |b| {
                    if (b == '\n') removed_tail_lines += 1;
                }
                full_js_buf.shrinkRetainingCapacity(pos);
                const keep_maps = if (full_mappings.items.len >= removed_tail_lines)
                    full_mappings.items.len - removed_tail_lines
                else
                    0;
                full_mappings.shrinkRetainingCapacity(keep_maps);

                var factories_js: std.ArrayList(u8) = .empty;
                var factories_map: std.ArrayList(components.LineMapping) = .empty;

                for (graph.components[1..], 1..) |child, idx| {
                    var child_gen = JsCodegen.init(alloc, &child.component, project_name);
                    child_gen.expand_variant_groups = expand_groups;
                    child_gen.component_map = child.child_imports;
                    child_gen.extra_rpc_python = all_py.items;
                    child_gen.extra_rpc_rust = all_rs.items;
                    const child_scope: ?[]const u8 = if (trimAscii(child.component.styles).len > 0) child.scope_attr else null;
                    const c_out = try child_gen.emitChildComponentFactory(idx, child_scope, idx);
                    try factories_js.appendSlice(alloc, c_out.js);
                    try factories_map.appendSlice(alloc, c_out.mappings);
                }

                try full_js_buf.appendSlice(alloc, factories_js.items);
                try full_mappings.appendSlice(alloc, factories_map.items);
                try full_js_buf.appendSlice(alloc, "})();\n");
                try full_mappings.append(alloc, null);
            }
        }

        var final_html = html;
        var final_js = full_js_buf.items;
        var final_mappings = full_mappings.items;

        if (minify) {
            final_html = try minifyHtmlAndCss(alloc, html);
            var min_js: std.ArrayList(u8) = .empty;
            var m_maps: std.ArrayList(components.LineMapping) = .empty;
            try min_js.ensureTotalCapacity(alloc, full_js_buf.items.len);
            try m_maps.ensureTotalCapacity(alloc, full_mappings.items.len);
            var lines = std.mem.splitScalar(u8, full_js_buf.items, '\n');
            var lidx: usize = 0;
            var first = true;
            while (lines.next()) |raw_line| : (lidx += 1) {
                const t = trimAscii(raw_line);
                if (t.len == 0 or (std.mem.startsWith(u8, t, "//") and !std.mem.startsWith(u8, t, "//# sourceMappingURL="))) {
                    continue;
                }
                if (!first) try min_js.append(alloc, '\n');
                first = false;
                try min_js.appendSlice(alloc, t);
                const m: components.LineMapping = if (lidx < full_mappings.items.len) full_mappings.items[lidx] else null;
                try m_maps.append(alloc, m);
            }
            final_js = min_js.items;
            final_mappings = m_maps.items;
        }

        if (emit_source_map) {
            var js_with_url: std.ArrayList(u8) = .empty;
            try js_with_url.ensureTotalCapacity(alloc, final_js.len + 36);
            try js_with_url.appendSlice(alloc, final_js);
            if (!std.mem.endsWith(u8, final_js, "\n")) try js_with_url.append(alloc, '\n');
            try js_with_url.appendSlice(alloc, "//# sourceMappingURL=app.js.map\n");

            const sources = try alloc.alloc([]const u8, graph.components.len);
            const contents = try alloc.alloc([]const u8, graph.components.len);
            for (graph.components, 0..) |c, i| {
                sources[i] = c.rel_path;
                contents[i] = c.source_text;
            }
            const map_json = try components.SourceMapBuilder.build(alloc, "app.js", sources, contents, final_mappings);
            return .{
                .html = final_html,
                .js = js_with_url.items,
                .source_map = map_json,
            };
        }

        return .{
            .html = final_html,
            .js = final_js,
            .source_map = null,
        };
    }

    pub fn generateWithPrebuiltStyles(
        self: *JsCodegen,
        styles: *const uno.UnifiedCssOutput,
        unocss_cfg: *const cfg_types.UnoCssConfig,
    ) !CodegenOutput {
        self.expand_variant_groups = unocss_cfg.enabled and !std.mem.eql(u8, unocss_cfg.mode, "off") and unocss_cfg.variant_group;
        var scoped_custom = styles.processed_custom_style;
        if (trimAscii(self.component.styles).len > 0) {
            const sa = self.scope_attr orelse try components.computeScopeAttr(self.alloc, self.project_name);
            self.scope_attr = sa;
            scoped_custom = try components.scopeComponentCss(self.alloc, styles.processed_custom_style, sa);
        }
        const html = try self.generateHtmlWithCss(styles.base_css, scoped_custom, styles.utilities_css);
        const js = try self.generateJs();
        return .{ .html = html, .js = js, .source_map = null };
    }
};

test "JsCodegen generates reactive runtime, safeUrl, transitions, and source map" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    const parser = @import("../source/parser.zig");
    const comp = try parser.parseComponent(alloc,
        \\<script>
        \\let n = 2;
        \\$: dbl = n * 2;
        \\</script>
        \\<a href="javascript:alert(1)" in:fade>{dbl}</a>
    );
    const graph = try components.ResolvedComponentGraph.fromSingle(alloc, comp, "demo");
    const styles = uno.UnifiedCssOutput{
        .processed_custom_style = "",
        .base_css = "",
        .utilities_css = "",
        .tailwind_utilities = 0,
        .unocss_rules = 0,
    };
    const uno_cfg = cfg_types.UnoCssConfig{};
    const out = try JsCodegen.generateGraphBundle(alloc, "demo", &graph, &styles, &uno_cfg, false, true);
    try std.testing.expect(std.mem.find(u8, out.js, "#blocked") != null);
    try std.testing.expect(std.mem.find(u8, out.js, "__zvelte_transition") != null);
    try std.testing.expect(std.mem.find(u8, out.js, "//# sourceMappingURL=app.js.map") != null);
    try std.testing.expect(out.source_map != null);
}
