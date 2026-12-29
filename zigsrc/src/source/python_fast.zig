//! A bounded grammar for common UI scripts. Field names mirror CPython's AST
//! so both paths share validation and emission. Unsupported tokens, partial
//! parses, deep nesting and scratch exhaustion all defer to the full parser.
const std = @import("std");
const S = []const u8;
const A = std.mem.Allocator;
const E = error{ Fallback, OutOfMemory };
const fallback = error.Fallback;
const Nodes = std.ArrayList(*Node);
fn eq(a: S, b: S) bool {
    return std.mem.eql(u8, a, b);
}
const Field = struct { key: S, value: union(enum) { one: *Node, many: []const *Node } };
var missing = Node{ .tag = "NoneType" };
pub const Node = struct {
    tag: S,
    fields: []const Field = &.{},
    data: S = "",
    value: i64 = 0,

    pub fn get(n: *Node, key: S) *Node {
        for (n.fields) |f| if (eq(key, f.key) and f.value == .one) return f.value.one;
        return &missing;
    }
    pub fn list(n: *Node, key: S) []const *Node {
        for (n.fields) |f| if (eq(key, f.key) and f.value == .many) return f.value.many;
        return &.{};
    }
    pub fn kind(n: *Node) S {
        return n.tag;
    }
    pub fn is(n: *Node, tag: S) bool {
        return eq(n.tag, tag);
    }
    pub fn none(n: *Node) bool {
        return n == &missing;
    }
    pub fn text(n: *Node) S {
        return n.data;
    }
    pub fn str(n: *Node, key: S) S {
        return n.get(key).text();
    }
    pub fn id(n: *Node) S {
        return n.str("id");
    }
    pub fn number(n: *Node) bool {
        return n.is("Constant") and n.get("value").is("int");
    }
    pub fn integer(n: *Node) i64 {
        return n.value;
    }
    pub fn float(_: *Node) f64 {
        unreachable;
    } // floats require CPython
    pub fn target(n: *Node) ?*Node {
        return if (n.is("Assign")) n.list("targets")[0] else null;
    }
};
const Parser = struct {
    a: A,
    rest: S,
    depth: u8 = 0,

    fn node(p: *Parser, tag: S, args: anytype) E!*Node {
        const info = @typeInfo(@TypeOf(args)).@"struct".field_names;
        const fields = try p.a.alloc(Field, info.len);
        inline for (info, 0..) |f, i| {
            const v = @field(args, f);
            fields[i] = .{ .key = f, .value = if (@TypeOf(v) == *Node) .{ .one = v } else .{ .many = v } };
        }
        const n = try p.a.create(Node);
        n.* = .{ .tag = tag, .fields = fields };
        return n;
    }
    fn string(p: *Parser, s: S) E!*Node {
        const n = try p.node("str", .{});
        n.data = s;
        return n;
    }
    fn int(p: *Parser, tag: S, v: i64) E!*Node {
        const n = try p.node(tag, .{});
        n.value = v;
        return n;
    }
    fn take(p: *Parser, token: S) bool {
        if (!std.mem.startsWith(u8, p.rest, token)) return false;
        p.rest = std.mem.trimStart(u8, p.rest[token.len..], " \t");
        return true;
    }
    fn expect(p: *Parser, token: S) E!void {
        if (!p.take(token)) return fallback;
    }
    fn word(p: *Parser) E!S {
        const s = p.rest;
        if (s.len == 0 or (!std.ascii.isAlphabetic(s[0]) and s[0] != '_')) return fallback;
        var end: usize = 1;
        while (end < s.len and (std.ascii.isAlphanumeric(s[end]) or s[end] == '_')) end += 1;
        p.rest = std.mem.trimStart(u8, s[end..], " \t");
        return s[0..end];
    }
    fn name(s: S) E!S {
        var keywords = std.mem.tokenizeScalar(u8, "False None True and as assert async await break class continue def del elif else except finally for from global if import in is lambda nonlocal not or pass raise return try while with yield", ' ');
        while (keywords.next()) |kw| if (eq(kw, s)) return fallback;
        return s;
    }
    fn sequence(p: *Parser, end: S, params: bool) E![]const *Node {
        var items: Nodes = .empty;
        while (!p.take(end)) {
            const item = if (params) try p.node("arg", .{ .arg = try p.string(try name(try p.word())) }) else try p.expr(0);
            try items.append(p.a, item);
            if (p.take(end)) break;
            try p.expect(",");
        }
        return items.items;
    }
    fn atom(p: *Parser) E!*Node {
        const s = p.rest;
        if (s.len == 0) return fallback;
        if (s[0] == '"' or s[0] == '\'') {
            const end = std.mem.findScalarPos(u8, s, 1, s[0]) orelse return fallback;
            for (s[1..end]) |ch| if (ch == '\\' or !std.ascii.isPrint(ch)) return fallback;
            p.rest = std.mem.trimStart(u8, s[end + 1 ..], " \t");
            return p.node("Constant", .{ .value = try p.string(s[1..end]) });
        }
        if (std.ascii.isDigit(s[0])) {
            var end: usize = 1;
            while (end < s.len and std.ascii.isDigit(s[end])) end += 1;
            if ((end > 1 and s[0] == '0') or (end < s.len and s[end] == '.')) return fallback;
            const v = std.fmt.parseInt(i64, s[0..end], 10) catch return fallback;
            p.rest = std.mem.trimStart(u8, s[end..], " \t");
            return p.node("Constant", .{ .value = try p.int("int", v) });
        }
        if (p.take("[")) return p.node("List", .{ .elts = try p.sequence("]", false) });
        if (p.take("(")) {
            const inner = try p.expr(0);
            try p.expect(")");
            return inner;
        }
        const id = try p.word();
        if (eq(id, "None")) return p.node("Constant", .{ .value = &missing });
        if (eq(id, "True") or eq(id, "False")) return p.node("Constant", .{ .value = try p.int("bool", @intFromBool(eq(id, "True"))) });
        return p.node("Name", .{ .id = try p.string(try name(id)) });
    }
    fn expr(p: *Parser, min: u8) E!*Node {
        if (p.depth >= 32) return fallback;
        p.depth += 1;
        defer p.depth -= 1;
        var x = try p.atom();
        while (p.rest.len != 0) {
            if (p.take(".")) {
                x = try p.node("Attribute", .{ .value = x, .attr = try p.string(try name(try p.word())) });
            } else if (p.take("(")) {
                x = try p.node("Call", .{ .func = x, .args = try p.sequence(")", false) });
            } else if (p.take("[")) {
                const k = if (p.take(":")) try p.node("Slice", .{}) else try p.expr(0);
                try p.expect("]");
                x = try p.node("Subscript", .{ .value = x, .slice = k });
            } else {
                const op = operator(p.rest[0]) orelse break;
                const prec: u8 = if (p.rest[0] == '+' or p.rest[0] == '-') 1 else 2;
                if (prec < min or (p.rest.len >= 2 and p.rest[1] == '=')) break;
                _ = p.take(p.rest[0..1]);
                x = try p.node("BinOp", .{ .left = x, .op = try p.node(op, .{}), .right = try p.expr(prec + 1) });
            }
        }
        return x;
    }
    fn operator(ch: u8) ?S {
        return switch (ch) {
            '+' => "Add",
            '-' => "Sub",
            '*' => "Mult",
            '/' => "Div",
            '%' => "Mod",
            else => null,
        };
    }
    fn statement(p: *Parser, local: bool, line: usize) E!*Node {
        const pos = try p.int("int", @intCast(line));
        if (local and (eq(p.rest, "return") or std.mem.startsWith(u8, p.rest, "return "))) {
            _ = p.take("return");
            return p.node("Return", .{ .value = if (p.rest.len == 0) &missing else try p.expr(0) });
        }
        const lhs = try p.expr(0);
        if (lhs.is("Name") and p.take("=")) {
            const targets = try p.a.alloc(*Node, 1);
            targets[0] = lhs;
            return p.node("Assign", .{ .targets = targets, .value = try p.expr(0), .lineno = pos });
        }
        if (local and lhs.is("Name") and p.rest.len >= 2 and p.rest[1] == '=') {
            const op = operator(p.rest[0]) orelse return fallback;
            _ = p.take(p.rest[0..2]);
            return p.node("AugAssign", .{ .target = lhs, .op = try p.node(op, .{}), .value = try p.expr(0) });
        }
        if (local and lhs.is("Call")) return p.node("Expr", .{ .value = lhs });
        return fallback;
    }
    fn lineText(raw: S) E!S {
        const line = std.mem.trimEnd(u8, raw, " \t\r");
        if (std.mem.startsWith(u8, std.mem.trimStart(u8, line, " \t"), "#")) {
            // An encoding cookie can change how CPython reads the entire script.
            if (std.mem.find(u8, line, "coding") != null or std.mem.findScalar(u8, line, 0) != null or !std.unicode.utf8ValidateSlice(line)) return fallback;
            return "";
        }
        return line;
    }
    fn module(p: *Parser) E!*Node {
        var lines = std.mem.splitScalar(u8, p.rest, '\n');
        var body: Nodes = .empty;
        var line: usize = 0;
        while (lines.next()) |raw| {
            line += 1;
            p.rest = try lineText(raw);
            if (p.rest.len == 0) continue;
            if (p.take("def ")) {
                const pos = try p.int("int", @intCast(line));
                const func = try p.string(try name(try p.word()));
                try p.expect("(");
                const args = try p.node("arguments", .{ .args = try p.sequence(")", true) });
                try p.expect(":");
                if (p.rest.len != 0) return fallback;
                var stmts: Nodes = .empty;
                var indent: usize = 0;
                while (lines.peek()) |row| {
                    const text = std.mem.trimStart(u8, try lineText(row), " ");
                    if (text.len != 0 and row[0] != ' ') break;
                    _ = lines.next();
                    line += 1;
                    if (text.len == 0) continue;
                    const spaces = row.len - std.mem.trimStart(u8, row, " ").len;
                    if (indent != 0 and spaces != indent) return fallback;
                    indent = spaces;
                    p.rest = text;
                    try stmts.append(p.a, try p.statement(true, line));
                    if (p.rest.len != 0) return fallback;
                }
                if (stmts.items.len == 0) return fallback;
                try body.append(p.a, try p.node("FunctionDef", .{ .name = func, .args = args, .body = stmts.items, .lineno = pos }));
            } else {
                try body.append(p.a, try p.statement(false, line));
                if (p.rest.len != 0) return fallback;
            }
        }
        return p.node("Module", .{ .body = body.items });
    }
};
pub fn assignment(a: A, s: S) ?*Node {
    var p = Parser{ .a = a, .rest = s };
    const n = p.statement(true, 1) catch return null;
    if (p.rest.len != 0 or !(n.is("Assign") or n.is("AugAssign"))) return null;
    return n;
}
pub fn parse(a: A, s: S, expression: bool) ?*Node {
    if (!expression) {
        var start: usize = 0;
        while (std.mem.findScalarPos(u8, s, start, '\r')) |i| {
            if (i + 1 >= s.len or s[i + 1] != '\n') return null;
            start = i + 2;
        }
    }
    var p = Parser{ .a = a, .rest = s };
    if (!expression) return p.module() catch null;
    const n = p.expr(0) catch return null;
    return if (p.rest.len == 0) n else null;
}

test "bounded grammar requires complete input and delegates complex Python" {
    var buf: [8192]u8 = undefined;
    var scratch = std.heap.FixedBufferAllocator.init(&buf);
    const a = scratch.allocator();
    const simple = "x = 2\ndef change(n):\n    x += n * 3\n    return x";
    try std.testing.expect(parse(a, simple, false) != null);
    scratch.reset();
    try std.testing.expect(parse(a, "# demo\r\nx = 2\r\ndef inc():\r\n    # increment\r\n    x += 1", false) != null);
    scratch.reset();
    try std.testing.expect(assignment(a, "x += 2") != null);
    try std.testing.expect(assignment(a, "x += 2; return") == null);
    for ([_]S{ "# coding: utf-8\nx=2", "x = 01", "x = 1.5", "x = 'a\\n'", "def f():\n  pass", "def f():\n    x = 1\n  x = 2", "x = 0\nif True:", "x = 1\x00", "x = [i for i in items]", "x = 0\nclass = 1", "import math", "x=1\ry=2" }) |s| {
        scratch.reset();
        try std.testing.expect(parse(a, s, false) == null);
    }
    for ([_]S{ "a +", "x ** y", "x if y else z", "a[1:]", "f(x=3)", "x + 1 garbage", "(((((((((((((((((((((((((((((((((((a)))))))))))))))))))))))))))))))))))" }) |s| {
        scratch.reset();
        try std.testing.expect(parse(a, s, true) == null);
    }
    var small = std.heap.FixedBufferAllocator.init(buf[0..64]);
    try std.testing.expect(parse(small.allocator(), simple, false) == null);
}
