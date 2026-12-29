// Recognize only pure lowered expressions. Calls with unknown side effects,
// dynamic keys and mutation must continue to run on every update.
const std = @import("std");
const S = []const u8;
const A = std.mem.Allocator;
const B = std.ArrayList(u8);
fn starts(s: S, p: S) bool {
    return std.mem.startsWith(u8, s, p);
}
fn ident(s: S) usize {
    for (s, 0..) |b, i| if (!std.ascii.isAlphanumeric(b) and b != '_' and b != '$') return i;
    return s.len;
}
fn path(s: S, python: bool) ?usize {
    var n = ident(s);
    if (n == 0) return null;
    while (python and n < s.len) {
        if (s[n] == '.') {
            const k = ident(s[n + 1 ..]);
            if (k == 0) return null;
            n += k + 1;
        } else if (s[n] == '[') {
            const end = std.mem.findScalarPos(u8, s, n + 1, ']') orelse return null;
            const index = s[n + 1 .. end];
            if (index.len == 0) return null;
            if (index[0] == '"') {
                if (index.len < 3 or index[index.len - 1] != '"' or ident(index[1 .. index.len - 1]) != index.len - 2) return null;
            } else for (index) |d| {
                if (!std.ascii.isDigit(d)) return null;
            }
            n = end + 1;
        } else break;
    }
    return n;
}
pub fn argument(a: A, expr: S, python: bool, guard: bool) error{OutOfMemory}!S {
    var s = expr;
    var keys: std.ArrayList(S) = .empty;
    var operand = true;
    var nesting: usize = 0;
    var commas: [128]u8 = undefined;
    while (true) {
        s = std.mem.trimStart(u8, s, " \n\r\t");
        if (s.len == 0) break;
        const ch = s[0];
        if (operand) {
            if (ch == '!' or (ch == '-' and !starts(s, "--"))) {
                s = s[1..];
                continue;
            }
            if (ch == '(' or (python and starts(s, "__py_"))) {
                if (nesting == commas.len) return "";
                const i = std.mem.findScalar(u8, s, '(') orelse return "";
                commas[nesting] = if (i == 0) 0 else blk: {
                    const helper = s[0..i];
                    for ([_]S{ "__py_add", "__py_mul", "__py_mod" }) |prefix| if (std.mem.eql(u8, helper, prefix)) break :blk 1;
                    for ([_]S{ "__py_len", "__py_truth", "__py_str" }) |prefix| if (std.mem.eql(u8, helper, prefix)) break :blk 0;
                    return "";
                };
                nesting += 1;
                s = s[i + 1 ..];
                continue;
            }
            if (starts(s, "state.")) {
                const rest = s[6..];
                const n = path(rest, python) orelse return "";
                for (keys.items) |k| {
                    if (std.mem.eql(u8, k, rest[0..n])) break;
                } else try keys.append(a, rest[0..n]);
                s = rest[n..];
            } else if (std.ascii.isDigit(ch)) {
                while (s.len != 0 and (std.ascii.isDigit(s[0]) or s[0] == '.')) s = s[1..];
            } else if (python and ch == '"') {
                var i: usize = 1;
                while (i < s.len and s[i] != '"') : (i += 1) {
                    if (s[i] == '\\') i += 1;
                }
                if (i >= s.len) return "";
                s = s[i + 1 ..];
            } else if (python and (starts(s, "true") or starts(s, "false") or starts(s, "null"))) s = s[(if (ch == 'f') @as(usize, 5) else 4)..] else return "";
            operand = false;
        } else if (ch == ')') {
            if (nesting == 0 or commas[nesting - 1] != 0) return "";
            nesting -= 1;
            s = s[1..];
        } else {
            if (starts(s, "++") or starts(s, "--")) return "";
            if (ch == ',') {
                if (nesting == 0 or commas[nesting - 1] == 0) return "";
                commas[nesting - 1] -= 1;
                s = s[1..];
            } else if (python and (ch == ':' or (ch == '?' and !starts(s, "??")))) s = s[1..] else {
                for ([_]S{ "===", "!==", "==", "!=", "<=", ">=", "&&", "||", "??", "**", "+", "-", "*", "/", "%", "<", ">" }) |op| {
                    if (starts(s, op)) {
                        s = s[op.len..];
                        break;
                    }
                } else return "";
            }
            operand = true;
        }
    }
    if (nesting != 0 or operand or keys.items.len == 0) return "";
    const first = keys.items[0];
    if (!guard and keys.items.len == 1 and ident(first) == first.len) return std.fmt.allocPrint(a, ",\"{s}\"", .{first});
    var out: B = .empty;
    try out.appendSlice(a, if (guard) "__watch(" else ",__watch(");
    for (keys.items, 0..) |k, i| {
        if (i != 0) try out.append(a, ',');
        try out.appendSlice(a, "()=>state.");
        for (k) |b| {
            if (b == '.') try out.append(a, '?');
            if (b == '[') try out.appendSlice(a, "?.");
            try out.append(a, b);
        }
    }
    try out.append(a, ')');
    return out.items;
}
const Arithmetic = struct { key: S, op: S, value: u32 };
pub fn arithmetic(raw: S, python: bool) ?Arithmetic {
    var s = raw;
    if (starts(s, "(") and s[s.len - 1] == ')') s = s[1 .. s.len - 1];
    const mul = python and starts(s, "__py_mul(") and s[s.len - 1] == ')';
    if (mul) s = s[9 .. s.len - 1];
    if (!starts(s, "state.")) return null;
    const n = ident(s[6..]);
    if (n == 0) return null;
    const rest = std.mem.trimStart(u8, s[6 + n ..], " ");
    if (rest.len < 2) return null;
    const op: S = if (mul) if (rest[0] == ',') "__py_mul" else return null else switch (rest[0]) {
        '+' => "(x,n)=>x+n",
        '-' => "(x,n)=>x-n",
        '*' => "(x,n)=>x*n",
        '/' => "(x,n)=>x/n",
        '%' => "(x,n)=>x%n",
        else => return null,
    };
    const num = std.mem.trim(u8, rest[1..], " ");
    if (num.len == 0 or (num.len > 1 and num[0] == '0')) return null;
    for (num) |d| if (!std.ascii.isDigit(d)) return null;
    return .{ .key = s[6 .. 6 + n], .op = op, .value = std.fmt.parseInt(u32, num, 10) catch return null };
}
test "dependency guards avoid speculative reads of arbitrary code" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    try std.testing.expectEqualStrings(",__watch(()=>state.rows?.[0]?.name,()=>state.extra)", try argument(a, "(state.rows[0].name + state.extra)", true, false));
    for ([_]S{ "state.a++", "state.rows[state.index]", "fn(state.value)", "state.a.b()" }) |s| try std.testing.expectEqualStrings("", try argument(a, s, true, false));
    try std.testing.expect(arithmetic("__py_mul(state.count,7)", true).?.value == 7);
}
