const std = @import("std");
const Map = @import("components.zig").LineMapping;
const Str = []const u8;
const Bytes = std.ArrayList(u8);
const Alloc = std.mem.Allocator;
const space = std.ascii.isWhitespace;
fn ident(c: u8) bool {
    return std.ascii.isAlphanumeric(c) or c == '_' or c == '$' or c >= 128;
}
fn has(s: Str, c: u8) bool {
    return std.mem.findScalar(u8, s, c) != null;
}
fn quoted(s: Str, start: usize) usize {
    const q = s[start];
    var i = start + 1;
    var in_class = false;
    while (i < s.len) : (i += 1) {
        if (s[i] == '\\') {
            i += 1;
            continue;
        }
        if (q == '/') {
            if (s[i] == '[') in_class = true;
            if (s[i] == ']') in_class = false;
            if (s[i] == '\n') return start + 1;
        }
        if (s[i] == q and !in_class) return i + 1;
    }
    return if (q == '/') start + 1 else s.len;
}
fn css(a: Alloc, out: *Bytes, s: Str) !void {
    var i: usize = 0;
    var gap = false;
    var last: u8 = 0;
    while (i < s.len) {
        const c = s[i];
        if (space(c)) {
            i += 1;
            gap = true;
            continue;
        }
        if (std.mem.startsWith(u8, s[i..], "/*")) {
            i = if (std.mem.findPos(u8, s, i + 2, "*/")) |j| j + 2 else s.len;
            continue;
        }
        if (gap and last != 0 and !has("{:;,>~", last) and !has("{};,>~", c)) try out.append(a, ' ');
        if (last == ';' and c == '}') _ = out.pop();
        const end = if (c == '\'' or c == '"') quoted(s, i) else i + 1;
        try out.appendSlice(a, s[i..end]);
        i = end;
        last = c;
        gap = false;
    }
}
fn markup(a: Alloc, out: *Bytes, s: Str) !void {
    var rest = s;
    while (std.mem.find(u8, rest, "<!--")) |i| {
        const end = std.mem.findPos(u8, rest, i + 4, "-->") orelse break;
        try out.appendSlice(a, rest[0..i]);
        rest = rest[end + 3 ..];
    }
    try out.appendSlice(a, rest);
}
pub fn html(a: Alloc, s: Str) !Str {
    var out: Bytes = .empty;
    try out.ensureTotalCapacity(a, s.len);
    var start: usize = 0;
    while (std.mem.findPos(u8, s, start, "<style>")) |tag| {
        const end = std.mem.findPos(u8, s, tag, "</style>") orelse break;
        try markup(a, &out, s[start .. tag + 7]);
        try css(a, &out, s[tag + 7 .. end]);
        start = end;
    }
    try markup(a, &out, s[start..]);
    return out.items;
}
fn generated(word: Str) bool {
    if (word.len < 4 or !std.ascii.isDigit(word[word.len - 1])) return false;
    const prefixes = [_]Str{ "el_", "txt_", "txt_dyn_", "if_cont_", "each_cont_", "slot_cont_", "html_cont_", "await_cont_", "route_cont_", "router_cont_", "__scope_", "__prev_scope_", "__render_if_", "__render_each_", "__render_route_", "__render_router_", "__act_", "__await_tok_", "__await_has_", "__await_last_", "__check_await_", "__rkey_", "__rtkey_", "comp_", "props_", "slots_", "binds_" };
    for (prefixes) |p| if (std.mem.startsWith(u8, word, p) and word.len > p.len and std.ascii.isDigit(word[p.len])) return true;
    return false;
}
pub fn js(a: Alloc, s: Str, lines: []const Map) !struct { code: []u8, lines: []Map } {
    var out: Bytes = .empty;
    try out.ensureTotalCapacity(a, s.len);
    var mapped: std.ArrayList(Map) = .empty;
    try mapped.ensureTotalCapacity(a, lines.len);
    var names = std.StringHashMap(Str).init(a);
    var i: usize = 0;
    var line: usize = 0;
    var gap = false;
    var prev: u8 = 0;
    var start = true;
    const helpers = [_]Str{ "__safeUrl", "__sanitizeHtml", "__zvelte_transition", "__leaf", "__attr", "__series", "__view", "__watch" };
    var omit: [helpers.len]bool = undefined;
    for (helpers, 0..) |h, k| omit[k] = std.mem.count(u8, s, h) == 1;
    outer: while (i < s.len) {
        const c = s[i];
        if (c == '\n') {
            if (!start) try out.append(a, '\n');
            start = true;
            gap = false;
            prev = 0;
            i += 1;
            line += 1;
            continue;
        }
        if (space(c)) {
            gap = true;
            i += 1;
            continue;
        }
        if (std.mem.startsWith(u8, s[i..], "//")) {
            const begin = i;
            i = std.mem.findScalarPos(u8, s, i, '\n') orelse s.len;
            if (std.mem.startsWith(u8, s[begin..], "//#")) {
                if (start and lines.len > 0) try mapped.append(a, if (line < lines.len) lines[line] else null);
                start = false;
                try out.appendSlice(a, s[begin..i]);
            }
            continue;
        }
        if (std.mem.startsWith(u8, s[i..], "/*")) {
            const end = if (std.mem.findPos(u8, s, i + 2, "*/")) |j| j + 2 else s.len;
            line += std.mem.countScalar(u8, s[i..end], '\n');
            gap = true;
            i = end;
            continue;
        }
        if (start and std.mem.startsWith(u8, s[i..], "function ")) {
            for (helpers, 0..) |h, k| if (omit[k] and std.mem.startsWith(u8, s[i + 9 ..], h)) {
                if (std.mem.findPos(u8, s, i, "\n  }\n")) |p| {
                    line += std.mem.countScalar(u8, s[i .. p + 4], '\n');
                    i = p + 4;
                    continue :outer;
                }
            };
        }
        if (start and lines.len > 0) try mapped.append(a, if (line < lines.len) lines[line] else null);
        start = false;
        if (gap and ((ident(c) and ident(prev)) or (c == prev and has("+-/", c)) or (c == '.' and std.ascii.isDigit(prev)))) try out.append(a, ' ');
        gap = false;
        if (ident(c)) {
            const b = i;
            while (i < s.len and ident(s[i])) i += 1;
            var w = s[b..i];
            if (prev != '.' and generated(w)) {
                const e = try names.getOrPut(w);
                if (!e.found_existing) e.value_ptr.* = try std.fmt.allocPrint(a, "$z{x}", .{names.count()});
                w = e.value_ptr.*;
            }
            try out.appendSlice(a, w);
            prev = s[i - 1];
            continue;
        }
        const end = if (has("'\"\x60", c) or (c == '/' and (prev == 0 or has("=(:,!&|[?;", prev)))) quoted(s, i) else i + 1;
        try out.appendSlice(a, s[i..end]);
        for (s[i..end]) |x| if (x == '\n') {
            line += 1;
            if (lines.len > 0) try mapped.append(a, if (line < lines.len) lines[line] else null);
        };
        prev = s[end - 1];
        i = end;
    }
    return .{ .code = out.items, .lines = mapped.items };
}

test "minify styles, source directives and JS without disturbing strings" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    try std.testing.expectEqualStrings("<style>.a{padding:calc(100% - 2rem);content:'/* test */'}</style>", try html(a, "<!-- dev --><style>.a { padding: calc(100% - 2rem); content: '/* test */'; }</style>"));
    const result = try js(a, "const el_0 = /hello\\s+world/gi; // skip\n\n//# sourceMappingURL=app.js.map\n", &.{ null, null, null });
    try std.testing.expectEqualStrings("const $z1=/hello\\s+world/gi;\n//# sourceMappingURL=app.js.map\n", result.code);
    try std.testing.expectEqual(2, result.lines.len);
}
