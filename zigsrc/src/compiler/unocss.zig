const std = @import("std");
const Io = std.Io;
const ast = @import("../source/ast.zig");
const cfg_types = @import("../config/types.zig");
const tw = @import("tailwind.zig");

pub const UnifiedCssOutput = struct {
    processed_custom_style: []const u8,
    base_css: []const u8,
    utilities_css: []const u8,
    tailwind_utilities: usize,
    unocss_rules: usize,
};

const CandidateMeta = struct {
    token: []const u8,
    from_variant_group: bool,
};

const AttributifyEntry = struct {
    attr_name: []const u8,
    value_token: ?[]const u8,
};

const attributify_prefixes = std.StaticStringMap(void).initComptime(.{
    .{ "flex", {} },     .{ "grid", {} },      .{ "p", {} },          .{ "pa", {} },       .{ "m", {} },
    .{ "ma", {} },       .{ "space", {} },     .{ "gap", {} },        .{ "text", {} },     .{ "c", {} },
    .{ "color", {} },    .{ "font", {} },      .{ "fw", {} },         .{ "fs", {} },       .{ "lh", {} },
    .{ "ws", {} },       .{ "ta", {} },        .{ "bg", {} },         .{ "border", {} },   .{ "b", {} },
    .{ "bx", {} },       .{ "by", {} },        .{ "bt", {} },         .{ "br", {} },       .{ "bb", {} },
    .{ "bl", {} },       .{ "rounded", {} },   .{ "rd", {} },         .{ "shadow", {} },   .{ "ring", {} },
    .{ "op", {} },       .{ "opacity", {} },   .{ "divide", {} },     .{ "from", {} },     .{ "via", {} },
    .{ "to", {} },       .{ "w", {} },         .{ "h", {} },          .{ "min-w", {} },    .{ "min-h", {} },
    .{ "max-w", {} },    .{ "max-h", {} },     .{ "size", {} },       .{ "pos", {} },      .{ "inset", {} },
    .{ "top", {} },      .{ "right", {} },     .{ "bottom", {} },     .{ "left", {} },     .{ "z", {} },
    .{ "overflow", {} }, .{ "of", {} },        .{ "transition", {} }, .{ "duration", {} }, .{ "delay", {} },
    .{ "animate", {} },  .{ "cursor", {} },    .{ "cur", {} },        .{ "select", {} },   .{ "scale", {} },
    .{ "rotate", {} },   .{ "translate", {} }, .{ "items", {} },      .{ "justify", {} },  .{ "content", {} },
    .{ "self", {} },     .{ "place", {} },     .{ "col", {} },        .{ "row", {} },      .{ "aspect", {} },
    .{ "backdrop", {} }, .{ "blur", {} },      .{ "brightness", {} }, .{ "contrast", {} }, .{ "drop-shadow", {} },
});

const variant_prefixes = std.StaticStringMap(void).initComptime(.{
    .{ "hover", {} },        .{ "focus", {} },        .{ "focus-visible", {} }, .{ "focus-within", {} },
    .{ "active", {} },       .{ "visited", {} },      .{ "disabled", {} },      .{ "enabled", {} },
    .{ "checked", {} },      .{ "first", {} },        .{ "last", {} },          .{ "odd", {} },
    .{ "even", {} },         .{ "open", {} },         .{ "dark", {} },          .{ "sm", {} },
    .{ "md", {} },           .{ "lg", {} },           .{ "xl", {} },            .{ "2xl", {} },
    .{ "max-sm", {} },       .{ "max-md", {} },       .{ "max-lg", {} },        .{ "max-xl", {} },
    .{ "max-2xl", {} },      .{ "lt-sm", {} },        .{ "lt-md", {} },         .{ "lt-lg", {} },
    .{ "lt-xl", {} },        .{ "lt-2xl", {} },       .{ "group-hover", {} },   .{ "group-focus", {} },
    .{ "group-active", {} }, .{ "peer-checked", {} }, .{ "peer-focus", {} },    .{ "before", {} },
    .{ "after", {} },        .{ "placeholder", {} },  .{ "hocus", {} },         .{ "children", {} },
    .{ "not-first", {} },    .{ "not-last", {} },     .{ "not-disabled", {} },  .{ "not-checked", {} },
});

const svg_tags = std.StaticStringMap(void).initComptime(.{
    .{ "svg", {} },  .{ "path", {} },    .{ "circle", {} },   .{ "rect", {} },
    .{ "line", {} }, .{ "polygon", {} }, .{ "polyline", {} }, .{ "ellipse", {} },
    .{ "g", {} },    .{ "defs", {} },    .{ "use", {} },
});

const svg_attrs = std.StaticStringMap(void).initComptime(.{
    .{ "xmlns", {} },        .{ "viewbox", {} },        .{ "fill", {} },            .{ "stroke", {} },
    .{ "stroke-width", {} }, .{ "stroke-linecap", {} }, .{ "stroke-linejoin", {} }, .{ "d", {} },
    .{ "cx", {} },           .{ "cy", {} },             .{ "r", {} },               .{ "x", {} },
    .{ "y", {} },            .{ "x1", {} },             .{ "y1", {} },              .{ "x2", {} },
    .{ "y2", {} },           .{ "points", {} },
});

const standard_html_attrs = std.StaticStringMap(void).initComptime(.{
    .{ "type", {} },            .{ "id", {} },           .{ "name", {} },      .{ "href", {} },
    .{ "src", {} },             .{ "alt", {} },          .{ "title", {} },     .{ "value", {} },
    .{ "placeholder", {} },     .{ "class", {} },        .{ "style", {} },     .{ "for", {} },
    .{ "action", {} },          .{ "method", {} },       .{ "rel", {} },       .{ "target", {} },
    .{ "role", {} },            .{ "tabindex", {} },     .{ "disabled", {} },  .{ "checked", {} },
    .{ "readonly", {} },        .{ "required", {} },     .{ "multiple", {} },  .{ "selected", {} },
    .{ "hidden", {} },          .{ "open", {} },         .{ "autofocus", {} }, .{ "controls", {} },
    .{ "loop", {} },            .{ "muted", {} },        .{ "rows", {} },      .{ "cols", {} },
    .{ "colspan", {} },         .{ "rowspan", {} },      .{ "min", {} },       .{ "max", {} },
    .{ "step", {} },            .{ "pattern", {} },      .{ "width", {} },     .{ "height", {} },
    .{ "accept", {} },          .{ "autocomplete", {} }, .{ "enctype", {} },   .{ "novalidate", {} },
    .{ "download", {} },        .{ "lang", {} },         .{ "dir", {} },       .{ "slot", {} },
    .{ "part", {} },            .{ "is", {} },           .{ "draggable", {} }, .{ "spellcheck", {} },
    .{ "contenteditable", {} },
});

fn stripUnocssPrefix(s: []const u8) struct { clean: []const u8, had_un: bool } {
    if (std.mem.startsWith(u8, s, "un-")) {
        return .{ .clean = s[3..], .had_un = true };
    }
    return .{ .clean = s, .had_un = false };
}

fn lowerBuf(alloc: std.mem.Allocator, s: []const u8) ![]const u8 {
    var has_upper = false;
    for (s) |b| {
        if (b >= 'A' and b <= 'Z') {
            has_upper = true;
            break;
        }
    }
    if (!has_upper) return s;
    const buf = try alloc.dupe(u8, s);
    for (buf) |*b| b.* = std.ascii.toLower(b.*);
    return buf;
}

pub fn isStandardHtmlAttr(alloc: std.mem.Allocator, tag: []const u8, name: []const u8) !bool {
    const lower = try lowerBuf(alloc, name);
    if (std.mem.startsWith(u8, lower, "on") or
        std.mem.startsWith(u8, lower, "aria-") or
        std.mem.startsWith(u8, lower, "data-") or
        std.mem.startsWith(u8, lower, "bind:") or
        std.mem.startsWith(u8, lower, "use:") or
        std.mem.startsWith(u8, lower, "in:") or
        std.mem.startsWith(u8, lower, "out:") or
        std.mem.startsWith(u8, lower, "transition:"))
    {
        return true;
    }
    if ((std.mem.eql(u8, tag, "input") or std.mem.eql(u8, tag, "select")) and std.mem.eql(u8, lower, "size")) {
        return true;
    }
    if (svg_tags.has(tag) and svg_attrs.has(lower)) return true;
    return standard_html_attrs.has(lower);
}

pub fn isGroupedAttributifyAttr(alloc: std.mem.Allocator, tag: []const u8, attr_name: []const u8) !bool {
    if (try isStandardHtmlAttr(alloc, tag, attr_name)) return false;
    const stripped = stripUnocssPrefix(attr_name);
    return stripped.had_un or attributify_prefixes.has(stripped.clean) or variant_prefixes.has(stripped.clean);
}

fn splitGroupTokens(alloc: std.mem.Allocator, input: []const u8) ![]const []const u8 {
    var tokens: std.ArrayList([]const u8) = .empty;
    var start: ?usize = null;
    var paren_depth: usize = 0;
    var bracket_depth: usize = 0;

    for (input, 0..) |ch, idx| {
        switch (ch) {
            '[' => {
                if (start == null) start = idx;
                bracket_depth += 1;
            },
            ']' => {
                if (bracket_depth > 0) bracket_depth -= 1;
            },
            '(' => {
                if (bracket_depth == 0) {
                    if (start == null) start = idx;
                    paren_depth += 1;
                }
            },
            ')' => {
                if (bracket_depth == 0 and paren_depth > 0) paren_depth -= 1;
            },
            ' ', '\t', '\n', '\r' => {
                if (paren_depth == 0 and bracket_depth == 0) {
                    if (start) |s| {
                        try tokens.append(alloc, input[s..idx]);
                        start = null;
                    }
                }
            },
            else => {
                if (start == null) start = idx;
            },
        }
    }
    if (start) |s| {
        try tokens.append(alloc, input[s..]);
    }
    return tokens.items;
}

fn expandSingleToken(alloc: std.mem.Allocator, tok: []const u8, depth: usize) ![]const []const u8 {
    if (depth >= 16) return try alloc.dupe([]const u8, &.{tok});

    var bracket_depth: usize = 0;
    var open_idx: ?usize = null;
    for (tok, 0..) |b, i| {
        if (b == '[') {
            bracket_depth += 1;
        } else if (b == ']') {
            if (bracket_depth > 0) bracket_depth -= 1;
        } else if (b == '(' and bracket_depth == 0 and i > 0 and tok[i - 1] == ':') {
            open_idx = i;
            break;
        }
    }

    const lparen = open_idx orelse return try alloc.dupe([]const u8, &.{tok});
    const prefix = tok[0 .. lparen - 1];
    if (prefix.len == 0) return try alloc.dupe([]const u8, &.{tok});

    var paren_depth: usize = 0;
    var b_depth: usize = 0;
    var close_idx: ?usize = null;
    var i = lparen;
    while (i < tok.len) : (i += 1) {
        const b = tok[i];
        if (b == '[') {
            b_depth += 1;
        } else if (b == ']') {
            if (b_depth > 0) b_depth -= 1;
        } else if (b == '(' and b_depth == 0) {
            paren_depth += 1;
        } else if (b == ')' and b_depth == 0) {
            if (paren_depth > 0) paren_depth -= 1;
            if (paren_depth == 0) {
                close_idx = i;
                break;
            }
        }
    }

    const rparen = close_idx orelse return try alloc.dupe([]const u8, &.{tok});
    const suffix = tok[rparen + 1 ..];
    if (suffix.len > 0 and !std.mem.eql(u8, suffix, "!")) {
        return try alloc.dupe([]const u8, &.{tok});
    }

    const inner = tok[lparen + 1 .. rparen];
    const pieces = try splitGroupTokens(alloc, inner);
    var out: std.ArrayList([]const u8) = .empty;
    for (pieces) |piece| {
        const sub = try expandSingleToken(alloc, piece, depth + 1);
        for (sub) |expanded| {
            if (std.mem.eql(u8, suffix, "!") and !std.mem.endsWith(u8, expanded, "!")) {
                try out.append(alloc, try std.fmt.allocPrint(alloc, "{s}:{s}!", .{ prefix, expanded }));
            } else {
                try out.append(alloc, try std.fmt.allocPrint(alloc, "{s}:{s}", .{ prefix, expanded }));
            }
        }
    }

    if (out.items.len == 0) return try alloc.dupe([]const u8, &.{tok});
    return out.items;
}

pub fn expandVariantGroups(alloc: std.mem.Allocator, input: []const u8) ![]const u8 {
    if (std.mem.findScalar(u8, input, '(') == null) {
        if (input.len == 0) return input;
        if (!isAsciiWs(input[0]) and !isAsciiWs(input[input.len - 1])) {
            var clean = true;
            var prev_sp = false;
            for (input) |c| {
                if (c == ' ') {
                    if (prev_sp) {
                        clean = false;
                        break;
                    }
                    prev_sp = true;
                } else if (c == '\t' or c == '\n' or c == '\r') {
                    clean = false;
                    break;
                } else {
                    prev_sp = false;
                }
            }
            if (clean) return input;
        }
    }
    const toks = try splitGroupTokens(alloc, input);
    var out: std.ArrayList(u8) = .empty;
    var first = true;
    for (toks) |tok| {
        const exp = try expandSingleToken(alloc, tok, 0);
        for (exp) |item| {
            if (!first) try out.append(alloc, ' ');
            first = false;
            try out.appendSlice(alloc, item);
        }
    }
    return out.items;
}

fn isAsciiWs(c: u8) bool {
    return c == ' ' or c == '\t' or c == '\n' or c == '\r';
}

pub fn expandVariantGroupsInExpr(alloc: std.mem.Allocator, expr: []const u8) ![]const u8 {
    if (std.mem.findAny(u8, expr, "\"'`") == null) return expr;
    var out: std.ArrayList(u8) = .empty;
    try out.ensureTotalCapacity(alloc, expr.len);
    var i: usize = 0;

    while (i < expr.len) {
        const c = expr[i];
        if (c == '"' or c == '\'') {
            const quote = c;
            try out.append(alloc, quote);
            i += 1;
            const lit_start = i;
            var lit_buf: std.ArrayList(u8) = .empty;
            var has_bs = false;
            var closed = false;
            while (i < expr.len) {
                const sc = expr[i];
                if (sc == '\\' and i + 1 < expr.len) {
                    has_bs = true;
                    try lit_buf.append(alloc, sc);
                    try lit_buf.append(alloc, expr[i + 1]);
                    i += 2;
                    continue;
                }
                if (sc == quote) {
                    const lit = if (has_bs) lit_buf.items else expr[lit_start..i];
                    try out.appendSlice(alloc, try expandVariantGroups(alloc, lit));
                    try out.append(alloc, quote);
                    i += 1;
                    closed = true;
                    break;
                }
                try lit_buf.append(alloc, sc);
                i += 1;
            }
            if (!closed) {
                const lit = if (has_bs) lit_buf.items else expr[lit_start..i];
                try out.appendSlice(alloc, try expandVariantGroups(alloc, lit));
                try out.append(alloc, quote);
            }
        } else if (c == '`') {
            try out.append(alloc, '`');
            i += 1;
            var chunk: std.ArrayList(u8) = .empty;
            while (i < expr.len) {
                const sc = expr[i];
                if (sc == '\\' and i + 1 < expr.len) {
                    try chunk.append(alloc, sc);
                    try chunk.append(alloc, expr[i + 1]);
                    i += 2;
                    continue;
                }
                if (sc == '$' and i + 1 < expr.len and expr[i + 1] == '{') {
                    try appendExpandedChunk(alloc, &out, chunk.items);
                    chunk.clearRetainingCapacity();
                    try out.appendSlice(alloc, "${");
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
                    try out.appendSlice(alloc, try expandVariantGroupsInExpr(alloc, expr[inner_start..inner_end]));
                    try out.append(alloc, '}');
                    continue;
                }
                if (sc == '`') {
                    i += 1;
                    break;
                }
                try chunk.append(alloc, sc);
                i += 1;
            }
            try appendExpandedChunk(alloc, &out, chunk.items);
            try out.append(alloc, '`');
        } else {
            try out.append(alloc, c);
            i += 1;
        }
    }
    return out.items;
}

fn appendExpandedChunk(alloc: std.mem.Allocator, out: *std.ArrayList(u8), chunk: []const u8) !void {
    if (chunk.len == 0) return;
    var lead_end: usize = 0;
    while (lead_end < chunk.len and isAsciiWs(chunk[lead_end])) lead_end += 1;
    var trail_start: usize = chunk.len;
    while (trail_start > lead_end and isAsciiWs(chunk[trail_start - 1])) trail_start -= 1;
    const lead_ws = chunk[0..lead_end];
    const trimmed = chunk[lead_end..trail_start];
    const trail_ws = chunk[trail_start..];
    try out.appendSlice(alloc, lead_ws);
    if (trimmed.len > 0) {
        try out.appendSlice(alloc, try expandVariantGroups(alloc, trimmed));
    }
    if (trimmed.len > 0 or lead_ws.len == 0) {
        try out.appendSlice(alloc, trail_ws);
    }
}

fn uno1(comptime p: []const u8, comptime v: []const u8) tw.StaticSpec {
    return .{ .decls = &.{.{ .prop = p, .val = v }} };
}
fn unom(comptime decls: []const tw.Decl) tw.StaticSpec {
    return .{ .decls = decls };
}

const uno_preset_layout = std.StaticStringMap(tw.StaticSpec).initComptime(.{
    .{ "flex-center", unom(&.{ .{ .prop = "display", .val = "flex" }, .{ .prop = "justify-content", .val = "center" }, .{ .prop = "align-items", .val = "center" } }) },
    .{ "inline-flex-center", unom(&.{ .{ .prop = "display", .val = "inline-flex" }, .{ .prop = "justify-content", .val = "center" }, .{ .prop = "align-items", .val = "center" } }) },
    .{ "flex-col-center", unom(&.{ .{ .prop = "display", .val = "flex" }, .{ .prop = "flex-direction", .val = "column" }, .{ .prop = "justify-content", .val = "center" }, .{ .prop = "align-items", .val = "center" } }) },
    .{ "flex-between", unom(&.{ .{ .prop = "display", .val = "flex" }, .{ .prop = "justify-content", .val = "space-between" }, .{ .prop = "align-items", .val = "center" } }) },
    .{ "flex-around", unom(&.{ .{ .prop = "display", .val = "flex" }, .{ .prop = "justify-content", .val = "space-around" }, .{ .prop = "align-items", .val = "center" } }) },
    .{ "grid-center", unom(&.{ .{ .prop = "display", .val = "grid" }, .{ .prop = "place-items", .val = "center" } }) },
    .{ "ma", uno1("margin", "auto") },
    .{ "m-a", uno1("margin", "auto") },
    .{ "mxa", unom(&.{ .{ .prop = "margin-left", .val = "auto" }, .{ .prop = "margin-right", .val = "auto" } }) },
    .{ "mx-a", unom(&.{ .{ .prop = "margin-left", .val = "auto" }, .{ .prop = "margin-right", .val = "auto" } }) },
    .{ "m-x-a", unom(&.{ .{ .prop = "margin-left", .val = "auto" }, .{ .prop = "margin-right", .val = "auto" } }) },
    .{ "mya", unom(&.{ .{ .prop = "margin-top", .val = "auto" }, .{ .prop = "margin-bottom", .val = "auto" } }) },
    .{ "my-a", unom(&.{ .{ .prop = "margin-top", .val = "auto" }, .{ .prop = "margin-bottom", .val = "auto" } }) },
    .{ "m-y-a", unom(&.{ .{ .prop = "margin-top", .val = "auto" }, .{ .prop = "margin-bottom", .val = "auto" } }) },
    .{ "mta", uno1("margin-top", "auto") },
    .{ "mt-a", uno1("margin-top", "auto") },
    .{ "m-t-a", uno1("margin-top", "auto") },
    .{ "mba", uno1("margin-bottom", "auto") },
    .{ "mb-a", uno1("margin-bottom", "auto") },
    .{ "m-b-a", uno1("margin-bottom", "auto") },
    .{ "mla", uno1("margin-left", "auto") },
    .{ "ml-a", uno1("margin-left", "auto") },
    .{ "m-l-a", uno1("margin-left", "auto") },
    .{ "mra", uno1("margin-right", "auto") },
    .{ "mr-a", uno1("margin-right", "auto") },
    .{ "m-r-a", uno1("margin-right", "auto") },
    .{ "fs-italic", uno1("font-style", "italic") },
    .{ "fs-normal", uno1("font-style", "normal") },
    .{ "ta-left", uno1("text-align", "left") },
    .{ "ta-center", uno1("text-align", "center") },
    .{ "ta-right", uno1("text-align", "right") },
    .{ "ta-justify", uno1("text-align", "justify") },
    .{ "ta-start", uno1("text-align", "start") },
    .{ "ta-end", uno1("text-align", "end") },
    .{ "pos-relative", uno1("position", "relative") },
    .{ "pos-absolute", uno1("position", "absolute") },
    .{ "pos-fixed", uno1("position", "fixed") },
    .{ "pos-sticky", uno1("position", "sticky") },
    .{ "pos-static", uno1("position", "static") },
});

const uno_alias_exact = std.StaticStringMap([]const u8).initComptime(.{
    .{ "rd", "rounded" },
    .{ "b", "border" },
    .{ "bx", "border-x" },
    .{ "by", "border-y" },
    .{ "bt", "border-t" },
    .{ "br", "border-r" },
    .{ "bb", "border-b" },
    .{ "bl", "border-l" },
});

pub const UnoResolved = struct {
    resolved: tw.ResolvedUtility,
    is_uno: bool,
};

pub fn resolveUnocssUtility(
    alloc: std.mem.Allocator,
    raw_utility: []const u8,
) !?UnoResolved {
    const stripped = stripUnocssPrefix(raw_utility);
    const clean = stripped.clean;
    if (try tw.resolveUtility(alloc, clean)) |res| {
        return .{ .resolved = res, .is_uno = stripped.had_un };
    }
    if (uno_preset_layout.get(clean)) |spec| {
        return .{
            .resolved = .{ .decls = spec.decls, .needs_keyframe = spec.needs_keyframe },
            .is_uno = true,
        };
    }
    if (uno_alias_exact.get(clean)) |tw_name| {
        if (try tw.resolveUtility(alloc, tw_name)) |res| {
            return .{ .resolved = res, .is_uno = true };
        }
    }

    var delegated: ?[]const u8 = null;
    if (std.mem.startsWith(u8, clean, "pa-")) {
        delegated = try std.fmt.allocPrint(alloc, "p-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "c-")) {
        delegated = try std.fmt.allocPrint(alloc, "text-{s}", .{clean[2..]});
    } else if (std.mem.startsWith(u8, clean, "color-")) {
        delegated = try std.fmt.allocPrint(alloc, "text-{s}", .{clean[6..]});
    } else if (std.mem.startsWith(u8, clean, "op-")) {
        delegated = try std.fmt.allocPrint(alloc, "opacity-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "fw-")) {
        delegated = try std.fmt.allocPrint(alloc, "font-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "lh-")) {
        delegated = try std.fmt.allocPrint(alloc, "leading-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "ws-")) {
        delegated = try std.fmt.allocPrint(alloc, "whitespace-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "cur-")) {
        delegated = try std.fmt.allocPrint(alloc, "cursor-{s}", .{clean[4..]});
    } else if (std.mem.startsWith(u8, clean, "of-")) {
        delegated = try std.fmt.allocPrint(alloc, "overflow-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "rd-")) {
        delegated = try std.fmt.allocPrint(alloc, "rounded-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "pos-")) {
        delegated = clean[4..];
    } else if (std.mem.startsWith(u8, clean, "b-")) {
        delegated = try std.fmt.allocPrint(alloc, "border-{s}", .{clean[2..]});
    } else if (std.mem.startsWith(u8, clean, "bx-")) {
        delegated = try std.fmt.allocPrint(alloc, "border-x-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "by-")) {
        delegated = try std.fmt.allocPrint(alloc, "border-y-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "bt-")) {
        delegated = try std.fmt.allocPrint(alloc, "border-t-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "br-")) {
        delegated = try std.fmt.allocPrint(alloc, "border-r-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "bb-")) {
        delegated = try std.fmt.allocPrint(alloc, "border-b-{s}", .{clean[3..]});
    } else if (std.mem.startsWith(u8, clean, "bl-")) {
        delegated = try std.fmt.allocPrint(alloc, "border-l-{s}", .{clean[3..]});
    }

    if (delegated) |target| {
        if (try tw.resolveUtility(alloc, target)) |res| {
            return .{ .resolved = res, .is_uno = true };
        }
    }
    return null;
}

const lt_breakpoints = std.StaticStringMap([]const u8).initComptime(.{
    .{ "lt-sm", "@media (max-width: 639.9px)" },
    .{ "lt-md", "@media (max-width: 767.9px)" },
    .{ "lt-lg", "@media (max-width: 1023.9px)" },
    .{ "lt-xl", "@media (max-width: 1279.9px)" },
    .{ "lt-2xl", "@media (max-width: 1535.9px)" },
});

fn parseImportantAndCore(parts: []const []const u8) ?struct { important: bool, core: []const u8 } {
    if (parts.len == 0) return null;
    var important = false;
    var core = parts[parts.len - 1];
    if (std.mem.startsWith(u8, core, "!")) {
        important = true;
        core = core[1..];
    }
    if (std.mem.endsWith(u8, core, "!")) {
        important = true;
        core = core[0 .. core.len - 1];
    }
    if (std.mem.startsWith(u8, parts[0], "!")) important = true;
    if (core.len == 0) return null;
    return .{ .important = important, .core = core };
}

fn compileRuleWithAllVariants(
    alloc: std.mem.Allocator,
    selector_base: []const u8,
    raw_variants: []const []const u8,
    important: bool,
    resolved_in: tw.ResolvedUtility,
    dark_mode: []const u8,
) !?struct {
    weight: u8,
    media_queries: []const []const u8,
    rule: []const u8,
    needs_keyframe: ?[]const u8,
    used_uno_variant: bool,
} {
    var resolved = resolved_in;
    var norm_vars: std.ArrayList([]const u8) = .empty;
    var lt_queries: std.ArrayList([]const u8) = .empty;
    var used_uno_variant = false;

    for (raw_variants) |v| {
        const s = stripUnocssPrefix(v);
        const clean_v = if (std.mem.startsWith(u8, s.clean, "!")) s.clean[1..] else s.clean;
        if (s.had_un) used_uno_variant = true;
        if (lt_breakpoints.get(clean_v)) |mq| {
            try lt_queries.append(alloc, mq);
            used_uno_variant = true;
        } else if (std.mem.eql(u8, clean_v, "hocus")) {
            try norm_vars.append(alloc, "[&:is(:hover,:focus)]");
            used_uno_variant = true;
        } else if (std.mem.eql(u8, clean_v, "not-first")) {
            try norm_vars.append(alloc, "[&:not(:first-child)]");
            used_uno_variant = true;
        } else if (std.mem.eql(u8, clean_v, "not-last")) {
            try norm_vars.append(alloc, "[&:not(:last-child)]");
            used_uno_variant = true;
        } else if (std.mem.eql(u8, clean_v, "not-disabled")) {
            try norm_vars.append(alloc, "[&:not(:disabled)]");
            used_uno_variant = true;
        } else if (std.mem.eql(u8, clean_v, "not-checked")) {
            try norm_vars.append(alloc, "[&:not(:checked)]");
            used_uno_variant = true;
        } else if (std.mem.eql(u8, clean_v, "children")) {
            if (resolved.child_combinator == null) resolved.child_combinator = " > *";
            used_uno_variant = true;
        } else if (std.mem.eql(u8, clean_v, "all")) {
            if (resolved.child_combinator == null) resolved.child_combinator = " *";
            used_uno_variant = true;
        } else {
            try norm_vars.append(alloc, clean_v);
        }
    }

    const built = (try tw.buildRuleWithVariants(alloc, selector_base, norm_vars.items, important, resolved, dark_mode)) orelse return null;
    var weight = built.weight;
    var mqs: std.ArrayList([]const u8) = .empty;
    try mqs.appendSlice(alloc, built.media_queries);
    if (lt_queries.items.len > 0) {
        weight = @max(weight, 1);
        try mqs.appendSlice(alloc, lt_queries.items);
    }

    return .{
        .weight = weight,
        .media_queries = mqs.items,
        .rule = built.rule,
        .needs_keyframe = built.needs_keyframe,
        .used_uno_variant = used_uno_variant,
    };
}

fn pushClassTokens(
    alloc: std.mem.Allocator,
    raw: []const u8,
    out: *std.ArrayList(CandidateMeta),
    seen: *std.StringHashMap(void),
    enable_groups: bool,
) !void {
    if (enable_groups) {
        const toks = try splitGroupTokens(alloc, raw);
        for (toks) |tok| {
            const exp = try expandSingleToken(alloc, tok, 0);
            const had_group = exp.len > 1 or (exp.len == 1 and !std.mem.eql(u8, exp[0], tok));
            for (exp) |piece| {
                if (!seen.contains(piece)) {
                    try seen.put(piece, {});
                    try out.append(alloc, .{ .token = piece, .from_variant_group = had_group });
                }
            }
        }
    } else {
        var it = std.mem.tokenizeAny(u8, raw, " \t\n\r");
        while (it.next()) |tok| {
            if (!seen.contains(tok)) {
                try seen.put(tok, {});
                try out.append(alloc, .{ .token = tok, .from_variant_group = false });
            }
        }
    }
}

fn pushExprClassCandidates(
    alloc: std.mem.Allocator,
    expr: []const u8,
    enable_groups: bool,
    out: *std.ArrayList(CandidateMeta),
    seen: *std.StringHashMap(void),
) !void {
    var orig_toks: std.ArrayList([]const u8) = .empty;
    var orig_seen = std.StringHashMap(void).init(alloc);
    try tw.extractQuotedTokensFromExpr(alloc, expr, &orig_toks, &orig_seen);

    if (enable_groups) {
        const expanded_expr = try expandVariantGroupsInExpr(alloc, expr);
        var exp_toks: std.ArrayList([]const u8) = .empty;
        var exp_seen = std.StringHashMap(void).init(alloc);
        try tw.extractQuotedTokensFromExpr(alloc, expanded_expr, &exp_toks, &exp_seen);
        for (exp_toks.items) |tok| {
            const from_group = !orig_seen.contains(tok);
            if (!seen.contains(tok)) {
                try seen.put(tok, {});
                try out.append(alloc, .{ .token = tok, .from_variant_group = from_group });
            }
        }
    } else {
        for (orig_toks.items) |rt| {
            try pushClassTokens(alloc, rt, out, seen, false);
        }
    }
}

fn collectAttributifyCandidates(
    alloc: std.mem.Allocator,
    nodes: []const ast.Node,
    config: *const cfg_types.UnoCssConfig,
    class_candidates: *std.ArrayList(CandidateMeta),
    class_seen: *std.StringHashMap(void),
    attr_candidates: *std.ArrayList(AttributifyEntry),
    attr_seen: *std.StringHashMap(void),
) !void {
    for (nodes) |node| {
        const is_custom_comp = node.node_type == .slot or
            (node.tag.len > 0 and std.ascii.isUpper(node.tag[0]));
        for (node.attributes) |attr| {
            if (std.mem.eql(u8, attr.name, "class")) {
                if (attr.value.len >= 2 and attr.value[0] == '{' and attr.value[attr.value.len - 1] == '}') {
                    try pushExprClassCandidates(alloc, attr.value, config.variant_group, class_candidates, class_seen);
                } else {
                    try pushClassTokens(alloc, attr.value, class_candidates, class_seen, config.variant_group);
                }
                continue;
            }
            if (is_custom_comp or !config.attributify or (try isStandardHtmlAttr(alloc, node.tag, attr.name))) {
                continue;
            }
            if (attr.value.len == 0) {
                const key = try std.fmt.allocPrint(alloc, "bool\x00{s}", .{attr.name});
                if (!attr_seen.contains(key)) {
                    try attr_seen.put(key, {});
                    try attr_candidates.append(alloc, .{ .attr_name = attr.name, .value_token = null });
                }
            } else if (try isGroupedAttributifyAttr(alloc, node.tag, attr.name)) {
                var tokens: std.ArrayList([]const u8) = .empty;
                if (attr.value.len >= 2 and attr.value[0] == '{' and attr.value[attr.value.len - 1] == '}') {
                    const expr = if (config.variant_group)
                        try expandVariantGroupsInExpr(alloc, attr.value)
                    else
                        attr.value;
                    var raw_seen = std.StringHashMap(void).init(alloc);
                    try tw.extractQuotedTokensFromExpr(alloc, expr, &tokens, &raw_seen);
                } else if (config.variant_group) {
                    const raw_toks = try splitGroupTokens(alloc, attr.value);
                    for (raw_toks) |t| {
                        try tokens.appendSlice(alloc, try expandSingleToken(alloc, t, 0));
                    }
                } else {
                    var it = std.mem.tokenizeAny(u8, attr.value, " \t\n\r");
                    while (it.next()) |t| try tokens.append(alloc, t);
                }

                for (tokens.items) |tok| {
                    const key = try std.fmt.allocPrint(alloc, "grp\x00{s}\x00{s}", .{ attr.name, tok });
                    if (!attr_seen.contains(key)) {
                        try attr_seen.put(key, {});
                        try attr_candidates.append(alloc, .{ .attr_name = attr.name, .value_token = tok });
                    }
                }
            }
        }
        if (node.node_type == .dynamic_text and std.mem.find(u8, node.content, "class") != null) {
            try pushExprClassCandidates(alloc, node.content, config.variant_group, class_candidates, class_seen);
        }
        try collectAttributifyCandidates(alloc, node.children, config, class_candidates, class_seen, attr_candidates, attr_seen);
        try collectAttributifyCandidates(alloc, node.consequent, config, class_candidates, class_seen, attr_candidates, attr_seen);
        try collectAttributifyCandidates(alloc, node.alternate, config, class_candidates, class_seen, attr_candidates, attr_seen);
    }
}

const ShortcutLeaf = struct {
    vars: []const []const u8,
    imp: bool,
    util: []const u8,
};

fn expandShortcutLeafTokens(
    alloc: std.mem.Allocator,
    name: []const u8,
    shortcuts: *const std.StringHashMap([]const u8),
    outer_variants: []const []const u8,
    outer_important: bool,
    visited: *std.StringHashMap(void),
    depth: usize,
    out: *std.ArrayList(ShortcutLeaf),
) !void {
    if (depth >= 8 or visited.contains(name)) return;
    try visited.put(name, {});
    defer _ = visited.remove(name);

    if (shortcuts.get(name)) |def| {
        const expanded = try expandVariantGroups(alloc, def);
        var it = std.mem.tokenizeAny(u8, expanded, " \t\n\r");
        while (it.next()) |tok| {
            const parts = try tw.splitVariantsOutsideBrackets(alloc, tok);
            const parsed = parseImportantAndCore(parts) orelse continue;
            const stripped = stripUnocssPrefix(parsed.core);

            var combined_vars: std.ArrayList([]const u8) = .empty;
            try combined_vars.appendSlice(alloc, outer_variants);
            if (parts.len > 1) try combined_vars.appendSlice(alloc, parts[0 .. parts.len - 1]);
            const combined_imp = outer_important or parsed.important;

            if (shortcuts.contains(stripped.clean)) {
                try expandShortcutLeafTokens(alloc, stripped.clean, shortcuts, combined_vars.items, combined_imp, visited, depth + 1, out);
            } else {
                try out.append(alloc, .{
                    .vars = combined_vars.items,
                    .imp = combined_imp,
                    .util = stripped.clean,
                });
            }
        }
    }
}

const breakpoint_px = std.StaticStringMap([]const u8).initComptime(.{
    .{ "sm", "640px" },
    .{ "md", "768px" },
    .{ "lg", "1024px" },
    .{ "xl", "1280px" },
    .{ "2xl", "1536px" },
});

fn resolveThemeLookup(alloc: std.mem.Allocator, path: []const u8) !?[]const u8 {
    if (std.mem.startsWith(u8, path, "colors.")) {
        const rest = path["colors.".len..];
        const token = try alloc.dupe(u8, rest);
        for (token) |*b| {
            if (b.* == '.') b.* = '-';
        }
        return try tw.resolveColor(alloc, token);
    }
    if (std.mem.startsWith(u8, path, "spacing.")) {
        return try tw.resolveSpacing(alloc, path["spacing.".len..]);
    }
    if (std.mem.startsWith(u8, path, "borderRadius.")) {
        return tw.resolveRadius(path["borderRadius.".len..]);
    }
    if (std.mem.startsWith(u8, path, "breakpoints.")) {
        return breakpoint_px.get(path["breakpoints.".len..]);
    }
    return null;
}

fn replaceThemeCalls(alloc: std.mem.Allocator, line: []const u8) !struct { line: []const u8, changed: bool } {
    if (std.mem.find(u8, line, "theme(") == null) return .{ .line = line, .changed = false };
    var out: std.ArrayList(u8) = .empty;
    var rest = line;
    var changed = false;

    while (std.mem.find(u8, rest, "theme(")) |idx| {
        try out.appendSlice(alloc, rest[0..idx]);
        const after = rest[idx + "theme(".len ..];
        if (std.mem.findScalar(u8, after, ')')) |end_paren| {
            const arg = std.mem.trim(u8, std.mem.trim(u8, after[0..end_paren], " \t"), "'\"");
            if (try resolveThemeLookup(alloc, arg)) |val| {
                try out.appendSlice(alloc, val);
                changed = true;
                rest = after[end_paren + 1 ..];
                continue;
            }
        }
        try out.appendSlice(alloc, "theme(");
        rest = after;
    }
    try out.appendSlice(alloc, rest);
    return .{ .line = out.items, .changed = changed };
}

fn expandApplyTokens(
    alloc: std.mem.Allocator,
    tokens_str: []const u8,
    indent: []const u8,
    shortcuts: *const std.StringHashMap([]const u8),
    keyframes: *std.StringHashMap(void),
) !struct { decls: []const u8, used_uno: bool } {
    var out: std.ArrayList(u8) = .empty;
    const expanded = try expandVariantGroups(alloc, tokens_str);
    var used_uno = !std.mem.eql(u8, expanded, tokens_str);

    var it = std.mem.tokenizeAny(u8, expanded, " \t\n\r");
    while (it.next()) |tok| {
        const has_bang = std.mem.endsWith(u8, tok, "!") or std.mem.startsWith(u8, tok, "!");
        const trimmed_end = std.mem.trimEnd(u8, tok, "!");
        const stripped = stripUnocssPrefix(trimmed_end);
        const clean = if (std.mem.startsWith(u8, stripped.clean, "!")) stripped.clean[1..] else stripped.clean;
        if (stripped.had_un or std.mem.endsWith(u8, tok, "!")) used_uno = true;

        if (shortcuts.contains(clean)) {
            used_uno = true;
            var leaves: std.ArrayList(ShortcutLeaf) = .empty;
            var visited = std.StringHashMap(void).init(alloc);
            try expandShortcutLeafTokens(alloc, clean, shortcuts, &.{}, has_bang, &visited, 0, &leaves);
            for (leaves.items) |leaf| {
                if (leaf.vars.len > 0) continue;
                if (try resolveUnocssUtility(alloc, leaf.util)) |res| {
                    if (res.resolved.needs_keyframe) |kf| try keyframes.put(kf, {});
                    const bang: []const u8 = if (leaf.imp) " !important" else "";
                    for (res.resolved.decls) |d| {
                        try out.appendSlice(alloc, indent);
                        try out.appendSlice(alloc, d.prop);
                        try out.appendSlice(alloc, ": ");
                        try out.appendSlice(alloc, d.val);
                        try out.appendSlice(alloc, bang);
                        try out.appendSlice(alloc, ";\n");
                    }
                }
            }
        } else if (try resolveUnocssUtility(alloc, clean)) |res| {
            if (res.is_uno) used_uno = true;
            if (res.resolved.needs_keyframe) |kf| try keyframes.put(kf, {});
            const bang: []const u8 = if (has_bang) " !important" else "";
            for (res.resolved.decls) |d| {
                try out.appendSlice(alloc, indent);
                try out.appendSlice(alloc, d.prop);
                try out.appendSlice(alloc, ": ");
                try out.appendSlice(alloc, d.val);
                try out.appendSlice(alloc, bang);
                try out.appendSlice(alloc, ";\n");
            }
        }
    }
    return .{ .decls = out.items, .used_uno = used_uno };
}

fn processCssDirectives(
    alloc: std.mem.Allocator,
    raw_css: []const u8,
    shortcuts: *const std.StringHashMap([]const u8),
    keyframes: *std.StringHashMap(void),
) !struct { processed_css: []const u8, had_tw: bool, had_uno: bool } {
    if (std.mem.findScalar(u8, raw_css, '@') == null and
        std.mem.find(u8, raw_css, "--at-apply:") == null and
        std.mem.find(u8, raw_css, "theme(") == null and
        std.mem.findScalar(u8, raw_css, '\r') == null)
    {
        return .{
            .processed_css = std.mem.trim(u8, raw_css, " \t\r\n"),
            .had_tw = false,
            .had_uno = false,
        };
    }
    var out: std.ArrayList(u8) = .empty;
    var had_tw = false;
    var had_uno = false;

    var lines = std.mem.splitScalar(u8, raw_css, '\n');
    while (lines.next()) |raw_untrimmed| {
        const raw_line = std.mem.trimEnd(u8, raw_untrimmed, "\r");
        const themed = try replaceThemeCalls(alloc, raw_line);
        if (themed.changed) had_uno = true;

        const trimmed = std.mem.trim(u8, themed.line, " \t");
        var ws_end: usize = 0;
        while (ws_end < themed.line.len and isAsciiWs(themed.line[ws_end])) ws_end += 1;
        const indent = themed.line[0..ws_end];

        if (std.mem.eql(u8, trimmed, "@tailwind base;") or
            std.mem.eql(u8, trimmed, "@tailwind components;") or
            std.mem.eql(u8, trimmed, "@tailwind utilities;") or
            std.mem.eql(u8, trimmed, "@import \"tailwindcss\";") or
            std.mem.eql(u8, trimmed, "@import 'tailwindcss';"))
        {
            had_tw = true;
            continue;
        }

        if (std.mem.eql(u8, trimmed, "@unocss;") or
            std.mem.eql(u8, trimmed, "@unocss preflights;") or
            std.mem.eql(u8, trimmed, "@unocss default;") or
            std.mem.eql(u8, trimmed, "@unocss all;") or
            std.mem.eql(u8, trimmed, "@unocss safelist;") or
            std.mem.eql(u8, trimmed, "@import \"unocss\";") or
            std.mem.eql(u8, trimmed, "@import 'unocss';") or
            std.mem.eql(u8, trimmed, "@import \"@unocss/reset/tailwind.css\";") or
            std.mem.eql(u8, trimmed, "@import '@unocss/reset/tailwind.css';"))
        {
            had_uno = true;
            continue;
        }

        if (std.mem.startsWith(u8, trimmed, "@screen ")) {
            const after_screen = trimmed["@screen ".len..];
            const brace = std.mem.findScalar(u8, after_screen, '{');
            const bp = std.mem.trim(u8, if (brace) |bi| after_screen[0..bi] else after_screen, " \t");
            const rest = if (brace) |bi| after_screen[bi + 1 ..] else "";
            const mq = lt_breakpoints.get(bp) orelse if (tw.breakpointWeightAndQuery(bp)) |b| b.query else null;
            if (mq) |q| {
                had_uno = true;
                try out.appendSlice(alloc, indent);
                try out.appendSlice(alloc, q);
                try out.appendSlice(alloc, " {");
                try out.appendSlice(alloc, rest);
                try out.append(alloc, '\n');
                continue;
            }
        }

        if (std.mem.startsWith(u8, trimmed, "--at-apply:")) {
            had_uno = true;
            const tokens_str = std.mem.trim(u8, std.mem.trimEnd(u8, trimmed["--at-apply:".len..], "; \t"), " \t");
            const exp = try expandApplyTokens(alloc, tokens_str, indent, shortcuts, keyframes);
            try out.appendSlice(alloc, exp.decls);
            continue;
        }

        if (std.mem.startsWith(u8, trimmed, "@apply ")) {
            const tokens_str = std.mem.trim(u8, std.mem.trimEnd(u8, trimmed["@apply ".len..], "; \t"), " \t");
            const exp = try expandApplyTokens(alloc, tokens_str, indent, shortcuts, keyframes);
            if (exp.used_uno) had_uno = true else had_tw = true;
            try out.appendSlice(alloc, exp.decls);
            continue;
        }

        if (std.mem.find(u8, trimmed, "--at-apply:")) |idx| {
            const prefix = trimmed[0..idx];
            const rest = trimmed[idx + "--at-apply:".len ..];
            if (std.mem.findScalar(u8, rest, ';')) |semi| {
                const tokens_str = std.mem.trim(u8, rest[0..semi], " \t");
                const suffix = rest[semi + 1 ..];
                const exp = try expandApplyTokens(alloc, tokens_str, "", shortcuts, keyframes);
                const inline_decls = try alloc.dupe(u8, exp.decls);
                for (inline_decls) |*b| {
                    if (b.* == '\n') b.* = ' ';
                }
                had_uno = true;
                try out.appendSlice(alloc, indent);
                try out.appendSlice(alloc, prefix);
                try out.appendSlice(alloc, std.mem.trim(u8, inline_decls, " \t\r\n"));
                try out.appendSlice(alloc, suffix);
                try out.append(alloc, '\n');
                continue;
            }
        }

        try out.appendSlice(alloc, themed.line);
        try out.append(alloc, '\n');
    }

    return .{
        .processed_css = std.mem.trim(u8, out.items, " \t\r\n"),
        .had_tw = had_tw,
        .had_uno = had_uno,
    };
}

fn tryResolveGroupedUtility(alloc: std.mem.Allocator, attr_clean: []const u8, core: []const u8) !?tw.ResolvedUtility {
    if (std.mem.eql(u8, core, "~")) {
        if (try resolveUnocssUtility(alloc, attr_clean)) |res| return res.resolved;
        return null;
    }

    var attempts: std.ArrayList([]const u8) = .empty;
    if (std.mem.startsWith(u8, core, "-")) {
        const after_neg = core[1..];
        try attempts.append(alloc, try std.fmt.allocPrint(alloc, "-{s}-{s}", .{ attr_clean, after_neg }));
        try attempts.append(alloc, try std.fmt.allocPrint(alloc, "-{s}{s}", .{ attr_clean, after_neg }));
    } else {
        try attempts.append(alloc, try std.fmt.allocPrint(alloc, "{s}-{s}", .{ attr_clean, core }));
        if (std.mem.eql(u8, attr_clean, "p") or std.mem.eql(u8, attr_clean, "m") or std.mem.eql(u8, attr_clean, "b")) {
            try attempts.append(alloc, try std.fmt.allocPrint(alloc, "{s}{s}", .{ attr_clean, core }));
        }
    }

    if ((std.mem.eql(u8, attr_clean, "flex") or std.mem.eql(u8, attr_clean, "grid")) and
        (std.mem.startsWith(u8, core, "items-") or
            std.mem.startsWith(u8, core, "justify-") or
            std.mem.startsWith(u8, core, "content-") or
            std.mem.startsWith(u8, core, "self-") or
            std.mem.startsWith(u8, core, "place-") or
            std.mem.startsWith(u8, core, "gap-")))
    {
        try attempts.append(alloc, core);
    }
    if (std.mem.eql(u8, attr_clean, "border") and std.mem.startsWith(u8, core, "rounded")) {
        try attempts.append(alloc, core);
    }

    for (attempts.items) |cand| {
        if (try resolveUnocssUtility(alloc, cand)) |res| return res.resolved;
    }
    return null;
}

fn escapeAttrValueWord(alloc: std.mem.Allocator, val: []const u8) ![]const u8 {
    var out: std.ArrayList(u8) = .empty;
    for (val) |c| {
        if (c == '\\' or c == '"') try out.append(alloc, '\\');
        try out.append(alloc, c);
    }
    return out.items;
}

fn runExternalUnocssCli(alloc: std.mem.Allocator, io: Io, dir_p: []const u8) ![]const u8 {
    const cwd = Io.Dir.cwd();
    const tmp_dir_rel = try Io.Dir.path.join(alloc, &.{ dir_p, ".zvelte", "uno_tmp" });
    try cwd.createDirPath(io, tmp_dir_rel);
    const out_path = try Io.Dir.path.join(alloc, &.{ tmp_dir_rel, "uno.css" });
    const content_path = try Io.Dir.path.join(alloc, &.{ dir_p, "app.zvelte" });
    const res = try std.process.run(alloc, io, .{
        .argv = &.{ "unocss", content_path, "-o", out_path },
    });
    switch (res.term) {
        .exited => |code| if (code != 0) return error.ExternalCliFailed,
        else => return error.ExternalCliFailed,
    }
    const generated = try cwd.readFileAlloc(io, out_path, alloc, .unlimited);
    cwd.deleteTree(io, tmp_dir_rel) catch {};
    return generated;
}

pub fn compileAllStyles(
    alloc: std.mem.Allocator,
    io: ?Io,
    comp: *const ast.Component,
    tw_cfg: *const cfg_types.TailwindConfig,
    uno_cfg: *const cfg_types.UnoCssConfig,
    project_dir_path: ?[]const u8,
) !UnifiedCssOutput {
    if (uno_cfg.enabled and std.mem.eql(u8, uno_cfg.mode, "cli")) {
        var shortcuts = std.StringHashMap([]const u8).init(alloc);
        for (uno_cfg.shortcuts.items) |sc| try shortcuts.put(sc.name, sc.value);
        var kfs = std.StringHashMap(void).init(alloc);
        const css_dir = try processCssDirectives(alloc, comp.styles, &shortcuts, &kfs);
        if (project_dir_path) |dp| {
            if (io) |io_val| {
                const cli_css = try runExternalUnocssCli(alloc, io_val, dp);
                return .{
                    .processed_custom_style = css_dir.processed_css,
                    .base_css = "",
                    .utilities_css = cli_css,
                    .tailwind_utilities = 0,
                    .unocss_rules = 1,
                };
            }
        }
    }

    if (!uno_cfg.explicit and tw_cfg.enabled and std.mem.eql(u8, tw_cfg.mode, "cli")) {
        const tw_out = try tw.compileTailwind(alloc, io, comp, tw_cfg, project_dir_path);
        return .{
            .processed_custom_style = tw_out.processed_custom_style,
            .base_css = tw_out.tailwind_base,
            .utilities_css = tw_out.tailwind_utilities,
            .tailwind_utilities = tw_out.utility_count,
            .unocss_rules = 0,
        };
    }

    const tw_active = tw_cfg.enabled and !std.mem.eql(u8, tw_cfg.mode, "off");
    const uno_active = uno_cfg.enabled and !std.mem.eql(u8, uno_cfg.mode, "off");

    var shortcuts = std.StringHashMap([]const u8).init(alloc);
    if (uno_active) {
        for (uno_cfg.shortcuts.items) |sc| try shortcuts.put(sc.name, sc.value);
    }

    var keyframes = std.StringHashMap(void).init(alloc);
    const css_dir = try processCssDirectives(alloc, comp.styles, &shortcuts, &keyframes);

    if (!tw_active and !uno_active) {
        return .{
            .processed_custom_style = css_dir.processed_css,
            .base_css = "",
            .utilities_css = "",
            .tailwind_utilities = 0,
            .unocss_rules = 0,
        };
    }

    const dark_mode = if (uno_cfg.explicit)
        uno_cfg.dark_mode
    else if (tw_cfg.explicit)
        tw_cfg.dark_mode
    else
        "media";

    var class_candidates: std.ArrayList(CandidateMeta) = .empty;
    var class_seen = std.StringHashMap(void).init(alloc);
    var attr_candidates: std.ArrayList(AttributifyEntry) = .empty;
    var attr_seen = std.StringHashMap(void).init(alloc);

    try collectAttributifyCandidates(
        alloc,
        comp.root_nodes,
        uno_cfg,
        &class_candidates,
        &class_seen,
        &attr_candidates,
        &attr_seen,
    );

    var buckets: std.ArrayList(tw.Bucket) = .empty;
    var bucket_idx_map = std.StringHashMap(usize).init(alloc);
    var rule_seen = std.StringHashMap(void).init(alloc);
    var tailwind_utilities: usize = 0;
    var unocss_rules: usize = 0;

    const Helper = struct {
        fn pushRule(
            a: std.mem.Allocator,
            bks: *std.ArrayList(tw.Bucket),
            bmap: *std.StringHashMap(usize),
            rseen: *std.StringHashMap(void),
            kfs: *std.StringHashMap(void),
            tw_cnt: *usize,
            uno_cnt: *usize,
            layer: u8,
            weight: u8,
            mqs: []const []const u8,
            rule: []const u8,
            kf: ?[]const u8,
            is_uno: bool,
        ) !void {
            const bkey = try tw.mqsKey(a, layer, weight, mqs);
            const rkey = try std.fmt.allocPrint(a, "{s}\x01{s}", .{ bkey, rule });
            if (!rseen.contains(rkey)) {
                try rseen.put(rkey, {});
                if (bmap.get(bkey)) |bi| {
                    try bks.items[bi].rules.append(a, rule);
                } else {
                    const ni = bks.items.len;
                    var rules: std.ArrayList([]const u8) = .empty;
                    try rules.append(a, rule);
                    try bks.append(a, .{ .layer = layer, .weight = weight, .mqs = mqs, .rules = rules });
                    try bmap.put(bkey, ni);
                }
                if (is_uno) uno_cnt.* += 1 else tw_cnt.* += 1;
            }
            if (kf) |k| try kfs.put(k, {});
        }
    };

    for (class_candidates.items) |meta| {
        const parts = try tw.splitVariantsOutsideBrackets(alloc, meta.token);
        const parsed = parseImportantAndCore(parts) orelse continue;
        const stripped = stripUnocssPrefix(parsed.core);
        const outer_vars = parts[0 .. parts.len - 1];
        const selector_base = try std.fmt.allocPrint(alloc, ".{s}", .{try tw.escapeCssIdent(alloc, meta.token)});

        if (uno_active and shortcuts.contains(stripped.clean)) {
            var leaves: std.ArrayList(ShortcutLeaf) = .empty;
            var visited = std.StringHashMap(void).init(alloc);
            try expandShortcutLeafTokens(alloc, stripped.clean, &shortcuts, outer_vars, parsed.important, &visited, 0, &leaves);
            for (leaves.items) |leaf| {
                if (try resolveUnocssUtility(alloc, leaf.util)) |res| {
                    if (try compileRuleWithAllVariants(alloc, selector_base, leaf.vars, leaf.imp, res.resolved, dark_mode)) |c| {
                        try Helper.pushRule(alloc, &buckets, &bucket_idx_map, &rule_seen, &keyframes, &tailwind_utilities, &unocss_rules, 0, c.weight, c.media_queries, c.rule, c.needs_keyframe, true);
                    }
                }
            }
            continue;
        }

        const res_opt: ?UnoResolved = if (uno_active)
            try resolveUnocssUtility(alloc, stripped.clean)
        else if (try tw.resolveUtility(alloc, parsed.core)) |r|
            .{ .resolved = r, .is_uno = false }
        else
            null;

        if (res_opt) |res| {
            if (try compileRuleWithAllVariants(alloc, selector_base, outer_vars, parsed.important, res.resolved, dark_mode)) |c| {
                const is_uno = res.is_uno or
                    stripped.had_un or
                    c.used_uno_variant or
                    meta.from_variant_group or
                    std.mem.endsWith(u8, meta.token, "!");
                try Helper.pushRule(alloc, &buckets, &bucket_idx_map, &rule_seen, &keyframes, &tailwind_utilities, &unocss_rules, 1, c.weight, c.media_queries, c.rule, c.needs_keyframe, is_uno);
            }
        }
    }

    if (uno_active and uno_cfg.attributify) {
        for (attr_candidates.items) |entry| {
            if (entry.value_token) |val_tok| {
                const parts = try tw.splitVariantsOutsideBrackets(alloc, val_tok);
                const parsed = parseImportantAndCore(parts) orelse continue;
                const s_core = stripUnocssPrefix(parsed.core);
                const s_attr = stripUnocssPrefix(entry.attr_name);
                const selector_base = try std.fmt.allocPrint(alloc, "[{s}~=\"{s}\"]", .{
                    try tw.escapeCssIdent(alloc, entry.attr_name),
                    try escapeAttrValueWord(alloc, val_tok),
                });

                if (variant_prefixes.has(s_attr.clean)) {
                    var all_vars: std.ArrayList([]const u8) = .empty;
                    try all_vars.append(alloc, s_attr.clean);
                    try all_vars.appendSlice(alloc, parts[0 .. parts.len - 1]);

                    if (shortcuts.contains(s_core.clean)) {
                        var leaves: std.ArrayList(ShortcutLeaf) = .empty;
                        var visited = std.StringHashMap(void).init(alloc);
                        try expandShortcutLeafTokens(alloc, s_core.clean, &shortcuts, all_vars.items, parsed.important, &visited, 0, &leaves);
                        for (leaves.items) |leaf| {
                            if (try resolveUnocssUtility(alloc, leaf.util)) |res| {
                                if (try compileRuleWithAllVariants(alloc, selector_base, leaf.vars, leaf.imp, res.resolved, dark_mode)) |c| {
                                    try Helper.pushRule(alloc, &buckets, &bucket_idx_map, &rule_seen, &keyframes, &tailwind_utilities, &unocss_rules, 2, c.weight, c.media_queries, c.rule, c.needs_keyframe, true);
                                }
                            }
                        }
                    } else if (try resolveUnocssUtility(alloc, s_core.clean)) |res| {
                        if (try compileRuleWithAllVariants(alloc, selector_base, all_vars.items, parsed.important, res.resolved, dark_mode)) |c| {
                            try Helper.pushRule(alloc, &buckets, &bucket_idx_map, &rule_seen, &keyframes, &tailwind_utilities, &unocss_rules, 2, c.weight, c.media_queries, c.rule, c.needs_keyframe, true);
                        }
                    }
                } else if (try tryResolveGroupedUtility(alloc, s_attr.clean, s_core.clean)) |resolved| {
                    const outer_vars = parts[0 .. parts.len - 1];
                    if (try compileRuleWithAllVariants(alloc, selector_base, outer_vars, parsed.important, resolved, dark_mode)) |c| {
                        try Helper.pushRule(alloc, &buckets, &bucket_idx_map, &rule_seen, &keyframes, &tailwind_utilities, &unocss_rules, 2, c.weight, c.media_queries, c.rule, c.needs_keyframe, true);
                    }
                }
            } else {
                const parts = try tw.splitVariantsOutsideBrackets(alloc, entry.attr_name);
                const parsed = parseImportantAndCore(parts) orelse continue;
                const s_core = stripUnocssPrefix(parsed.core);
                const outer_vars = parts[0 .. parts.len - 1];
                const selector_base = try std.fmt.allocPrint(alloc, "[{s}]", .{try tw.escapeCssIdent(alloc, entry.attr_name)});

                if (shortcuts.contains(s_core.clean)) {
                    var leaves: std.ArrayList(ShortcutLeaf) = .empty;
                    var visited = std.StringHashMap(void).init(alloc);
                    try expandShortcutLeafTokens(alloc, s_core.clean, &shortcuts, outer_vars, parsed.important, &visited, 0, &leaves);
                    for (leaves.items) |leaf| {
                        if (try resolveUnocssUtility(alloc, leaf.util)) |res| {
                            if (try compileRuleWithAllVariants(alloc, selector_base, leaf.vars, leaf.imp, res.resolved, dark_mode)) |c| {
                                try Helper.pushRule(alloc, &buckets, &bucket_idx_map, &rule_seen, &keyframes, &tailwind_utilities, &unocss_rules, 2, c.weight, c.media_queries, c.rule, c.needs_keyframe, true);
                            }
                        }
                    }
                } else if (try resolveUnocssUtility(alloc, s_core.clean)) |res| {
                    if (try compileRuleWithAllVariants(alloc, selector_base, outer_vars, parsed.important, res.resolved, dark_mode)) |c| {
                        try Helper.pushRule(alloc, &buckets, &bucket_idx_map, &rule_seen, &keyframes, &tailwind_utilities, &unocss_rules, 2, c.weight, c.media_queries, c.rule, c.needs_keyframe, true);
                    }
                }
            }
        }
    }

    const preflight_enabled = if (uno_cfg.explicit)
        uno_cfg.preflight
    else if (tw_cfg.explicit)
        tw_cfg.preflight
    else
        (tw_cfg.preflight and uno_cfg.preflight);

    const any_active_usage = tailwind_utilities > 0 or
        unocss_rules > 0 or
        css_dir.had_tw or
        css_dir.had_uno or
        tw_cfg.explicit or
        uno_cfg.explicit;

    const base_css = if (preflight_enabled and any_active_usage) tw.preflight_css else "";

    std.mem.sort(tw.Bucket, buckets.items, {}, tw.bucketLess);

    var util_css: std.ArrayList(u8) = .empty;
    if (keyframes.count() > 0) {
        var kfs: std.ArrayList([]const u8) = .empty;
        var kit = keyframes.keyIterator();
        while (kit.next()) |k| try kfs.append(alloc, k.*);
        std.mem.sort([]const u8, kfs.items, {}, struct {
            fn lt(_: void, a: []const u8, b: []const u8) bool {
                return std.mem.order(u8, a, b) == .lt;
            }
        }.lt);
        for (kfs.items) |kf| {
            const c = tw.keyframeCss(kf);
            if (c.len > 0) {
                try util_css.appendSlice(alloc, c);
                try util_css.append(alloc, '\n');
            }
        }
    }

    for (buckets.items) |b| {
        const indent: []const u8 = if (b.mqs.len == 0) "" else "  ";
        for (b.mqs) |mq| {
            try util_css.appendSlice(alloc, mq);
            try util_css.appendSlice(alloc, " {\n");
        }
        for (b.rules.items) |rule| {
            try util_css.appendSlice(alloc, indent);
            try util_css.appendSlice(alloc, rule);
            try util_css.append(alloc, '\n');
        }
        for (b.mqs) |_| {
            try util_css.appendSlice(alloc, "}\n");
        }
    }

    return .{
        .processed_custom_style = css_dir.processed_css,
        .base_css = base_css,
        .utilities_css = std.mem.trimEnd(u8, util_css.items, " \t\r\n"),
        .tailwind_utilities = tailwind_utilities,
        .unocss_rules = unocss_rules,
    };
}

test "unocss shortcuts, attributify, and variant groups" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    const parser = @import("../source/parser.zig");
    const comp = try parser.parseComponent(alloc,
        \\<div flex items-center bg="slate-900 hover:slate-800" class="btn-pri hover:(text-sky-300 underline)">Hi</div>
    );
    const tw_cfg = cfg_types.TailwindConfig{};
    var uno_cfg = cfg_types.UnoCssConfig{ .explicit = true };
    try uno_cfg.shortcuts.append(alloc, .{ .name = "btn-pri", .value = "px-4 py-2 rounded-lg" });

    const out = try compileAllStyles(alloc, null, &comp, &tw_cfg, &uno_cfg, null);
    try std.testing.expect(out.unocss_rules >= 4);
    try std.testing.expect(std.mem.find(u8, out.utilities_css, ".btn-pri") != null);
    try std.testing.expect(std.mem.find(u8, out.utilities_css, "[flex]") != null);
    try std.testing.expect(std.mem.find(u8, out.utilities_css, "[bg~=\"hover:slate-800\"]") != null);
    try std.testing.expect(std.mem.find(u8, out.utilities_css, ".hover\\:\\(text-sky-300\\)\\:hover") == null);
    try std.testing.expect(std.mem.find(u8, out.utilities_css, "text-sky-300:hover") != null);
}
