const std = @import("std");
const Graph = @import("components.zig").ResolvedComponentGraph;
const Node = @import("../source/ast.zig").Node;
const uno = @import("unocss.zig");
const expr = @import("expr.zig");
const eq = expr.eq;
const Env = expr.Env;
const V = expr.Value;
const S = []const u8;
const A = std.mem.Allocator;

fn decode(a: A, s: S) !S {
    if (std.mem.findScalar(u8, s, '%') == null) return s;
    const buf = try a.alloc(u8, s.len);
    var i: usize = 0;
    var n: usize = 0;
    while (i < s.len) : (n += 1) {
        if (s[i] == '%' and i + 2 < s.len and std.ascii.isHex(s[i + 1]) and std.ascii.isHex(s[i + 2])) {
            buf[n] = try std.fmt.parseInt(u8, s[i + 1 .. i + 3], 16);
            i += 3;
        } else {
            buf[n] = s[i];
            i += 1;
        }
    }
    return buf[0..n];
}
fn matches(a: A, pattern: S, path: S) !?V {
    if (pattern.len == 0) return null;
    const params = try V.object(a);
    var p = std.mem.tokenizeScalar(u8, pattern, '/');
    var q = std.mem.tokenizeScalar(u8, std.mem.trimEnd(u8, path, "/"), '/');
    while (p.next()) |seg| {
        if (eq(seg, "*")) return params;
        if (seg.len > 5 and std.mem.startsWith(u8, seg, "[...") and seg[seg.len - 1] == ']') {
            try params.obj.put(seg[4 .. seg.len - 1], V.string(try decode(a, q.rest())));
            return params;
        }
        const x = q.next() orelse return null;
        if (seg[0] == ':') try params.obj.put(seg[1..], V.string(try decode(a, x))) else if (seg.len > 2 and seg[0] == '[' and seg[seg.len - 1] == ']') try params.obj.put(seg[1 .. seg.len - 1], V.string(try decode(a, x))) else if (!eq(seg, x)) return null;
    }
    return if (q.next() == null) params else null;
}
fn attr(n: *const Node, key: S, fallback: S) S {
    for (n.attributes) |x| if (eq(x.name, key)) return x.value;
    return fallback;
}
fn val(e: *const Env, s: S) V {
    return if (s.len >= 2 and s[0] == '{' and s[s.len - 1] == '}') e.eval(s[1 .. s.len - 1]) else V.string(s);
}
fn member(s: S, keys: S) bool {
    var it = std.mem.tokenizeScalar(u8, keys, ' ');
    while (it.next()) |k| if (std.ascii.eqlIgnoreCase(k, s)) return true;
    return false;
}
fn url(s: S) S {
    for (s, 0..) |c, i| {
        if (c == '/' or c == '?' or c == '#') break;
        if (c == ':') return if (member(std.mem.trim(u8, s[0..i], " \n\t\r"), "http https mailto tel blob")) s else "#";
    }
    return s;
}
const Frame = struct { id: usize, env: *const Env, slots: []const Node = &.{}, owner: ?*const Frame = null };
const Renderer = struct {
    a: A,
    g: *const Graph,
    path: S,
    query: V,
    hash: S,
    groups: bool,
    out: std.ArrayList(u8) = .empty,
    fn add(r: *Renderer, s: S) !void {
        try r.out.appendSlice(r.a, s);
    }
    fn escape(r: *Renderer, s: S) !void {
        var last: usize = 0;
        for (s, 0..) |c, i| {
            const sub: S = switch (c) {
                '&' => "&amp;",
                '<' => "&lt;",
                '>' => "&gt;",
                '"' => "&quot;",
                '\'' => "&#39;",
                else => continue,
            };
            try r.add(s[last..i]);
            try r.add(sub);
            last = i + 1;
        }
        try r.add(s[last..]);
    }
    // Restrict raw HTML to inert formatting and a short list of attributes.
    fn raw(r: *Renderer, input: S) !void {
        var s = input;
        while (std.mem.findScalar(u8, s, '<')) |start| {
            try r.add(s[0..start]);
            s = s[start + 1 ..];
            const end = std.mem.findScalar(u8, s, '>') orelse {
                try r.add("&lt;");
                break;
            };
            const body = s[0..end];
            s = s[end + 1 ..];
            var words = std.mem.tokenizeAny(u8, body, " \n\t\r");
            const t = words.next() orelse continue;
            const tag = std.mem.trim(u8, t, "/");
            if (member(tag, "script style iframe object svg math") and t[0] != '/') {
                const close = try std.mem.concat(r.a, u8, &.{ "</", tag, ">" });
                if (std.ascii.findIgnoreCase(s, close)) |pos| s = s[pos + close.len ..] else return;
                continue;
            }
            if (!member(tag, "b i u em strong s del sub sup br hr span div p a img ul ol li small table tr td th thead tbody h1 h2 h3 h4 h5 h6 pre code blockquote mark section article header footer")) continue;
            try r.add("<");
            if (t[0] == '/') try r.add("/");
            try r.add(tag);
            while (words.next()) |w| {
                const pos = std.mem.findScalar(u8, w, '=') orelse continue;
                const key = w[0..pos];
                if (!member(key, "href src title alt class id width height")) continue;
                const v = std.mem.trim(u8, w[pos + 1 ..], "\"'");
                try r.add(" ");
                try r.add(key);
                try r.add("=\"");
                try r.escape(if (member(key, "src href")) url(v) else v);
                try r.add("\"");
            }
            try r.add(">");
        }
        try r.add(s);
    }
    fn setRoute(r: *Renderer, e: *Env, params: V) !void {
        const route_val = try V.object(r.a);
        try route_val.obj.put("path", V.string(r.path));
        try route_val.obj.put("params", params);
        try route_val.obj.put("hash", V.string(r.hash));
        try route_val.obj.put("query", r.query);
        try e.map.put("$route", route_val);
        try e.map.put("$params", params);
    }
    fn component(r: *Renderer, id: usize, caller: ?*const Frame, n: ?*const Node) anyerror!void {
        const c = r.g.components[id].component;
        var e = Env.init(r.a, null);
        try r.setRoute(&e, try V.object(r.a));
        for (c.states) |state| try e.map.put(state.name, e.eval(state.initial_value));
        for (c.scripts) |script| {
            if (script.lang != .js or script.context != .client) continue;
            var lines = std.mem.splitScalar(u8, script.code, '\n');
            while (lines.next()) |line| {
                const off: usize = if (std.mem.startsWith(u8, line, "let ") or std.mem.startsWith(u8, line, "var ")) 4 else if (std.mem.startsWith(u8, line, "const ")) 6 else continue;
                const pos = std.mem.findScalarPos(u8, line, off, '=') orelse continue;
                var decl = std.mem.splitScalar(u8, line[off..pos], ':');
                const key = std.mem.trim(u8, decl.first(), " \t");
                if (key.len > 0 and !e.map.contains(key)) try e.map.put(key, e.eval(line[pos + 1 ..]));
            }
        }
        for (c.props) |p| {
            var v = e.eval(p.default_value orelse "null");
            if (n) |el| {
                for (el.attributes) |at| if (eq(at.name, p.name)) {
                    v = val(caller.?.env, at.value);
                };
                for (el.bindings) |b| if (eq(b.property, p.name)) {
                    v = caller.?.env.get(b.variable);
                };
            }
            try e.map.put(p.name, v);
        }
        for (c.derived) |d| try e.map.put(d.name, e.eval(d.expression));
        try r.nodes(&.{ .id = id, .env = &e, .owner = caller, .slots = if (n) |el| el.children else &.{} }, c.root_nodes);
    }
    fn route(r: *Renderer, f: *const Frame, n: *const Node) anyerror!bool {
        const params = (try matches(r.a, attr(n, "path", "/"), r.path)) orelse return false;
        var e = Env.init(r.a, f.env);
        try r.setRoute(&e, params);
        var nested = f.*;
        nested.env = &e;
        try r.nodes(&nested, n.children);
        return true;
    }
    fn nodes(r: *Renderer, f: *const Frame, ns: []const Node) anyerror!void {
        for (ns) |*n| try r.node(f, n);
    }
    fn node(r: *Renderer, f: *const Frame, n: *const Node) anyerror!void {
        // Keep the same parent boundaries as the browser cursor.
        const block = switch (n.node_type) {
            .text, .dynamic_text => false,
            .element => eq(n.tag, "Router") or eq(n.tag, "Route") or r.g.components[f.id].child_imports.contains(n.tag),
            else => true,
        };
        if (block) try r.add("<span style=\"display: contents;\">");
        try r.content(f, n);
        if (block) try r.add("</span>");
    }
    fn content(r: *Renderer, f: *const Frame, n: *const Node) anyerror!void {
        const e = f.env;
        switch (n.node_type) {
            .text => return r.add(n.content),
            .dynamic_text => return r.escape(try e.eval(n.content).text(r.a)),
            .raw_html => return r.raw(try e.eval(n.content).text(r.a)),
            .if_block => return r.nodes(f, if (e.eval(n.condition orelse "true").truth()) n.consequent else n.alternate),
            .await_block => return r.nodes(f, n.children),
            .each_block => {
                const list = e.eval(n.collection orelse "[]");
                if (list == .list) {
                    var sub = Env.init(r.a, e);
                    var nested = f.*;
                    nested.env = &sub;
                    for (list.list, 0..) |item, i| {
                        try sub.map.put(n.item_name orelse "item", item);
                        if (n.index_name) |k| try sub.map.put(k, V.int(i));
                        try r.nodes(&nested, n.children);
                    }
                }
                return;
            },
            .slot => {
                var found = false;
                for (f.slots) |*slot| if (eq(attr(slot, "slot", "default"), attr(n, "name", "default"))) {
                    try r.node(f.owner.?, slot);
                    found = true;
                };
                if (!found) try r.nodes(f, n.children);
                return;
            },
            .element => {},
        }
        const loaded = r.g.components[f.id];
        if (loaded.child_imports.get(n.tag)) |id| return r.component(id, f, n);
        if (eq(n.tag, "Router")) {
            for (n.children) |*child| if (eq(child.tag, "Route") and try r.route(f, child)) break;
            return;
        }
        if (eq(n.tag, "Route")) {
            _ = try r.route(f, n);
            return;
        }
        const link = eq(n.tag, "Link");
        const tag = if (link) "a" else n.tag;
        try r.add("<");
        try r.add(tag);
        if (loaded.component.styles.len > 0) {
            try r.add(" ");
            try r.add(loaded.scope_attr);
        }
        var href = false;
        for (n.attributes) |at| {
            const key = if (link and eq(at.name, "to")) "href" else at.name;
            if (eq(key, "href")) href = true;
            try r.add(" ");
            try r.add(key);
            if (at.value.len == 0) continue;
            var s = try val(e, at.value).text(r.a);
            if (r.groups and (eq(key, "class") or try uno.isGroupedAttributifyAttr(r.a, tag, key))) s = try uno.expandVariantGroups(r.a, s);
            try r.add("=\"");
            try r.escape(if (member(key, "href src action formaction")) url(s) else s);
            try r.add("\"");
        }
        if (link and !href) try r.add(" href=\"/\"");
        for (n.bindings) |b| {
            const v = e.get(b.variable);
            if (eq(b.property, "value")) {
                try r.add(" value=\"");
                try r.escape(try v.text(r.a));
                try r.add("\"");
            }
            if (eq(b.property, "checked") and v.truth()) try r.add(" checked");
        }
        try r.add(">");
        if (!member(tag, "area base br col embed hr img input link meta param source track wbr")) {
            try r.nodes(f, n.children);
            try r.add("</");
            try r.add(tag);
            try r.add(">");
        }
    }
};
pub fn render(a: A, g: *const Graph, path: S, groups: bool) !S {
    var parts = std.mem.splitScalar(u8, path, '#');
    var loc = std.mem.splitScalar(u8, parts.first(), '?');
    const clean = loc.first();
    const query = try V.object(a);
    var pairs = std.mem.tokenizeScalar(u8, loc.rest(), '&');
    while (pairs.next()) |pair| {
        var p = std.mem.splitScalar(u8, pair, '=');
        const key = p.first();
        try query.obj.put(try decode(a, key), V.string(try decode(a, p.rest())));
    }
    var r = Renderer{ .a = a, .g = g, .path = clean, .query = query, .hash = parts.rest(), .groups = groups };
    try r.component(0, null, null);
    return r.out.items;
}
test "match named, optional rest and escaped parameters" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const p = (try matches(arena.allocator(), "/:id/[slug]/[...rest]", "/1/a%20b/c/d")).?;
    try std.testing.expectEqualStrings("a b", p.obj.get("slug").?.str);
    try std.testing.expectEqualStrings("c/d", p.obj.get("rest").?.str);
}
