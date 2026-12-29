//! Native and CPython syntax trees share one lowerer. Name resolution, validation,
//! template lowering and JS emission all run here. No user code is evaluated.
const std = @import("std");
const fast = @import("python_fast.zig");
const ast = @import("ast.zig");
const S = []const u8;
const A = std.mem.Allocator;
const B = std.ArrayList(u8);
const Names = std.StringHashMap(void);
const E = error{ OutOfMemory, UnsupportedPythonClient };
const invalid = error.UnsupportedPythonClient;
const fmt = std.fmt.allocPrint;
fn eq(a: S, b: S) bool {
    return std.mem.eql(u8, a, b);
}
fn has(s: S, words: S) bool {
    var it = std.mem.tokenizeScalar(u8, words, ' ');
    while (it.next()) |w| if (eq(w, s)) return true;
    return false;
}
fn identifier(n: S) E!void {
    if (n.len == 0 or std.mem.startsWith(u8, n, "__") or has(n, "arguments eval await break case catch class const continue debugger default delete do else enum export extends false finally for function if implements import in instanceof interface let new null package private protected public return static super switch this throw true try typeof var void while with yield state update subscribe window document onMount onDestroy constructor prototype")) return invalid;
}
const N = opaque {
    fn get(n: *N, key: [*:0]const u8) *N {
        return zv_field(n, key);
    }
    fn kind(n: *N) S {
        return std.mem.span(zv_kind(n));
    }
    fn is(n: *N, t: S) bool {
        return eq(n.kind(), t);
    }
    fn none(n: *N) bool {
        return n.is("NoneType");
    }
    fn text(n: *N) S {
        var len: usize = 0;
        const p = zv_text(n, &len) orelse return "";
        return p[0..len];
    }
    fn str(n: *N, key: [*:0]const u8) S {
        return n.get(key).text();
    }
    fn id(n: *N) S {
        return n.str("id");
    }
    fn list(n: *N, key: [*:0]const u8) []const *N {
        var len: usize = 0;
        const p = zv_list(n.get(key), &len) orelse return &.{};
        return p[0..len];
    }
    fn integer(n: *N) i64 {
        return zv_integer(n);
    }
    fn float(n: *N) f64 {
        return zv_float(n);
    }
    fn number(n: *N) bool {
        return n.is("Constant") and has(n.get("value").kind(), "int float");
    }
    fn target(n: *N) ?*N {
        if (n.is("AnnAssign") and !n.get("value").none()) return n.get("target");
        if (n.is("Assign") and n.list("targets").len == 1) return n.list("targets")[0];
        return null;
    }
};
extern fn zv_ast_begin() c_int;
extern fn zv_ast_end() void;
extern fn zv_parse([*:0]const u8, c_int, c_int) ?*N;
extern fn zv_release_template(*N) void;
extern fn zv_kind(*N) [*:0]const u8;
extern fn zv_field(*N, [*:0]const u8) *N;
extern fn zv_text(*N, *usize) ?[*]const u8;
extern fn zv_list(*N, *usize) ?[*]const *N;
extern fn zv_integer(*N) i64;
extern fn zv_float(*N) f64;
pub fn dedent(a: A, raw: S) !S {
    var lines = std.mem.splitScalar(u8, raw, '\n');
    var min: usize = raw.len;
    while (lines.next()) |l| {
        const t = std.mem.trimStart(u8, l, " \t\r");
        if (t.len > 0) min = @min(min, l.len - t.len);
    }
    if (min == 0) return std.mem.trim(u8, raw, " \t\r\n");
    lines.reset();
    var out: B = .empty;
    while (lines.next()) |l| {
        try out.appendSlice(a, l[@min(l.len, min)..]);
        try out.append(a, '\n');
    }
    return std.mem.trim(u8, out.items, " \t\r\n");
}
pub fn serverImport(raw: S) bool {
    var lines = std.mem.splitScalar(u8, raw, '\n');
    while (lines.next()) |l| {
        const t = std.mem.trim(u8, l[0 .. std.mem.findScalar(u8, l, '#') orelse l.len], " \t\r");
        if ((std.mem.startsWith(u8, t, "import ") or std.mem.startsWith(u8, t, "from ")) and !eq(t, "import math") and !eq(t, "import json") and !std.mem.startsWith(u8, t, "from zvelte import ")) return true;
    }
    return false;
}
fn parse(a: A, raw: S, expression: bool, quiet: bool) E!?*N {
    if (std.mem.findScalar(u8, raw, 0) != null) return invalid;
    return zv_parse(try a.dupeSentinel(u8, raw, 0), @intFromBool(expression), @intFromBool(quiet));
}
fn quote(a: A, s: S) E!S {
    return std.json.Stringify.valueAlloc(a, s, .{}) catch return error.OutOfMemory;
}
const Compiler = struct {
    a: A,
    python_active: bool = false,
    state: Names,
    functions: Names,
    readonly: Names,
    locals: Names,
    helpers: Names,
    template: bool = false,
    asynchronous: bool = false,
    loops: usize = 0,
    depth: usize = 0,
    fn ensurePython(c: *Compiler) E!void {
        if (c.python_active) return;
        if (zv_ast_begin() == 0) return invalid;
        c.python_active = true;
    }
    fn helper(c: *Compiler, key: S) E!void {
        try c.helpers.put(key, {});
    }
    fn literal(c: *Compiler, n: anytype) E!S {
        const a = c.a;
        if (n.is("Constant")) {
            const v = n.get("value");
            if (v.none()) return "null";
            if (v.is("bool")) return if (v.integer() != 0) "true" else "false";
            if (v.is("int")) {
                const x = v.integer();
                if (@abs(x) > 9007199254740991) return invalid;
                return fmt(a, "{d}", .{x});
            }
            if (v.is("float")) {
                const x = v.float();
                if (!std.math.isFinite(x)) return invalid;
                return fmt(a, "{d}", .{x});
            }
            if (v.is("str")) return quote(a, v.text());
        }
        if (n.is("UnaryOp") and has(n.get("op").kind(), "USub UAdd") and n.get("operand").number()) return c.expr(n);
        return c.collection(n, true);
    }
    fn collection(c: *Compiler, n: anytype, constant: bool) E!S {
        const dict = n.is("Dict");
        if (!dict and !has(n.kind(), "List Tuple")) return invalid;
        const a = c.a;
        var b: B = .empty;
        try b.append(a, if (dict) '{' else '[');
        for (if (dict) n.list("values") else n.list("elts"), 0..) |v, i| {
            if (i > 0) try b.append(a, ',');
            if (dict) {
                const k = n.list("keys")[i];
                if (k.is("Constant") and has(k.get("value").kind(), "str int")) {
                    if (eq(k.str("value"), "__proto__")) return invalid;
                    try b.print(a, "{s}:", .{try c.literal(k)});
                } else if (constant) return invalid else if (k.none()) try b.appendSlice(a, "...") else try b.print(a, "[{s}]:", .{try c.expr(k)});
            }
            try b.appendSlice(a, if (constant) try c.literal(v) else try c.expr(v));
        }
        try b.append(a, if (dict) '}' else ']');
        return b.items;
    }
    fn name(c: *Compiler, s: S) E!S {
        if (c.template or c.locals.contains(s)) return s;
        if (c.state.contains(s)) return fmt(c.a, "state.{s}", .{s});
        if (c.functions.contains(s) or has(s, "window document navigator location localStorage sessionStorage console performance fetch alert confirm prompt setTimeout clearTimeout setInterval clearInterval requestAnimationFrame cancelAnimationFrame Date URL FormData Event JSON Math update navigate")) return s;
        if (eq(s, "math")) return "Math";
        if (eq(s, "json")) return "JSON";
        return invalid;
    }
    fn truth(c: *Compiler, n: anytype) E!S {
        const v = try c.expr(n);
        if (has(n.kind(), "Compare UnaryOp Constant")) return v;
        try c.helper("truth");
        return fmt(c.a, "__py_truth({s})", .{v});
    }
    fn binary(c: *Compiler, op: S, x: S, y: S, numeric: bool) E!S {
        if ((!numeric and has(op, "Add Mult")) or eq(op, "Mod")) {
            const h: S = if (eq(op, "Add")) "add" else if (eq(op, "Mult")) "mul" else "mod";
            try c.helper(h);
            return fmt(c.a, "__py_{s}({s},{s})", .{ h, x, y });
        }
        if (eq(op, "FloorDiv")) return fmt(c.a, "Math.floor({s}/{s})", .{ x, y });
        const sym = map(op, "Add Sub Mult Div Pow BitOr BitXor BitAnd LShift RShift", "+ - * / ** | ^ & << >>") orelse return invalid;
        return fmt(c.a, "({s} {s} {s})", .{ x, sym, y });
    }
    fn map(key: S, comptime keys: S, comptime values: S) ?S {
        var k = std.mem.tokenizeScalar(u8, keys, ' ');
        var v = std.mem.tokenizeScalar(u8, values, ' ');
        while (k.next()) |x| {
            const y = v.next().?;
            if (eq(key, x)) return y;
        }
        return null;
    }
    fn joined(c: *Compiler, values: anytype, sep: S) E!S {
        var b: B = .empty;
        for (values, 0..) |n, i| {
            if (i != 0) try b.appendSlice(c.a, sep);
            try b.appendSlice(c.a, try c.expr(n));
        }
        return b.items;
    }
    fn expr(c: *Compiler, n: anytype) E!S {
        if (c.depth >= 160) return invalid;
        c.depth += 1;
        defer c.depth -= 1;
        const a = c.a;
        if (n.is("Name")) return c.name(n.id());
        if (n.is("Constant")) return c.literal(n);
        if (has(n.kind(), "List Tuple Dict")) return c.collection(n, false);
        if (n.is("Starred")) return fmt(a, "...{s}", .{try c.expr(n.get("value"))});
        if (n.is("BinOp")) {
            const x = n.get("left");
            const y = n.get("right");
            const op = n.get("op").kind();
            return c.binary(op, try c.expr(x), try c.expr(y), if (eq(op, "Add")) x.number() or y.number() else x.number() and y.number());
        }
        if (n.is("UnaryOp")) {
            const op = n.get("op").kind();
            const x = n.get("operand");
            if (eq(op, "Not")) return fmt(a, "(!{s})", .{try c.truth(x)});
            return fmt(a, "({s}{s})", .{ map(op, "USub UAdd Invert", "- + ~") orelse return invalid, try c.expr(x) });
        }
        if (n.is("BoolOp")) {
            try c.helper("truth");
            const vals = n.list("values");
            var i = vals.len - 1;
            var result = try c.expr(vals[i]);
            while (i != 0) {
                i -= 1;
                result = try fmt(a, "((__v)=>{s}__py_truth(__v)?{s}:__v)({s})", .{ if (n.get("op").is("And")) @as(S, "") else "!", result, try c.expr(vals[i]) });
            }
            return result;
        }
        if (n.is("Compare")) {
            var b: B = .empty;
            try b.append(a, '(');
            var left = try c.expr(n.get("left"));
            const ops = n.list("ops");
            for (ops, n.list("comparators"), 0..) |op, r, i| {
                if (i + 1 < ops.len and !has(r.kind(), "Name Constant")) return invalid;
                if (i > 0) try b.appendSlice(a, " && ");
                const right = try c.expr(r);
                if (has(op.kind(), "In NotIn")) {
                    try c.helper("has");
                    if (op.is("NotIn")) try b.append(a, '!');
                    try b.print(a, "__py_has({s},{s})", .{ right, left });
                } else try b.print(a, "{s} {s} {s}", .{ left, map(op.kind(), "Eq Is NotEq IsNot Lt LtE Gt GtE", "=== === !== !== < <= > >=") orelse return invalid, right });
                left = right;
            }
            try b.append(a, ')');
            return b.items;
        }
        if (n.is("IfExp")) return fmt(a, "({s} ? {s} : {s})", .{ try c.truth(n.get("test")), try c.expr(n.get("body")), try c.expr(n.get("orelse")) });
        if (n.is("Attribute")) {
            const obj = try c.expr(n.get("value"));
            const attr = n.str("attr");
            return fmt(a, "{s}.{s}", .{ obj, if (eq(obj, "Math")) map(attr, "pi e", "PI E") orelse attr else attr });
        }
        if (n.is("Subscript")) {
            const obj = try c.expr(n.get("value"));
            const k = n.get("slice");
            if (k.is("Slice")) {
                if (!k.get("step").none()) return invalid;
                return fmt(a, "{s}.slice({s},{s})", .{ obj, if (k.get("lower").none()) "0" else try c.expr(k.get("lower")), if (k.get("upper").none()) "undefined" else try c.expr(k.get("upper")) });
            }
            if (k.is("Constant")) return fmt(a, "{s}[{s}]", .{ obj, try c.expr(k) });
            try c.helper("index");
            return fmt(a, "__py_index({s},{s})", .{ obj, try c.expr(k) });
        }
        if (n.is("JoinedStr")) return if (n.list("values").len == 0) "\"\"" else fmt(a, "({s})", .{try c.joined(n.list("values"), " + ")});
        if (n.is("FormattedValue")) {
            const conv = n.get("conversion").integer();
            if (!n.get("format_spec").none() or (conv != -1 and conv != 's')) return invalid;
            try c.helper("str");
            return fmt(a, "__py_str({s})", .{try c.expr(n.get("value"))});
        }
        if (n.is("Await") and c.asynchronous) return fmt(a, "(await {s})", .{try c.expr(n.get("value"))});
        if (n.is("Lambda")) {
            const args = n.get("args");
            if (!args.get("vararg").none() or args.list("defaults").len > 0) return invalid;
            const nested = try c.locals.clone();
            const old = c.locals;
            c.locals = nested;
            defer c.locals = old;
            const params = try c.parameters(args, true);
            return fmt(a, "(({s})=>({s}))", .{ params, try c.expr(n.get("body")) });
        }
        if (n.is("Call")) return c.call(n);
        if (has(n.kind(), "ListComp GeneratorExp")) return c.comprehension(n, false);
        return invalid;
    }
    fn comprehension(c: *Compiler, n: anytype, count: bool) E!S {
        const a = c.a;
        const gs = n.list("generators");
        if (gs.len != 1 or gs[0].get("is_async").integer() != 0) return invalid;
        const g = gs[0];
        const key = g.get("target").id();
        try identifier(key);
        const source = try c.expr(g.get("iter"));
        const inserted = !(try c.locals.getOrPut(key)).found_existing;
        defer if (inserted) {
            _ = c.locals.remove(key);
        };
        const filters = g.list("ifs");
        if (count and filters.len == 1) {
            const testnode = filters[0];
            const neg = testnode.get("op").is("Not");
            const pred = if (neg) testnode.get("operand") else testnode;
            if (eq(pred.get("value").id(), key)) {
                const field = if (pred.is("Attribute")) pred.str("attr") else pred.get("slice").str("value");
                if (field.len != 0) {
                    try c.helper("truth");
                    try c.helper("count");
                    return fmt(a, "__py_count({s},{s},{})", .{ source, try quote(a, field), !neg });
                }
            }
        }
        var b: B = .empty;
        try b.print(a, "(()=>{{{s};for(const {s} of {s}){{", .{ if (count) @as(S, "let __out=0") else "const __out=[]", key, source });
        if (filters.len > 0) {
            try b.appendSlice(a, "if(");
            for (filters, 0..) |f, i| {
                if (i > 0) try b.appendSlice(a, "&&");
                try b.appendSlice(a, try c.truth(f));
            }
            try b.append(a, ')');
        }
        if (count) try b.appendSlice(a, "++__out;") else try b.print(a, "__out.push({s});", .{try c.expr(n.get("elt"))});
        try b.appendSlice(a, "}return __out;})()");
        return b.items;
    }
    fn call(c: *Compiler, n: anytype) E!S {
        if (n.list("keywords").len > 0) return invalid;
        const a = c.a;
        const f = n.get("func");
        const key = f.id();
        const args = n.list("args");
        const size = args.len;
        const builtin = !c.functions.contains(key) and !c.locals.contains(key);
        if (builtin and eq(key, "len") and size == 1 and args[0].is("ListComp")) {
            const l = args[0];
            const gs = l.list("generators");
            if (gs.len == 1 and eq(l.get("elt").id(), gs[0].get("target").id())) return c.comprehension(l, true);
        }
        const parts = try a.alloc(S, size);
        for (args, 0..) |v, i| parts[i] = try c.expr(v);
        const values: S = try std.mem.join(a, ",", parts);
        if (builtin) {
            if (size == 1) {
                if (map(key, "len str bool", "len str truth")) |h| {
                    try c.helper(h);
                    return fmt(a, "__py_{s}({s})", .{ h, values });
                }
                if (eq(key, "int")) return fmt(a, "Math.trunc(Number({s}))", .{values});
                if (eq(key, "float")) return fmt(a, "Number({s})", .{values});
                if (eq(key, "sum")) return fmt(a, "{s}.reduce((a,b)=>a+b,0)", .{values});
                if (has(key, "list enumerate sorted reversed")) {
                    if (eq(key, "sorted")) try c.helper("cmp");
                    const suffix: S = if (eq(key, "list")) "" else map(key, "enumerate sorted reversed", ".entries() .sort(__py_cmp) .reverse()").?;
                    return fmt(a, "Array.from({s}){s}", .{ values, suffix });
                }
                if (has(key, "any all")) {
                    try c.helper("truth");
                    return fmt(a, "{s}.{s}(__py_truth)", .{ values, map(key, "any all", "some every").? });
                }
                if (has(key, "abs round")) return fmt(a, "Math.{s}({s})", .{ key, values });
            }
            if (size == 2 and eq(key, "map")) return fmt(a, "{s}.map(__v=>{s}(__v))", .{ parts[1], parts[0] });
            if (size == 2 and eq(key, "filter")) {
                try c.helper("truth");
                return fmt(a, "{s}.filter(__v=>__py_truth({s}(__v)))", .{ parts[1], parts[0] });
            }
            if (eq(key, "range") and size >= 1 and size <= 3) {
                try c.helper("range");
                return fmt(a, "__py_range({s})", .{values});
            }
            if (size == 0 and eq(key, "list")) return "[]";
            if (size == 0 and eq(key, "dict")) return "{}";
            if (has(key, "min max") and size > 0) return fmt(a, "Math.{s}({s}{s})", .{ key, if (size == 1) @as(S, "...") else "", values });
            if (eq(key, "print")) return fmt(a, "console.log({s})", .{values});
            if (has(key, "alert confirm prompt")) return fmt(a, "window.{s}({s})", .{ key, values });
            if (has(key, "Exception ValueError RuntimeError")) return fmt(a, "new Error({s})", .{values});
            if (has(key, "setTimeout setInterval requestAnimationFrame") and size > 0) return fmt(a, "{s}((...__args)=>{{{s}(...__args);update();}},{s})", .{ key, parts[0], try std.mem.join(a, ",", parts[1..]) });
        }
        if (f.is("Attribute")) {
            const obj = try c.expr(f.get("value"));
            const attr = f.str("attr");
            if (size == 0) {
                if (eq(attr, "clear")) {
                    try c.helper("clear");
                    return fmt(a, "__py_clear({s})", .{obj});
                }
                if (eq(attr, "sort")) {
                    try c.helper("cmp");
                    return fmt(a, "{s}.sort(__py_cmp)", .{obj});
                }
                if (eq(attr, "split")) return fmt(a, "{s}.trim().split(/\\s+/).filter(Boolean)", .{obj});
                if (has(attr, "keys values items")) return fmt(a, "Object.{s}({s})", .{ if (eq(attr, "items")) "entries" else attr, obj });
            }
            if (size == 1) {
                if (eq(attr, "extend")) return fmt(a, "{s}.push(...{s})", .{ obj, values });
                if (eq(attr, "pop")) return fmt(a, "{s}.splice({s},1)[0]", .{ obj, values });
                if (eq(attr, "remove")) {
                    try c.helper("remove");
                    return fmt(a, "__py_remove({s},{s})", .{ obj, values });
                }
                if (eq(attr, "join")) return fmt(a, "{s}.join({s})", .{ values, obj });
                if (eq(attr, "update")) return fmt(a, "Object.assign({s},{s})", .{ obj, values });
            }
            if (eq(attr, "get") and (size == 1 or size == 2)) {
                try c.helper("get");
                return fmt(a, "__py_get({s},{s})", .{ obj, values });
            }
            if (size == 2 and eq(attr, "insert")) return fmt(a, "{s}.splice({s},0,{s})", .{ obj, parts[0], parts[1] });
            const method = if (eq(obj, "JSON")) map(attr, "loads dumps", "parse stringify") else switch (size) {
                0 => map(attr, "upper lower strip lstrip rstrip", "toUpperCase toLowerCase trim trimStart trimEnd"),
                1 => map(attr, "append startswith endswith", "push startsWith endsWith"),
                2 => map(attr, "replace", "replaceAll"),
                else => null,
            };
            return fmt(a, "{s}.{s}({s})", .{ obj, method orelse attr, values });
        }
        return fmt(a, "{s}({s})", .{ try c.expr(f), values });
    }
    fn parameters(c: *Compiler, args: anytype, lambda: bool) E!S {
        if (!args.get("kwarg").none() or args.list("kwonlyargs").len != 0) return invalid;
        const a = c.a;
        var buf: B = .empty;
        const params = try std.mem.concat(a, @TypeOf(args), &.{ args.list("posonlyargs"), args.list("args") });
        const defaults = args.list("defaults");
        for (params, 0..) |p, i| {
            const s = p.str("arg");
            try identifier(s);
            if ((try c.locals.getOrPut(s)).found_existing and !lambda) return invalid;
            if (i > 0) try buf.appendSlice(a, ", ");
            try buf.appendSlice(a, s);
            if (i >= params.len - defaults.len) try buf.print(a, " = {s}", .{try c.literal(defaults[i + defaults.len - params.len])});
        }
        const rest = args.get("vararg");
        if (!rest.none()) {
            const key = rest.str("arg");
            try identifier(key);
            if ((try c.locals.getOrPut(key)).found_existing) return invalid;
            if (params.len != 0) try buf.appendSlice(a, ", ");
            try buf.print(a, "...{s}", .{key});
        }
        return buf.items;
    }
    fn bindLocal(c: *Compiler, n: anytype, b: *B) E!void {
        if (n.is("Tuple")) {
            for (n.list("elts")) |v| try c.bindLocal(v, b);
            return;
        }
        if (!n.is("Name") or c.state.contains(n.id()) or c.locals.contains(n.id())) return;
        try identifier(n.id());
        try c.locals.put(n.id(), {});
        if (b.items.len != 0) try b.append(c.a, ',');
        try b.appendSlice(c.a, n.id());
    }
    fn collect(c: *Compiler, stmts: anytype, b: *B) E!void {
        for (stmts) |s| {
            if (s.target()) |t| try c.bindLocal(t, b);
            if (s.is("For")) try c.bindLocal(s.get("target"), b);
            if (has(s.kind(), "For While If Try ExceptHandler")) {
                inline for (.{ "body", "orelse", "handlers", "finalbody" }) |field| try c.collect(s.list(field), b);
            }
        }
    }
    fn function(c: *Compiler, n: anytype, b: *B) E!void {
        const a = c.a;
        const key = n.str("name");
        c.asynchronous = n.is("AsyncFunctionDef");
        defer {
            c.asynchronous = false;
            c.locals.clearRetainingCapacity();
        }
        const params = try c.parameters(n.get("args"), false);
        if (c.asynchronous) try b.appendSlice(a, "async ");
        try b.print(a, "function {s}({s}) {{\n", .{ key, params });
        var vars: B = .empty;
        const stmts = n.list("body");
        try c.collect(stmts, &vars);
        if (vars.items.len != 0) try b.print(a, "let {s};\n", .{vars.items});
        if (c.asynchronous) try b.appendSlice(a, "try {\n");
        try c.body(stmts, b);
        if (c.asynchronous) try b.appendSlice(a, "} finally { update(); }\n");
        try b.appendSlice(a, "}\n");
        for (n.list("decorator_list")) |deco| {
            const f = map(deco.id(), "on_mount on_destroy effect", "onMount onDestroy $effect") orelse return invalid;
            try b.print(a, "{s}({s});\n", .{ f, key });
        }
    }
    fn lhs(c: *Compiler, t: anytype) E!S {
        if (t.is("Name")) {
            const key = t.id();
            if (!c.locals.contains(key) and (!c.state.contains(key) or c.readonly.contains(key))) return invalid;
            return c.name(key);
        }
        if (t.is("Attribute")) return c.expr(t);
        if (t.is("Subscript") and !t.get("slice").is("Slice")) return fmt(c.a, "{s}[{s}]", .{ try c.expr(t.get("value")), try c.expr(t.get("slice")) });
        if (t.is("Tuple")) {
            var b: B = .empty;
            try b.append(c.a, '[');
            for (t.list("elts"), 0..) |v, i| {
                if (i > 0) try b.append(c.a, ',');
                try b.appendSlice(c.a, try c.lhs(v));
            }
            try b.append(c.a, ']');
            return b.items;
        }
        return invalid;
    }
    fn body(c: *Compiler, stmts: anytype, b: *B) E!void {
        const a = c.a;
        for (stmts) |s| {
            const v = s.get("value");
            if (s.target()) |t| {
                try b.print(a, "{s} = {s};\n", .{ try c.lhs(t), try c.expr(v) });
            } else if (s.is("Pass")) continue else if (s.is("Global")) {
                for (s.list("names")) |key| if (!c.state.contains(key.text())) return invalid;
            } else if (s.is("Expr")) {
                try b.print(a, "({s});\n", .{try c.expr(v)});
            } else if (s.is("AugAssign")) {
                const x = try c.lhs(s.get("target"));
                const y = try c.expr(v);
                const op = s.get("op").kind();
                if (eq(op, "Add") and has(v.kind(), "List ListComp")) try b.print(a, "{s}.push(...{s});\n", .{ x, y }) else if (map(op, "Add Sub Mult Div Pow", "+ - * / **")) |sym| try b.print(a, "{s} {s}= {s};\n", .{ x, sym, y }) else if (s.get("target").is("Name")) try b.print(a, "{s} = {s};\n", .{ x, try c.binary(op, x, y, false) }) else return invalid;
            } else if (s.is("Return")) {
                try b.print(a, "return {s};\n", .{if (v.none()) "null" else try c.expr(v)});
            } else if (s.is("If")) {
                try b.print(a, "if ({s}) {{\n", .{try c.truth(s.get("test"))});
                try c.body(s.list("body"), b);
                if (s.list("orelse").len != 0) {
                    try b.appendSlice(a, "} else {\n");
                    try c.body(s.list("orelse"), b);
                }
                try b.appendSlice(a, "}\n");
            } else if (has(s.kind(), "For While") and s.list("orelse").len == 0) {
                if (s.is("While")) try b.print(a, "while({s}){{\n", .{try c.truth(s.get("test"))}) else {
                    const t = try c.lhs(s.get("target"));
                    const iter = s.get("iter");
                    const args = iter.list("args");
                    if (iter.is("Call") and eq(iter.get("func").id(), "range") and iter.list("keywords").len == 0 and args.len >= 1 and args.len <= 2 and s.get("target").is("Name") and !c.locals.contains("range") and !c.functions.contains("range")) {
                        try b.print(a, "for(let __i={s},__end={s};__i<__end;++__i){{\n{s}=__i;\n", .{ if (args.len == 1) "0" else try c.expr(args[0]), try c.expr(args[args.len - 1]), t });
                    } else try b.print(a, "for({s} of {s}){{\n", .{ t, try c.expr(iter) });
                }
                c.loops += 1;
                defer c.loops -= 1;
                try c.body(s.list("body"), b);
                try b.appendSlice(a, "}\n");
            } else if (c.loops > 0 and has(s.kind(), "Break Continue")) {
                try b.appendSlice(a, if (s.is("Break")) "break;\n" else "continue;\n");
            } else if (s.is("Try") and s.list("handlers").len <= 1 and s.list("orelse").len == 0) {
                try b.appendSlice(a, "try {\n");
                try c.body(s.list("body"), b);
                for (s.list("handlers")) |h| {
                    if (!h.get("type").none() and !eq(h.get("type").id(), "Exception")) return invalid;
                    const key: S = if (h.get("name").none()) "__error" else h.str("name");
                    if (!h.get("name").none()) try identifier(key);
                    const added = !(try c.locals.getOrPut(key)).found_existing;
                    defer if (added) {
                        _ = c.locals.remove(key);
                    };
                    try b.print(a, "}} catch({s}) {{\n", .{key});
                    try c.body(h.list("body"), b);
                }
                if (s.list("finalbody").len > 0) {
                    try b.appendSlice(a, "} finally {\n");
                    try c.body(s.list("finalbody"), b);
                }
                try b.appendSlice(a, "}\n");
            } else if (s.is("Raise") and s.get("cause").none() and !s.get("exc").none()) {
                try b.print(a, "throw {s};\n", .{try c.expr(s.get("exc"))});
            } else return invalid;
        }
    }
    fn lower(c: *Compiler, raw: S, mode: enum { normal, condition, event }) E!S {
        const t = std.mem.trim(u8, raw, " \t\r\n");
        if (mode != .condition and !has(t, "True False None")) {
            for (t) |ch| {
                if (!std.ascii.isAlphanumeric(ch) and ch != '.' and ch != '_') break;
            } else return raw;
        }
        // Expression ASTs never escape lowering. Reuse the stack for each binding.
        var storage: [4096]u8 = undefined;
        var scratch = std.heap.FixedBufferAllocator.init(&storage);
        if (fast.parse(scratch.allocator(), t, true)) |n| {
            return if (mode == .condition) c.truth(n) else c.expr(n);
        }
        if (mode == .event) {
            scratch.reset();
            if (fast.assignment(scratch.allocator(), t)) |stmt| {
                var b: B = .empty;
                try c.body(@as([]const *fast.Node, &.{stmt}), &b);
                return std.mem.trimEnd(u8, b.items, ";\n");
            }
        }
        try c.ensurePython();
        if (try parse(c.a, t, true, true)) |tree| {
            defer zv_release_template(tree);
            const n = tree.get("body");
            return c.a.dupe(u8, if (mode == .condition) try c.truth(n) else try c.expr(n));
        }
        if (mode == .event) {
            if (try parse(c.a, t, false, true)) |m| {
                defer zv_release_template(m);
                const statements = m.list("body");
                if (statements.len == 1 and has(statements[0].kind(), "Assign AugAssign")) {
                    var b: B = .empty;
                    try c.body(statements, &b);
                    return std.mem.trimEnd(u8, b.items, ";\n");
                }
            }
        }
        return raw;
    }
    fn nodes(c: *Compiler, items: []const ast.Node) E!void {
        for (@constCast(items)) |*n| {
            if (n.node_type == .dynamic_text or n.node_type == .raw_html) n.content = try c.lower(n.content, .normal);
            if (n.condition) |x| n.condition = try c.lower(x, .condition);
            inline for (.{ "collection", "key_name", "await_expr" }) |k| if (@field(n, k)) |x| {
                @field(n, k) = try c.lower(x, .normal);
            };
            for (@constCast(n.attributes)) |*attr| {
                const v = attr.value;
                if (v.len >= 2 and v[0] == '{' and v[v.len - 1] == '}') {
                    const inner = v[1 .. v.len - 1];
                    const lowered = try c.lower(inner, .normal);
                    if (!eq(inner, lowered)) attr.value = try fmt(c.a, "{{{s}}}", .{lowered});
                }
            }
            for (@constCast(n.events)) |*ev| ev.expression = try c.lower(ev.expression, .event);
            try c.nodes(n.children);
            try c.nodes(n.consequent);
            try c.nodes(n.alternate);
        }
    }
    fn declare(c: *Compiler, s: anytype) E!void {
        var key: S = undefined;
        const func = has(s.kind(), "FunctionDef AsyncFunctionDef");
        if (func) key = s.str("name") else if (s.target()) |t| {
            key = t.id();
            const callName = s.get("value").get("func").id();
            if (eq(callName, "component")) {
                try identifier(key);
                return;
            }
            if (eq(callName, "derived")) try c.readonly.put(key, {});
        } else return;
        try identifier(key);
        if (c.state.contains(key) or c.functions.contains(key)) return invalid;
        if (func) try c.functions.put(key, {}) else try c.state.put(key, {});
    }
    fn module(c: *Compiler, s: anytype, line: usize, imports: *std.ArrayList(ast.ComponentImport), props: *std.ArrayList(ast.PropDecl), states: *std.ArrayList(ast.StateVar), derived: *std.ArrayList(ast.DerivedVar), b: *B) E!void {
        const a = c.a;
        if (s.target()) |t| {
            const key = try a.dupe(u8, t.id());
            const v = s.get("value");
            const func = v.get("func").id();
            const args = v.list("args");
            if (v.list("keywords").len != 0) return invalid;
            if (eq(func, "component")) {
                if (args.len != 1 or !args[0].is("Constant") or !std.mem.endsWith(u8, args[0].str("value"), ".zvelte")) return invalid;
                try imports.append(a, .{ .name = key, .path = try a.dupe(u8, args[0].str("value")), .line = line });
            } else if (eq(func, "prop")) {
                if (args.len > 1) return invalid;
                try props.append(a, .{ .name = key, .default_value = if (args.len == 1) try c.literal(args[0]) else null, .line = line });
            } else if (eq(func, "derived")) {
                if (args.len != 1) return invalid;
                c.template = true;
                defer c.template = false;
                try derived.append(a, .{ .name = key, .expression = try a.dupe(u8, try c.expr(args[0])), .line = line });
            } else try states.append(a, .{ .name = key, .initial_value = try c.literal(v), .line = line, .type_name = "any" });
        } else if (has(s.kind(), "FunctionDef AsyncFunctionDef")) try c.function(s, b) else if (has(s.kind(), "Import ImportFrom")) {
            if (s.is("ImportFrom") and !eq(s.str("module"), "zvelte")) return invalid;
            for (s.list("names")) |alias| if (!alias.get("asname").none() or !has(alias.str("name"), if (s.is("Import")) "math json" else "prop component derived on_mount on_destroy effect")) return invalid;
        } else if (!s.is("Pass") and !(s.is("Expr") and s.get("value").is("Constant"))) return invalid;
    }
};
pub fn compile(a: A, scripts: []ast.ScriptBlock, imports: *std.ArrayList(ast.ComponentImport), props: *std.ArrayList(ast.PropDecl), states: *std.ArrayList(ast.StateVar), derived: *std.ArrayList(ast.DerivedVar), roots: []ast.Node) E!void {
    const Module = union(enum) { native: *fast.Node, python: *N };
    var storage: [65536]u8 = undefined;
    var scratch = std.heap.FixedBufferAllocator.init(&storage);
    var c = Compiler{ .a = a, .state = Names.init(a), .functions = Names.init(a), .readonly = Names.init(a), .locals = Names.init(a), .helpers = Names.init(a) };
    defer if (c.python_active) zv_ast_end();
    for (states.items) |v| try c.state.put(v.name, {});
    for (props.items) |v| try c.state.put(v.name, {});
    for (derived.items) |v| try c.state.put(v.name, {});
    const modules = try a.alloc(?Module, scripts.len);
    var first: ?usize = null;
    for (scripts, 0..) |script, i| {
        modules[i] = null;
        if (script.lang == .python and script.context == .client) {
            modules[i] = if (fast.parse(scratch.allocator(), script.code, false)) |m|
                .{ .native = m }
            else blk: {
                try c.ensurePython();
                break :blk .{ .python = try parse(a, script.code, false, false) orelse return invalid };
            };
            if (first == null) first = i;
        } else {
            var it = std.mem.splitScalar(u8, script.code, '\n');
            while (it.next()) |raw| {
                const l = if (std.mem.startsWith(u8, raw, "async ")) raw[6..] else raw;
                const rest = if (std.mem.startsWith(u8, l, "def ")) l[4..] else if (std.mem.startsWith(u8, l, "function ")) l[9..] else continue;
                const name = std.mem.trim(u8, rest[0 .. std.mem.findScalar(u8, rest, '(') orelse continue], " \t");
                try c.functions.put(name, {});
                if (script.lang == .python and script.context == .server) {
                    inline for (.{ "_stream", "_ws", "_ws_stream" }) |tail| try c.functions.put(try std.mem.concat(a, u8, &.{ name, tail }), {});
                }
            }
        }
    }
    for (modules) |tree| if (tree) |tree_value| {
        switch (tree_value) {
            inline else => |m| for (m.list("body")) |s| try c.declare(s),
        }
    };
    for (modules, scripts) |tree, *script| if (tree) |tree_value| {
        var b: B = .empty;
        switch (tree_value) {
            inline else => |m| for (m.list("body")) |s| {
                c.module(s, script.line, imports, props, states, derived, &b) catch |err| {
                    std.debug.print("Python frontend at script line {d} ({s})\n", .{ s.get("lineno").integer(), s.kind() });
                    return err;
                };
            },
        }
        script.lang = .js;
        script.compiled_python = true;
        script.code = b.items;
    };
    c.template = true;
    try c.nodes(roots);
    if (c.helpers.count() == 0) return;
    var code: B = .empty;
    const s = &scripts[first.?];
    try code.appendSlice(a, s.code);
    var it = std.mem.tokenizeScalar(u8, @embedFile("python_helpers.js"), '\n');
    while (it.next()) |line| {
        const key = line["function __py_".len..std.mem.findScalar(u8, line, '(').?];
        if (c.helpers.contains(key)) try code.print(a, "{s}\n", .{line});
    }
    s.code = code.items;
}

test "native expression ASTs lower identically to CPython" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    var c = Compiler{ .a = a, .state = Names.init(a), .functions = Names.init(a), .readonly = Names.init(a), .locals = Names.init(a), .helpers = Names.init(a), .template = true };
    try c.ensurePython();
    defer zv_ast_end();
    for ([_]S{ "x + 3 * y - 2", "(x + y) / 4 % 2", "len(items) + 1", "user.items[0].title.strip()", "items[:] + [True, False, None]", "greet('Hi', x, 2)", "items + [len(items)]", "2 * 3 / 4 * 5" }) |s| {
        const native = fast.parse(a, s, true) orelse return error.ExpectedNative;
        const full = (try parse(a, s, true, false)).?.get("body");
        try std.testing.expectEqualStrings(try c.expr(full), try c.expr(native));
        try std.testing.expectEqualStrings(try c.truth(full), try c.truth(native));
    }
}
