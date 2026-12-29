const std = @import("std");
const Io = std.Io;
const ast = @import("../source/ast.zig");
const parser = @import("../source/parser.zig");
const cfg_types = @import("../config/types.zig");
const unocss = @import("unocss.zig");

pub const LoadedComponent = struct {
    id: usize,
    name: []const u8,
    rel_path: []const u8,
    abs_path: []const u8,
    scope_attr: []const u8,
    component: ast.Component,
    source_text: []const u8,
    child_imports: std.StringHashMap(usize),
};

pub const ResolvedComponentGraph = struct {
    components: []LoadedComponent,

    pub fn fromSingle(alloc: std.mem.Allocator, component: ast.Component, name: []const u8) !ResolvedComponentGraph {
        const scope_attr = try computeScopeAttr(alloc, name);
        const rel = try std.fmt.allocPrint(alloc, "{s}.zvelte", .{name});
        const items = try alloc.alloc(LoadedComponent, 1);
        items[0] = .{
            .id = 0,
            .name = name,
            .rel_path = rel,
            .abs_path = rel,
            .scope_attr = scope_attr,
            .component = component,
            .source_text = "",
            .child_imports = std.StringHashMap(usize).init(alloc),
        };
        return .{ .components = items };
    }

    pub fn watchPaths(self: *const ResolvedComponentGraph, alloc: std.mem.Allocator) ![]const []const u8 {
        const out = try alloc.alloc([]const u8, self.components.len);
        for (self.components, 0..) |c, idx| out[idx] = c.abs_path;
        return out;
    }
};

pub fn computeScopeAttr(alloc: std.mem.Allocator, key: []const u8) ![]const u8 {
    var hash: u32 = 0x811c9dc5;
    for (key) |b| {
        hash ^= b;
        hash *%= 0x01000193;
    }
    return try std.fmt.allocPrint(alloc, "data-zv-{x:0>6}", .{hash & 0x00ff_ffff});
}

pub const GraphError = error{
    ImportedComponentNotFound,
    CircularComponentImport,
    ParseError,
    OutOfMemory,
};

// Parsed components own their source. Replace an arena only after parsing
// succeeds. Generation-specific text IDs and wrappers live in a separate copy.
pub const ParseCache = struct {
    const Entry = struct { arena: std.heap.ArenaAllocator, source: []const u8, value: ast.Component, seen: bool = true };
    entries: std.StringHashMap(Entry),
    hits: usize = 0,
    pub fn init(a: std.mem.Allocator) ParseCache {
        return .{ .entries = std.StringHashMap(Entry).init(a) };
    }
    pub fn deinit(self: *ParseCache) void {
        var it = self.entries.iterator();
        while (it.next()) |e| {
            e.value_ptr.arena.deinit();
            self.entries.allocator.free(e.key_ptr.*);
        }
        self.entries.deinit();
    }
    fn begin(self: *ParseCache) void {
        self.hits = 0;
        var it = self.entries.valueIterator();
        while (it.next()) |entry| entry.seen = false;
    }
    fn finish(self: *ParseCache, a: std.mem.Allocator) !void {
        var obsolete: std.ArrayList([]const u8) = .empty;
        var it = self.entries.iterator();
        while (it.next()) |e| if (!e.value_ptr.seen) {
            try obsolete.append(a, e.key_ptr.*);
        };
        for (obsolete.items) |k| {
            var old = self.entries.fetchRemove(k).?;
            old.value.arena.deinit();
            self.entries.allocator.free(k);
        }
    }
    fn load(self: *ParseCache, path: []const u8, source: []const u8) !ast.Component {
        if (self.entries.getPtr(path)) |cached| {
            if (std.mem.eql(u8, cached.source, source)) {
                cached.seen = true;
                self.hits += 1;
                return cached.value;
            }
        }
        const parent = self.entries.allocator;
        var arena = std.heap.ArenaAllocator.init(parent);
        errdefer arena.deinit();
        const a = arena.allocator();
        const src = try a.dupe(u8, source);
        const parsed = try parser.parseComponent(a, src);
        const record = Entry{ .source = src, .arena = arena, .value = parsed };
        if (self.entries.getPtr(path)) |old| {
            old.arena.deinit();
            old.* = record;
        } else {
            const key = try parent.dupe(u8, path);
            errdefer parent.free(key);
            try self.entries.put(key, record);
        }
        return parsed;
    }
};
pub fn loadComponentGraph(alloc: std.mem.Allocator, io: Io, project_dir_path: []const u8, entry_rel: []const u8) !ResolvedComponentGraph {
    return loadCached(alloc, io, project_dir_path, entry_rel, null);
}
pub fn loadCached(
    alloc: std.mem.Allocator,
    io: Io,
    project_dir_path: []const u8,
    entry_rel: []const u8,
    cache: ?*ParseCache,
) !ResolvedComponentGraph {
    if (cache) |c| c.begin();
    const cwd = Io.Dir.cwd();
    const project_canon = cwd.realPathFileAlloc(io, project_dir_path, alloc) catch project_dir_path;
    const entry_path = try Io.Dir.path.join(alloc, &.{ project_dir_path, entry_rel });

    var components: std.ArrayList(LoadedComponent) = .empty;
    var path_to_id = std.StringHashMap(usize).init(alloc);
    var visiting: std.ArrayList([]const u8) = .empty;

    _ = try loadRecursive(
        alloc,
        io,
        cwd,
        project_canon,
        entry_path,
        "Root",
        entry_rel,
        &components,
        &path_to_id,
        &visiting,
        cache,
    );
    if (cache) |c| try c.finish(alloc);

    return .{ .components = components.items };
}

fn loadRecursive(
    alloc: std.mem.Allocator,
    io: Io,
    cwd: Io.Dir,
    project_canon: []const u8,
    file_path: []const u8,
    comp_name: []const u8,
    rel_hint: []const u8,
    components: *std.ArrayList(LoadedComponent),
    path_to_id: *std.StringHashMap(usize),
    visiting: *std.ArrayList([]const u8),
    cache: ?*ParseCache,
) !usize {
    const canon_z = cwd.realPathFileAlloc(io, file_path, alloc) catch return GraphError.ImportedComponentNotFound;
    const canon: []const u8 = canon_z;

    for (visiting.items) |v| {
        if (std.mem.eql(u8, v, canon)) return GraphError.CircularComponentImport;
    }
    if (path_to_id.get(canon)) |existing| return existing;

    try visiting.append(alloc, canon);
    errdefer _ = visiting.pop();

    const source_text = cwd.readFileAlloc(io, canon, alloc, .unlimited) catch return GraphError.ImportedComponentNotFound;
    const parsed = (if (cache) |c| c.load(canon, source_text) else parser.parseComponent(alloc, source_text)) catch return GraphError.ParseError;

    var rel_path: []const u8 = rel_hint;
    if (std.mem.startsWith(u8, canon, project_canon)) {
        var sliced = canon[project_canon.len..];
        if (sliced.len > 0 and (sliced[0] == '/' or sliced[0] == '\\')) sliced = sliced[1..];
        const duped = try alloc.dupe(u8, sliced);
        for (duped) |*b| {
            if (b.* == '\\') b.* = '/';
        }
        rel_path = duped;
    }

    const my_id = components.items.len;
    try components.append(alloc, .{
        .id = my_id,
        .name = comp_name,
        .rel_path = rel_path,
        .abs_path = canon,
        .scope_attr = try computeScopeAttr(alloc, rel_path),
        .component = parsed,
        .source_text = source_text,
        .child_imports = std.StringHashMap(usize).init(alloc),
    });
    try path_to_id.put(canon, my_id);

    const parent_dir = Io.Dir.path.dirname(canon) orelse project_canon;
    var child_map = std.StringHashMap(usize).init(alloc);

    for (parsed.imports) |imp| {
        const child_file = try Io.Dir.path.join(alloc, &.{ parent_dir, imp.path });
        const child_id = try loadRecursive(
            alloc,
            io,
            cwd,
            project_canon,
            child_file,
            imp.name,
            imp.path,
            components,
            path_to_id,
            visiting,
            cache,
        );
        try child_map.put(imp.name, child_id);
    }

    components.items[my_id].child_imports = child_map;
    _ = visiting.pop();
    return my_id;
}

fn trimAscii(s: []const u8) []const u8 {
    return std.mem.trim(u8, s, " \t\r\n");
}

fn isWs(b: u8) bool {
    return b == ' ' or b == '\t' or b == '\n' or b == '\r';
}

pub fn compileGraphStyles(
    alloc: std.mem.Allocator,
    io: ?Io,
    graph: *const ResolvedComponentGraph,
    tw_cfg: *const cfg_types.TailwindConfig,
    uno_cfg: *const cfg_types.UnoCssConfig,
    project_dir_path: ?[]const u8,
) !unocss.UnifiedCssOutput {
    if (graph.components.len == 0) {
        return .{
            .processed_custom_style = "",
            .base_css = "",
            .utilities_css = "",
            .tailwind_utilities = 0,
            .unocss_rules = 0,
        };
    }

    var all_nodes: std.ArrayList(ast.Node) = .empty;
    var directive_lines: std.ArrayList(u8) = .empty;
    var scoped_blocks: std.ArrayList(u8) = .empty;

    for (graph.components) |loaded| {
        try all_nodes.appendSlice(alloc, loaded.component.root_nodes);
        if (trimAscii(loaded.component.styles).len > 0) {
            const st = loaded.component.styles;
            const is_cli_css = (uno_cfg.enabled and std.mem.eql(u8, uno_cfg.mode, "cli")) or
                (!uno_cfg.explicit and tw_cfg.enabled and std.mem.eql(u8, tw_cfg.mode, "cli"));
            const has_directives = is_cli_css or
                std.mem.findScalar(u8, st, '@') != null or
                std.mem.find(u8, st, "--at-apply:") != null or
                std.mem.find(u8, st, "theme(") != null or
                std.mem.findScalar(u8, st, '\r') != null;
            const processed_style = if (has_directives) blk: {
                var dir_comp = ast.Component{ .styles = st };
                const dir_out = try unocss.compileAllStyles(alloc, io, &dir_comp, tw_cfg, uno_cfg, project_dir_path);
                break :blk dir_out.processed_custom_style;
            } else trimAscii(st);
            if (trimAscii(processed_style).len > 0) {
                const scoped = try scopeComponentCss(alloc, processed_style, loaded.scope_attr);
                if (trimAscii(scoped).len > 0) {
                    if (scoped_blocks.items.len > 0) try scoped_blocks.append(alloc, '\n');
                    try scoped_blocks.appendSlice(alloc, scoped);
                }
            }
            var lines = std.mem.splitScalar(u8, loaded.component.styles, '\n');
            while (lines.next()) |raw_line| {
                const line = std.mem.trimEnd(u8, raw_line, "\r");
                const t = trimAscii(line);
                if (std.mem.startsWith(u8, t, "@apply ") or
                    std.mem.find(u8, t, "--at-apply:") != null or
                    std.mem.startsWith(u8, t, "@tailwind ") or
                    std.mem.startsWith(u8, t, "@unocss") or
                    std.mem.startsWith(u8, t, "@import "))
                {
                    try directive_lines.appendSlice(alloc, line);
                    try directive_lines.append(alloc, '\n');
                }
            }
        }
    }

    const combined = ast.Component{
        .root_nodes = all_nodes.items,
        .styles = directive_lines.items,
    };
    const unified = try unocss.compileAllStyles(alloc, io, &combined, tw_cfg, uno_cfg, project_dir_path);
    return .{
        .processed_custom_style = scoped_blocks.items,
        .base_css = unified.base_css,
        .utilities_css = unified.utilities_css,
        .tailwind_utilities = unified.tailwind_utilities,
        .unocss_rules = unified.unocss_rules,
    };
}

pub fn scopeComponentCss(alloc: std.mem.Allocator, css: []const u8, scope_attr: []const u8) ![]const u8 {
    var out: std.ArrayList(u8) = .empty;
    try out.ensureTotalCapacity(alloc, css.len + 64);
    var i: usize = 0;

    while (i < css.len) {
        while (i < css.len and isWs(css[i])) : (i += 1) {
            try out.append(alloc, css[i]);
        }
        if (i >= css.len) break;

        if (i + 1 < css.len and css[i] == '/' and css[i + 1] == '*') {
            try out.appendSlice(alloc, "/*");
            i += 2;
            while (i + 1 < css.len and !(css[i] == '*' and css[i + 1] == '/')) : (i += 1) {
                try out.append(alloc, css[i]);
            }
            if (i + 1 < css.len) {
                try out.appendSlice(alloc, "*/");
                i += 2;
            }
            continue;
        }

        const hdr_start = i;
        var in_q: ?u8 = null;
        while (i < css.len) {
            const c = css[i];
            if (in_q) |q| {
                if (c == '\\' and i + 1 < css.len) {
                    i += 2;
                    continue;
                }
                if (c == q) in_q = null;
                i += 1;
            } else if (c == '\'' or c == '"') {
                in_q = c;
                i += 1;
            } else if (c == '{' or c == ';') {
                break;
            } else {
                i += 1;
            }
        }

        const header = css[hdr_start..i];
        const hdr_trim = trimAscii(header);
        if (i >= css.len) {
            try out.appendSlice(alloc, header);
            break;
        }

        if (css[i] == ';') {
            try out.appendSlice(alloc, header);
            try out.append(alloc, ';');
            i += 1;
            continue;
        }

        i += 1;
        const body_start = i;
        var depth: usize = 1;
        var b_q: ?u8 = null;
        while (i < css.len and depth > 0) {
            const c = css[i];
            if (b_q) |q| {
                if (c == '\\' and i + 1 < css.len) {
                    i += 2;
                    continue;
                }
                if (c == q) b_q = null;
            } else if (c == '\'' or c == '"') {
                b_q = c;
            } else if (c == '{') {
                depth += 1;
            } else if (c == '}') {
                depth -= 1;
                if (depth == 0) break;
            }
            i += 1;
        }
        const body = css[body_start..i];
        if (i < css.len and css[i] == '}') i += 1;

        var lower_buf: [32]u8 = undefined;
        const n_chk = @min(hdr_trim.len, 32);
        for (hdr_trim[0..n_chk], 0..) |b, k| lower_buf[k] = std.ascii.toLower(b);
        const hdr_lower_head = lower_buf[0..n_chk];

        if (std.mem.startsWith(u8, hdr_lower_head, "@keyframes") or
            std.mem.startsWith(u8, hdr_lower_head, "@-webkit-keyframes") or
            std.mem.startsWith(u8, hdr_lower_head, "@font-face") or
            std.mem.startsWith(u8, hdr_lower_head, "@page"))
        {
            try out.appendSlice(alloc, hdr_trim);
            try out.appendSlice(alloc, " {");
            try out.appendSlice(alloc, body);
            try out.append(alloc, '}');
        } else if (hdr_trim.len > 0 and hdr_trim[0] == '@') {
            try out.appendSlice(alloc, hdr_trim);
            try out.appendSlice(alloc, " {\n");
            try out.appendSlice(alloc, try scopeComponentCss(alloc, body, scope_attr));
            try out.appendSlice(alloc, "\n}");
        } else {
            const scoped_sel = try scopeSelectorList(alloc, hdr_trim, scope_attr);
            try out.appendSlice(alloc, scoped_sel);
            try out.appendSlice(alloc, " {");
            try out.appendSlice(alloc, body);
            try out.append(alloc, '}');
        }
    }

    return trimAscii(out.items);
}

fn scopeSelectorList(alloc: std.mem.Allocator, selector_list: []const u8, scope_attr: []const u8) ![]const u8 {
    var out: std.ArrayList(u8) = .empty;
    var start: usize = 0;
    var paren: usize = 0;
    var bracket: usize = 0;
    var in_q: ?u8 = null;
    var esc = false;
    var first = true;

    for (selector_list, 0..) |c, idx| {
        if (in_q) |q| {
            if (esc) {
                esc = false;
            } else if (c == '\\') {
                esc = true;
            } else if (c == q) {
                in_q = null;
            }
        } else {
            switch (c) {
                '\'', '"' => in_q = c,
                '(' => paren += 1,
                ')' => if (paren > 0) {
                    paren -= 1;
                },
                '[' => bracket += 1,
                ']' => if (bracket > 0) {
                    bracket -= 1;
                },
                ',' => if (paren == 0 and bracket == 0) {
                    if (!first) try out.appendSlice(alloc, ", ");
                    first = false;
                    try out.appendSlice(alloc, try scopeSingleSelector(alloc, trimAscii(selector_list[start..idx]), scope_attr));
                    start = idx + 1;
                },
                else => {},
            }
        }
    }
    if (!first) try out.appendSlice(alloc, ", ");
    try out.appendSlice(alloc, try scopeSingleSelector(alloc, trimAscii(selector_list[start..]), scope_attr));
    return out.items;
}

fn scopeSingleSelector(alloc: std.mem.Allocator, sel: []const u8, scope_attr: []const u8) ![]const u8 {
    if (sel.len == 0) return "";
    var out: std.ArrayList(u8) = .empty;
    try out.ensureTotalCapacity(alloc, sel.len + 24);
    var i: usize = 0;
    while (i < sel.len) {
        const c = sel[i];
        if (isWs(c) or c == '>' or c == '+' or c == '~') {
            try out.append(alloc, c);
            i += 1;
            continue;
        }
        const seg_start = i;
        var p_depth: usize = 0;
        var b_depth: usize = 0;
        var in_q: ?u8 = null;
        while (i < sel.len) {
            const sc = sel[i];
            if (in_q) |q| {
                if (sc == '\\' and i + 1 < sel.len) {
                    i += 2;
                    continue;
                }
                if (sc == q) in_q = null;
            } else {
                switch (sc) {
                    '\'', '"' => in_q = sc,
                    '(' => p_depth += 1,
                    ')' => if (p_depth > 0) {
                        p_depth -= 1;
                    },
                    '[' => b_depth += 1,
                    ']' => if (b_depth > 0) {
                        b_depth -= 1;
                    },
                    else => {
                        if (p_depth == 0 and b_depth == 0 and (isWs(sc) or sc == '>' or sc == '+' or sc == '~')) break;
                    },
                }
            }
            i += 1;
        }
        try out.appendSlice(alloc, try scopeCompoundSegment(alloc, sel[seg_start..i], scope_attr));
    }
    return out.items;
}

fn scopeCompoundSegment(alloc: std.mem.Allocator, seg: []const u8, scope_attr: []const u8) ![]const u8 {
    if (std.mem.startsWith(u8, seg, ":global(") and std.mem.endsWith(u8, seg, ")")) {
        return seg[":global(".len .. seg.len - 1];
    }
    if (std.ascii.eqlIgnoreCase(seg, ":root") or
        std.ascii.eqlIgnoreCase(seg, "html") or
        std.ascii.eqlIgnoreCase(seg, "body") or
        std.mem.eql(u8, seg, "*"))
    {
        return seg;
    }

    var bracket: usize = 0;
    var in_q: ?u8 = null;
    var insert_at: ?usize = null;
    var prev_bs = false;

    for (seg, 0..) |ch, idx| {
        if (in_q) |q| {
            if (prev_bs) {
                prev_bs = false;
            } else if (ch == '\\') {
                prev_bs = true;
            } else if (ch == q) {
                in_q = null;
            }
        } else {
            switch (ch) {
                '\'', '"' => in_q = ch,
                '[' => bracket += 1,
                ']' => if (bracket > 0) {
                    bracket -= 1;
                },
                ':' => if (bracket == 0) {
                    if (idx > 0 and seg[idx - 1] == '\\') continue;
                    insert_at = idx;
                    break;
                },
                else => {},
            }
        }
    }

    if (insert_at) |pos| {
        return try std.fmt.allocPrint(alloc, "{s}[{s}]{s}", .{ seg[0..pos], scope_attr, seg[pos..] });
    }
    return try std.fmt.allocPrint(alloc, "{s}[{s}]", .{ seg, scope_attr });
}

pub const LineMapping = ?struct { src_idx: usize, src_line: usize };

const b64_chars = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn encodeVlq(alloc: std.mem.Allocator, value: i32, out: *std.ArrayList(u8)) !void {
    var vlq: u32 = if (value < 0)
        ((@as(u32, @intCast(-value))) << 1) | 1
    else
        (@as(u32, @intCast(value))) << 1;

    while (true) {
        var digit: usize = @intCast(vlq & 0x1f);
        vlq >>= 5;
        if (vlq > 0) digit |= 0x20;
        try out.append(alloc, b64_chars[digit]);
        if (vlq == 0) break;
    }
}

fn appendJsonEscaped(alloc: std.mem.Allocator, out: *std.ArrayList(u8), s: []const u8) !void {
    for (s) |ch| {
        switch (ch) {
            '\\' => try out.appendSlice(alloc, "\\\\"),
            '"' => try out.appendSlice(alloc, "\\\""),
            '\n' => try out.appendSlice(alloc, "\\n"),
            '\r' => try out.appendSlice(alloc, "\\r"),
            '\t' => try out.appendSlice(alloc, "\\t"),
            else => {
                if (ch < 0x20) {
                    var ubuf: [6]u8 = undefined;
                    const ustr = std.fmt.bufPrint(&ubuf, "\\u{x:0>4}", .{ch}) catch unreachable;
                    try out.appendSlice(alloc, ustr);
                } else {
                    try out.append(alloc, ch);
                }
            },
        }
    }
}

pub const SourceMapBuilder = struct {
    pub fn build(
        alloc: std.mem.Allocator,
        file_name: []const u8,
        sources: []const []const u8,
        sources_content: []const []const u8,
        line_mappings: []const LineMapping,
    ) ![]const u8 {
        var mappings: std.ArrayList(u8) = .empty;
        try mappings.ensureTotalCapacity(alloc, line_mappings.len * 6);
        var prev_src_idx: i32 = 0;
        var prev_src_line: i32 = 0;

        for (line_mappings, 0..) |m_opt, out_idx| {
            if (out_idx > 0) try mappings.append(alloc, ';');
            if (m_opt) |m| {
                try encodeVlq(alloc, 0, &mappings);
                const s_idx: i32 = @intCast(m.src_idx);
                const s_line: i32 = @intCast(m.src_line);
                try encodeVlq(alloc, s_idx - prev_src_idx, &mappings);
                try encodeVlq(alloc, s_line - prev_src_line, &mappings);
                try encodeVlq(alloc, 0, &mappings);
                prev_src_idx = s_idx;
                prev_src_line = s_line;
            }
        }

        var out: std.ArrayList(u8) = .empty;
        try out.appendSlice(alloc, "{\n  \"version\": 3,\n  \"file\": \"");
        try appendJsonEscaped(alloc, &out, file_name);
        try out.appendSlice(alloc, "\",\n  \"sources\": [");
        for (sources, 0..) |src, idx| {
            if (idx > 0) try out.appendSlice(alloc, ", ");
            try out.append(alloc, '"');
            try appendJsonEscaped(alloc, &out, src);
            try out.append(alloc, '"');
        }
        try out.appendSlice(alloc, "],\n  \"sourcesContent\": [");
        for (sources_content, 0..) |cnt, idx| {
            if (idx > 0) try out.appendSlice(alloc, ", ");
            try out.append(alloc, '"');
            try appendJsonEscaped(alloc, &out, cnt);
            try out.append(alloc, '"');
        }
        try out.appendSlice(alloc, "],\n  \"names\": [],\n  \"mappings\": \"");
        try out.appendSlice(alloc, mappings.items);
        try out.appendSlice(alloc, "\"\n}\n");
        return out.items;
    }
};

test "scopeComponentCss and SourceMapBuilder" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    const scoped = try scopeComponentCss(alloc, ".card:hover { color: red; } :global(body) { margin: 0; }", "data-zv-abcdef");
    try std.testing.expect(std.mem.find(u8, scoped, ".card[data-zv-abcdef]:hover") != null);
    try std.testing.expect(std.mem.find(u8, scoped, "body { margin: 0; }") != null);

    const sm = try SourceMapBuilder.build(alloc, "app.js", &.{"app.zvelte"}, &.{"<p>hi</p>"}, &.{
        .{ .src_idx = 0, .src_line = 0 },
        .{ .src_idx = 0, .src_line = 2 },
    });
    try std.testing.expect(std.mem.find(u8, sm, "\"mappings\": \"AAAA;AAEA\"") != null);
}
