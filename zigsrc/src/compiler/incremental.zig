// Only a successful build publishes its browser state. A running server owns
// its parse cache separately so a failed edit cannot invalidate live patches.
const std = @import("std");
const ast = @import("../source/ast.zig");
const components = @import("components.zig");
const Config = @import("../config/types.zig").AppConfig;
const BuildResult = @import("codegen.zig").BuildResult;
const A = std.mem.Allocator;
const S = []const u8;
const B = std.ArrayList(u8);
fn eq(a: S, b: S) bool {
    return std.mem.eql(u8, a, b);
}
fn contains(s: S, t: S) bool {
    return std.mem.find(u8, s, t) != null;
}
fn extract(a: A, items: []const ast.Node, values: *std.ArrayList(S)) ![]const ast.Node {
    const copy = try a.dupe(ast.Node, items);
    for (copy) |*n| {
        if (n.node_type == .text) {
            n.hot_text_id = values.items.len;
            try values.append(a, n.content);
            n.content = "";
        }
        n.children = try extract(a, n.children, values);
        n.consequent = try extract(a, n.consequent, values);
        n.alternate = try extract(a, n.alternate, values);
    }
    return copy;
}
fn split(a: A, component: *ast.Component, factories: *std.ArrayList(S)) !void {
    if (component.effects.len != 0) return;
    var index: ?usize = null;
    for (component.scripts, 0..) |sc, i| if (sc.context == .client) {
        if (!sc.compiled_python or index != null) return;
        index = i;
    };
    const id = index orelse return;
    const code = component.scripts[id].code;
    if (contains(code, "navigate(")) return;
    var wrappers: B = .empty;
    var names: std.ArrayList(S) = .empty;
    var it = std.mem.tokenizeScalar(u8, code, '\n');
    while (it.next()) |line| {
        for ([_]S{ "onMount(", "onDestroy(", "$effect(" }) |hook| if (std.mem.startsWith(u8, line, hook)) return;
        const decl = if (std.mem.startsWith(u8, line, "async ")) line[6..] else line;
        if (!std.mem.startsWith(u8, decl, "function ")) continue;
        const name = decl[9 .. std.mem.findScalar(u8, decl, '(') orelse return];
        if (std.mem.startsWith(u8, name, "__py_")) {
            try wrappers.print(a, "{s}\n", .{line});
            continue;
        }
        if (!std.mem.endsWith(u8, line, "{")) return;
        for (component.derived) |d| if (contains(d.expression, try std.mem.concat(a, u8, &.{ name, "(" }))) return;
        try names.append(a, name);
        try wrappers.print(a, "{s}return __zvHandlers.{s}(...arguments);}}\n", .{ line, name });
    }
    if (names.items.len == 0) return;
    try wrappers.print(a, "const __zvHandlers=window.__zvelteBind({d},state,update,__on_scope_cleanup);\n", .{factories.items.len});
    try factories.append(a, try std.fmt.allocPrint(a, "function(state,update){{\n{s}\nreturn {{{s}}};\n}}", .{ code, try std.mem.join(a, ",", names.items) }));
    const scripts = try a.dupe(ast.ScriptBlock, component.scripts);
    scripts[id].code = wrappers.items;
    component.scripts = scripts;
}
pub const Snapshot = struct {
    arena: std.heap.ArenaAllocator,
    texts: std.ArrayList(S) = .empty,
    factories: std.ArrayList(S) = .empty,
    config: S = "",
    signature: S = "",
    server: S = "",
    js: S = "",
    css: S = "",
    active: bool = false,
    result: ?BuildResult = null,
    pub fn init(a: A) Snapshot {
        return .{ .arena = std.heap.ArenaAllocator.init(a) };
    }
    pub fn prepare(self: *Snapshot, graph: *components.ResolvedComponentGraph, cfg: *const Config) !void {
        if (!cfg.dev.hot_reload or cfg.build.ssr or cfg.routing.prerender.len > 0) return;
        for (graph.components) |entry| for (entry.component.scripts) |script| {
            if (!((script.context == .client and script.lang == .js) or (script.context == .server and script.lang == .python))) return;
        };
        const a = self.arena.allocator();
        self.active = true;
        self.config = try std.json.Stringify.valueAlloc(a, cfg, .{});
        var signature: B = .empty;
        var server: B = .empty;
        for (graph.components) |*entry| {
            var comp = &entry.component;
            comp.root_nodes = try extract(a, comp.root_nodes, &self.texts);
            try split(a, comp, &self.factories);
            for (comp.scripts) |sc| if (sc.context == .server) try server.print(a, "{d}:{s}", .{ sc.code.len, sc.code });
            try signature.appendSlice(a, try std.json.Stringify.valueAlloc(a, .{ entry.abs_path, entry.rel_path, comp.* }, .{}));
        }
        // Text slices can point into a cache entry that is replaced on the next save.
        for (self.texts.items) |*v| v.* = try a.dupe(u8, v.*);
        self.signature = signature.items;
        self.server = server.items;
    }
};
pub const Cache = struct {
    parsed: components.ParseCache,
    live: Snapshot,
    patch: ?S = null,
    pub fn init(a: A) Cache {
        return .{ .parsed = components.ParseCache.init(a), .live = Snapshot.init(a) };
    }
    pub fn deinit(self: *Cache) void {
        self.parsed.deinit();
        self.live.arena.deinit();
    }
    pub fn commit(self: *Cache, next: Snapshot, result: BuildResult, js: S, html: ?S, version: u64) !void {
        var fresh = next;
        const a = fresh.arena.allocator();
        const prev = &self.live;
        fresh.js = try a.dupe(u8, js);
        var saved = result;
        saved.js_filename = try a.dupe(u8, result.js_filename);
        saved.watch_paths = &.{};
        fresh.result = saved;
        const css = if (html) |h| blk: {
            const pos = (std.mem.find(u8, h, "<style>") orelse break :blk "") + 7;
            break :blk h[pos .. std.mem.findPos(u8, h, pos, "</style>") orelse break :blk ""];
        } else prev.css;
        fresh.css = try a.dupe(u8, css);
        var patch: ?S = null;
        if (fresh.active and prev.active and eq(fresh.config, prev.config) and eq(fresh.js, prev.js) and eq(fresh.server, prev.server) and fresh.texts.items.len == prev.texts.items.len and fresh.factories.items.len == prev.factories.items.len) {
            var texts: std.ArrayList(struct { usize, S }) = .empty;
            var modules: std.ArrayList(usize) = .empty;
            for (fresh.texts.items, 0..) |v, i| if (!eq(prev.texts.items[i], v)) try texts.append(a, .{ i, v });
            for (fresh.factories.items, 0..) |v, i| if (!eq(prev.factories.items[i], v)) try modules.append(a, i);
            patch = try std.json.Stringify.valueAlloc(a, .{ .version = version, .text = texts.items, .modules = if (modules.items.len == 0) @as(?[]const usize, null) else modules.items, .css = fresh.css }, .{});
        }
        prev.arena.deinit();
        self.live = fresh;
        self.patch = patch;
    }
};
