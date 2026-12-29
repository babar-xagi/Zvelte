// Only evaluate the deterministic expression subset. Never execute application JS at build time.
const std = @import("std");
const A = std.mem.Allocator;
const S = []const u8;
pub fn eq(a: S, b: S) bool {
    return std.mem.eql(u8, a, b);
}
pub const Object = std.StringHashMap(Value);
pub const Env = struct {
    parent: ?*const Env = null,
    map: Object,
    pub fn init(a: A, p: ?*const Env) Env {
        return .{ .parent = p, .map = Object.init(a) };
    }
    pub fn get(e: *const Env, key: S) Value {
        return e.map.get(key) orelse if (e.parent) |p| p.get(key) else .nil;
    }
    pub fn eval(e: *const Env, s: S) Value {
        var parser = Parser{ .s = s, .a = e.map.allocator, .env = e };
        return parser.expr(0) catch .nil;
    }
};
pub const Value = union(enum) {
    nil,
    num: f64,
    flag: bool,
    str: S,
    list: []const Value,
    obj: *Object,
    pub fn string(s: S) Value {
        return .{ .str = s };
    }
    pub fn object(a: A) !Value {
        const p = try a.create(Object);
        p.* = Object.init(a);
        return .{ .obj = p };
    }
    pub fn int(n: usize) Value {
        return .{ .num = @floatFromInt(n) };
    }
    pub fn truth(v: Value) bool {
        return switch (v) {
            .nil => false,
            .num => |n| n != 0,
            .flag => |b| b,
            .str => |s| s.len > 0,
            else => true,
        };
    }
    pub fn text(v: Value, a: A) anyerror!S {
        return switch (v) {
            .nil => "",
            .num => |n| try std.fmt.allocPrint(a, "{d}", .{n}),
            .flag => |b| if (b) "true" else "false",
            .str => |s| s,
            .obj => "[object Object]",
            .list => |xs| blk: {
                var buf: std.ArrayList(u8) = .empty;
                for (xs, 0..) |x, i| {
                    if (i > 0) try buf.append(a, ',');
                    try buf.appendSlice(a, try x.text(a));
                }
                break :blk buf.items;
            },
        };
    }
    fn number(v: Value) f64 {
        return switch (v) {
            .num => |n| n,
            .str => |s| std.fmt.parseFloat(f64, s) catch 0,
            .flag => |b| if (b) 1 else 0,
            else => 0,
        };
    }
    fn field(v: Value, k: S) Value {
        if (v == .obj) return v.obj.get(k) orelse .nil;
        if (eq(k, "length")) return switch (v) {
            .str => |s| int(s.len),
            .list => |l| int(l.len),
            else => .nil,
        };
        const i = std.fmt.parseInt(usize, k, 10) catch return .nil;
        return if (v == .list and i < v.list.len) v.list[i] else .nil;
    }
};
const V = Value;
const Parser = struct {
    s: S,
    a: A,
    env: *const Env,
    depth: usize = 0,
    fn peek(p: *Parser) u8 {
        p.s = std.mem.trimStart(u8, p.s, " \t\r\n");
        return if (p.s.len > 0) p.s[0] else 0;
    }
    fn eat(p: *Parser, t: S) bool {
        _ = p.peek();
        if (!std.mem.startsWith(u8, p.s, t)) return false;
        p.s = p.s[t.len..];
        return true;
    }
    fn name(p: *Parser) S {
        _ = p.peek();
        const s = p.s;
        while (p.s.len > 0 and (std.ascii.isAlphanumeric(p.s[0]) or p.s[0] == '_' or p.s[0] == '$')) p.s = p.s[1..];
        return s[0 .. s.len - p.s.len];
    }
    fn quoted(p: *Parser) anyerror!S {
        const quote = p.s[0];
        p.s = p.s[1..];
        var out: std.ArrayList(u8) = .empty;
        while (p.s.len > 0) {
            var c = p.s[0];
            p.s = p.s[1..];
            if (c == quote) break;
            if (c == '\\' and p.s.len > 0) {
                c = switch (p.s[0]) {
                    'n' => '\n',
                    'r' => '\r',
                    't' => '\t',
                    else => p.s[0],
                };
                p.s = p.s[1..];
            } else if (quote == 96 and c == '$' and p.s.len > 0 and p.s[0] == '{') {
                p.s = p.s[1..];
                try out.appendSlice(p.a, try (try p.expr(0)).text(p.a));
                _ = p.eat("}");
                continue;
            }
            try out.append(p.a, c);
        }
        return out.items;
    }
    fn atom(p: *Parser) anyerror!V {
        const c = p.peek();
        if (c == '"' or c == '\'' or c == 96) return V.string(try p.quoted());
        if (p.eat("!")) return .{ .flag = !(try p.expr(7)).truth() };
        if (p.eat("-")) return .{ .num = -(try p.expr(7)).number() };
        if (p.eat("(")) {
            const v = try p.expr(0);
            _ = p.eat(")");
            return v;
        }
        if (p.eat("[")) {
            var xs: std.ArrayList(V) = .empty;
            while (!p.eat("]")) {
                try xs.append(p.a, try p.expr(0));
                if (!p.eat(",")) {
                    _ = p.eat("]");
                    break;
                }
            }
            return .{ .list = xs.items };
        }
        if (p.eat("{")) {
            const m = try V.object(p.a);
            while (!p.eat("}")) {
                const q = p.peek();
                const key = if (q == '"' or q == '\'') try p.quoted() else p.name();
                try m.obj.put(key, if (p.eat(":")) try p.expr(0) else p.env.get(key));
                if (!p.eat(",")) {
                    _ = p.eat("}");
                    break;
                }
            }
            return m;
        }
        if (std.ascii.isDigit(c)) {
            const s = p.s;
            while (p.s.len > 0 and (std.ascii.isDigit(p.s[0]) or p.s[0] == '.')) p.s = p.s[1..];
            return .{ .num = try std.fmt.parseFloat(f64, s[0 .. s.len - p.s.len]) };
        }
        const k = p.name();
        if (k.len == 0) return error.InvalidExpression;
        if (eq(k, "true") or eq(k, "false")) return .{ .flag = eq(k, "true") };
        if (std.mem.startsWith(u8, k, "__py_") and p.eat("(")) {
            const v = try p.expr(0);
            const y: V = if (p.eat(",")) try p.expr(0) else .nil;
            const expect = if (p.eat(",")) (try p.expr(0)).truth() else false;
            if (!p.eat(")")) return error.InvalidExpression;
            if (eq(k, "__py_len")) return switch (v) {
                .list => V.int(v.list.len),
                .obj => V.int(v.obj.count()),
                .str => V.int(try std.unicode.utf8CountCodepoints(v.str)),
                else => .nil,
            };
            if (eq(k, "__py_truth")) return .{ .flag = switch (v) {
                .list => v.list.len != 0,
                .obj => v.obj.count() != 0,
                else => v.truth(),
            } };
            if (eq(k, "__py_count") and v == .list and y == .str) {
                var count: usize = 0;
                for (v.list) |row| if (row.field(y.str).truth() == expect) {
                    count += 1;
                };
                return V.int(count);
            }
            if (eq(k, "__py_mul") and v == .num and y == .num) return .{ .num = v.num * y.num };
            if (eq(k, "__py_add")) {
                if (v == .num and y == .num) return .{ .num = v.num + y.num };
                if (v == .str and y == .str) return V.string(try std.mem.concat(p.a, u8, &.{ v.str, y.str }));
            }
            return .nil;
        }
        return p.env.get(k);
    }
    fn expr(p: *Parser, min: usize) anyerror!V {
        if (p.depth >= 128) return error.TooDeep;
        p.depth += 1;
        defer p.depth -= 1;
        var v = try p.atom();
        while (true) {
            if (p.eat(".") or p.eat("?.")) {
                v = v.field(p.name());
                continue;
            }
            if (p.eat("[")) {
                v = v.field(try (try p.expr(0)).text(p.a));
                _ = p.eat("]");
                continue;
            }
            if (p.eat("(")) {
                var depth: usize = 1;
                while (p.s.len > 0 and depth > 0) {
                    if (p.s[0] == '(') depth += 1;
                    if (p.s[0] == ')') depth -= 1;
                    p.s = p.s[1..];
                }
                v = .nil;
                continue;
            }
            const ops = [_]S{ "||", "&&", "===", "!==", "==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "%" };
            const prec = [_]usize{ 1, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 6, 6, 6 };
            _ = p.peek();
            const k = for (ops, 0..) |op, i| {
                if (std.mem.startsWith(u8, p.s, op)) break i;
            } else break;
            if (prec[k] < min) break;
            p.s = p.s[ops[k].len..];
            const r = try p.expr(prec[k] + 1);
            const a = v.number();
            const b = r.number();
            v = switch (k) {
                0 => if (v.truth()) v else r,
                1 => if (v.truth()) r else v,
                2...5 => .{ .flag = eq(try v.text(p.a), try r.text(p.a)) == (k % 2 == 0) },
                6 => .{ .flag = a <= b },
                7 => .{ .flag = a >= b },
                8 => .{ .flag = a < b },
                9 => .{ .flag = a > b },
                10 => if (v == .str or r == .str) V.string(try std.mem.concat(p.a, u8, &.{ try v.text(p.a), try r.text(p.a) })) else .{ .num = a + b },
                11 => .{ .num = a - b },
                12 => .{ .num = a * b },
                13 => .{ .num = if (b != 0) a / b else 0 },
                else => .{ .num = if (b != 0) @rem(a, b) else 0 },
            };
        }
        if (min == 0 and p.eat("?")) {
            const yes = try p.expr(0);
            _ = p.eat(":");
            const no = try p.expr(0);
            return if (v.truth()) yes else no;
        }
        return v;
    }
};
test "expressions for SSR" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const env = Env.init(arena.allocator(), null);
    try std.testing.expectEqualStrings("test7", env.eval("[{a:true}][0].a ? 'test' + (1 + 2 * 3) : 'no'").str);
}
