const std = @import("std");
const py = @import("python.zig");
const ast = @import("ast.zig");

pub const ParseError = error{
    UnexpectedEOF,
    InvalidTag,
    MismatchedTag,
    UnterminatedScript,
    UnsupportedPythonClient,
    UnterminatedState,
    UnterminatedStyle,
    InvalidStateDeclaration,
    MissingScriptAttribute,
    UnterminatedIfBlock,
    UnterminatedEachBlock,
    InvalidEachSyntax,
    UnterminatedAwaitBlock,
    InvalidAwaitSyntax,
    OutOfMemory,
};

const void_elements = std.StaticStringMap(void).initComptime(.{
    .{ "input", {} },
    .{ "img", {} },
    .{ "br", {} },
    .{ "hr", {} },
    .{ "meta", {} },
    .{ "link", {} },
    .{ "source", {} },
    .{ "track", {} },
    .{ "wbr", {} },
    .{ "col", {} },
    .{ "embed", {} },
    .{ "param", {} },
    .{ "area", {} },
    .{ "base", {} },
});

const supported_events = std.StaticStringMap(void).initComptime(.{
    .{ "click", {} },
    .{ "input", {} },
    .{ "change", {} },
    .{ "submit", {} },
    .{ "keydown", {} },
    .{ "keyup", {} },
    .{ "focus", {} },
    .{ "blur", {} },
    .{ "mouseenter", {} },
    .{ "mouseleave", {} },
});

fn trimAscii(s: []const u8) []const u8 {
    return std.mem.trim(u8, s, " \t\r\n");
}

fn countNewlines(s: []const u8) usize {
    var count: usize = 0;
    for (s) |b| {
        if (b == '\n') count += 1;
    }
    return count;
}

pub const Parser = struct {
    alloc: std.mem.Allocator,
    source: []const u8,
    pos: usize = 0,
    line: usize = 1,
    col: usize = 1,

    pub fn init(alloc: std.mem.Allocator, source: []const u8) Parser {
        return .{
            .alloc = alloc,
            .source = source,
        };
    }

    inline fn peek(self: *const Parser) ?u8 {
        if (self.pos < self.source.len) return self.source[self.pos];
        return null;
    }

    inline fn rest(self: *const Parser) []const u8 {
        return self.source[self.pos..];
    }

    inline fn startsWith(self: *const Parser, prefix: []const u8) bool {
        return std.mem.startsWith(u8, self.rest(), prefix);
    }

    inline fn advanceByte(self: *Parser) ?u8 {
        if (self.pos >= self.source.len) return null;
        const b = self.source[self.pos];
        self.pos += 1;
        if (b == '\n') {
            self.line += 1;
            self.col = 1;
        } else {
            self.col += 1;
        }
        return b;
    }

    fn advanceBytes(self: *Parser, n: usize) void {
        const end = @min(self.pos + n, self.source.len);
        const slice = self.source[self.pos..end];
        for (slice) |b| {
            if (b == '\n') {
                self.line += 1;
                self.col = 1;
            } else {
                self.col += 1;
            }
        }
        self.pos = end;
    }

    fn consumePrefix(self: *Parser, prefix: []const u8) bool {
        if (self.startsWith(prefix)) {
            self.advanceBytes(prefix.len);
            return true;
        }
        return false;
    }

    fn skipWhitespace(self: *Parser) void {
        while (self.pos < self.source.len) {
            const b = self.source[self.pos];
            if (b == ' ' or b == '\t' or b == '\n' or b == '\r') {
                _ = self.advanceByte();
            } else {
                break;
            }
        }
    }

    fn skipHtmlComment(self: *Parser) ParseError!bool {
        if (!self.startsWith("<!--")) return false;
        self.advanceBytes(4);
        const close_idx = std.mem.findPos(u8, self.source, self.pos, "-->") orelse {
            self.advanceBytes(self.source.len - self.pos);
            return ParseError.UnexpectedEOF;
        };
        self.advanceBytes((close_idx - self.pos) + 3);
        return true;
    }

    pub fn parse(self: *Parser) ParseError!ast.Component {
        var scripts: std.ArrayList(ast.ScriptBlock) = .empty;
        var imports: std.ArrayList(ast.ComponentImport) = .empty;
        var props: std.ArrayList(ast.PropDecl) = .empty;
        var states: std.ArrayList(ast.StateVar) = .empty;
        var derived: std.ArrayList(ast.DerivedVar) = .empty;
        var effects: std.ArrayList(ast.ReactiveEffect) = .empty;
        var root_nodes: std.ArrayList(ast.Node) = .empty;
        var styles: std.ArrayList(u8) = .empty;

        while (self.pos < self.source.len) {
            self.skipWhitespace();
            if (self.pos >= self.source.len) break;

            if (self.startsWith("<!--")) {
                _ = try self.skipHtmlComment();
            } else if (self.startsWith("<script")) {
                const script = try self.parseScriptBlock();
                try scripts.append(self.alloc, script);
            } else if (self.startsWith("<state>")) {
                const parsed_states = try self.parseStateBlock();
                try states.appendSlice(self.alloc, parsed_states);
            } else if (self.startsWith("<style>") or self.startsWith("<style ")) {
                const parsed_style = try self.parseStyleBlock();
                if (parsed_style.len > 0) {
                    if (styles.items.len > 0) try styles.append(self.alloc, '\n');
                    try styles.appendSlice(self.alloc, parsed_style);
                }
            } else if (self.startsWith("</")) {
                return ParseError.InvalidTag;
            } else if (try self.parseTemplateChild(ParseError.UnexpectedEOF)) |node| {
                if (node.node_type != .text or trimAscii(node.content).len > 0) {
                    try root_nodes.append(self.alloc, node);
                }
            }
        }

        var python_client = false;
        for (scripts.items) |*script| {
            if (script.implicit_py and root_nodes.items.len != 0) script.context = .client;
            if (script.lang == .python and script.context == .client) {
                python_client = true;
                continue;
            }
            try self.extractScriptDeclarations(
                &imports,
                &props,
                &states,
                &derived,
                &effects,
                script,
            );
        }

        if (python_client) try py.compile(self.alloc, scripts.items, &imports, &props, &states, &derived, root_nodes.items);
        return .{
            .scripts = scripts.items,
            .imports = imports.items,
            .props = props.items,
            .states = states.items,
            .derived = derived.items,
            .effects = effects.items,
            .root_nodes = root_nodes.items,
            .styles = styles.items,
        };
    }

    fn parseScriptBlock(self: *Parser) ParseError!ast.ScriptBlock {
        const start_line = self.line;
        const start_col = self.col;
        self.advanceBytes("<script".len);

        var short_py = false;
        var lang: ?ast.ScriptLang = null;
        var context: ?ast.ScriptContext = null;

        while (self.pos < self.source.len and self.peek() != '>') {
            self.skipWhitespace();
            if (self.peek() == '>') break;

            const name_start = self.pos;
            while (self.peek()) |c| {
                if (c == '=' or c == '>' or c == ' ' or c == '\t' or c == '\n' or c == '\r') break;
                _ = self.advanceByte();
            }
            const attr_name = self.source[name_start..self.pos];

            self.skipWhitespace();
            if (self.peek() == '=') {
                _ = self.advanceByte();
                self.skipWhitespace();
                if (self.peek()) |q| {
                    if (q == '"' or q == '\'') {
                        _ = self.advanceByte();
                        const val_start = self.pos;
                        while (self.peek()) |c| {
                            if (c == q) break;
                            _ = self.advanceByte();
                        }
                        const val = self.source[val_start..self.pos];
                        if (self.peek() == q) _ = self.advanceByte();

                        if (std.mem.eql(u8, attr_name, "lang")) {
                            short_py = std.mem.eql(u8, val, "py");
                            lang = ast.ScriptLang.fromStr(val);
                        } else if (std.mem.eql(u8, attr_name, "context")) {
                            context = ast.ScriptContext.fromStr(val);
                        }
                    }
                }
            }
        }

        if (self.peek() == '>') _ = self.advanceByte();

        const resolved_lang: ast.ScriptLang = lang orelse if (context) |ctx| switch (ctx) {
            .server => .python,
            .native, .wasm => .rust,
            .client => .js,
        } else .js;

        const resolved_ctx: ast.ScriptContext = context orelse switch (resolved_lang) {
            .python => .server,
            .rust => .native,
            .js => .client,
        };

        const body_start = self.pos;
        const close_idx = std.mem.findPos(u8, self.source, self.pos, "</script>") orelse {
            self.advanceBytes(self.source.len - self.pos);
            return ParseError.UnterminatedScript;
        };
        const raw_body = self.source[body_start..close_idx];
        self.advanceBytes((close_idx - self.pos) + "</script>".len);

        if (resolved_lang == .python and (context == null or context == .client)) {
            if (try self.pythonAlertHandlers(trimAscii(raw_body))) |js| {
                return .{ .lang = .js, .compiled_python = true, .context = .client, .code = js, .line = start_line, .col = start_col };
            }
        }
        return .{
            .lang = resolved_lang,
            .context = resolved_ctx,
            .implicit_py = short_py and context == null and !py.serverImport(raw_body),
            .code = if (resolved_lang == .python) try py.dedent(self.alloc, raw_body) else trimAscii(raw_body),
            .line = start_line,
            .col = start_col,
        };
    }

    // Only lower complete blocks of alert handlers. Never splice unvalidated
    // Python expressions or server values into the browser bundle.
    fn pythonAlertHandlers(self: *Parser, code: []const u8) ParseError!?[]const u8 {
        if (std.mem.find(u8, code, "alert") == null) return null;
        var js: std.ArrayList(u8) = .empty;
        defer js.deinit(self.alloc);
        var lines = std.mem.splitScalar(u8, code, '\n');
        var param: []const u8 = "";
        var emitted = false;
        while (lines.next()) |raw| {
            const line = trimAscii(raw);
            if (line.len == 0 or line[0] == '#') continue;
            if (std.mem.startsWith(u8, line, "def ")) {
                if (js.items.len > 0) {
                    if (!emitted) return null;
                    try js.appendSlice(self.alloc, "}\n");
                }
                if (line[line.len - 1] != ':') return null;
                const header = trimAscii(line[4 .. line.len - 1]);
                const lp = std.mem.findScalar(u8, header, '(') orelse return null;
                if (header[header.len - 1] != ')') return null;
                const name = trimAscii(header[0..lp]);
                param = trimAscii(header[lp + 1 .. header.len - 1]);
                if (!clientBinding(name) or (param.len > 0 and !clientBinding(param))) return null;
                try js.print(self.alloc, "function {s}({s}) {{\n", .{ name, param });
                emitted = false;
                continue;
            }
            if (js.items.len == 0 or (raw[0] != ' ' and raw[0] != '\t')) return null;
            if (!std.mem.startsWith(u8, line, "alert")) return null;
            const call = trimAscii(if (line[line.len - 1] == ';') line[5 .. line.len - 1] else line[5..]);
            if (call.len < 2 or call[0] != '(' or call[call.len - 1] != ')') return null;
            const expr = trimAscii(call[1 .. call.len - 1]);
            if (!alertExpression(expr, param)) return null;
            try js.print(self.alloc, "  window.alert({s});\n", .{expr});
            emitted = true;
        }
        if (!emitted) return null;
        try js.appendSlice(self.alloc, "}\n");
        return try js.toOwnedSlice(self.alloc);
    }

    fn clientBinding(name: []const u8) bool {
        const reserved = "alert window arguments eval await break case catch class const continue debugger default delete do else enum export extends false finally for function if implements import in instanceof interface let new null package private protected public return static super switch this throw true try typeof var void while with yield";
        if (!isValidIdent(name)) return false;
        for (name) |ch| if (!std.ascii.isAscii(ch)) return false;
        var words = std.mem.splitScalar(u8, reserved, ' ');
        while (words.next()) |word| if (std.mem.eql(u8, word, name)) return false;
        return true;
    }

    fn alertExpression(expression: []const u8, param: []const u8) bool {
        var expr = expression;
        while (true) {
            if (scanQuotedString(expr)) |literal| {
                var i: usize = 1;
                while (i < literal.end_idx) : (i += 1) {
                    if (expr[i] == '\\') {
                        i += 1;
                        if (std.mem.findScalar(u8, "\\'\"nrtbfv", expr[i]) == null) return false;
                    }
                }
                expr = expr[literal.end_idx + 1 ..];
            } else if (param.len != 0 and std.mem.startsWith(u8, expr, param)) {
                expr = expr[param.len..];
            } else return false;
            expr = trimAscii(expr);
            if (expr.len == 0) return true;
            if (expr[0] != '+') return false;
            expr = trimAscii(expr[1..]);
        }
    }

    fn scanQuotedString(s: []const u8) ?struct { end_idx: usize, quote: u8 } {
        if (s.len < 2) return null;
        const quote = s[0];
        if (quote != '"' and quote != '\'') return null;
        var escaped = false;
        var i: usize = 1;
        while (i < s.len) : (i += 1) {
            const c = s[i];
            if (escaped) {
                escaped = false;
            } else if (c == '\\') {
                escaped = true;
            } else if (c == quote) {
                return .{ .end_idx = i, .quote = quote };
            }
        }
        return null;
    }

    fn splitTopLevelComma(alloc: std.mem.Allocator, s: []const u8) ?[]const []const u8 {
        var parts: std.ArrayList([]const u8) = .empty;
        var depth: usize = 0;
        var in_quote: ?u8 = null;
        var escaped = false;
        var start: usize = 0;

        for (s, 0..) |c, idx| {
            if (in_quote) |q| {
                if (escaped) {
                    escaped = false;
                } else if (c == '\\') {
                    escaped = true;
                } else if (c == q) {
                    in_quote = null;
                }
            } else {
                switch (c) {
                    '"', '\'' => in_quote = c,
                    '[', '{', '(' => depth += 1,
                    ']', '}', ')' => {
                        if (depth == 0) return null;
                        depth -= 1;
                    },
                    ',' => {
                        if (depth == 0) {
                            const piece = trimAscii(s[start..idx]);
                            if (piece.len > 0) parts.append(alloc, piece) catch return null;
                            start = idx + 1;
                        }
                    },
                    else => {},
                }
            }
        }
        if (depth != 0 or in_quote != null) return null;
        const tail = trimAscii(s[start..]);
        if (tail.len > 0) parts.append(alloc, tail) catch return null;
        return parts.items;
    }

    fn findTopLevelColon(s: []const u8) ?usize {
        var in_quote: ?u8 = null;
        var escaped = false;
        for (s, 0..) |c, idx| {
            if (in_quote) |q| {
                if (escaped) {
                    escaped = false;
                } else if (c == '\\') {
                    escaped = true;
                } else if (c == q) {
                    in_quote = null;
                }
            } else if (c == '"' or c == '\'') {
                in_quote = c;
            } else if (c == ':') {
                return idx;
            }
        }
        return null;
    }

    fn normalizeSafeLiteral(alloc: std.mem.Allocator, raw: []const u8, js: bool) ?struct { val: []const u8, ty: []const u8 } {
        const trimmed = trimAscii(raw);
        if (trimmed.len == 0) return null;
        if (std.mem.eql(u8, trimmed, "True") or std.mem.eql(u8, trimmed, "true")) {
            return .{ .val = "true", .ty = "bool" };
        }
        if (std.mem.eql(u8, trimmed, "False") or std.mem.eql(u8, trimmed, "false")) {
            return .{ .val = "false", .ty = "bool" };
        }
        if (std.mem.eql(u8, trimmed, "None") or std.mem.eql(u8, trimmed, "null")) {
            return .{ .val = "null", .ty = "any" };
        }

        if (scanQuotedString(trimmed)) |qinfo| {
            if (qinfo.end_idx + 1 == trimmed.len) {
                const inner = trimmed[1..qinfo.end_idx];
                if (std.mem.findScalar(u8, inner, '\n') != null or
                    std.mem.findScalar(u8, inner, '\r') != null)
                {
                    return null;
                }
                if (qinfo.quote == '\'') {
                    var out: std.ArrayList(u8) = .empty;
                    out.append(alloc, '"') catch return null;
                    var i: usize = 0;
                    while (i < inner.len) {
                        if (i + 1 < inner.len and inner[i] == '\\' and inner[i + 1] == '\'') {
                            out.append(alloc, '\'') catch return null;
                            i += 2;
                        } else if (inner[i] == '"') {
                            out.appendSlice(alloc, "\\\"") catch return null;
                            i += 1;
                        } else {
                            out.append(alloc, inner[i]) catch return null;
                            i += 1;
                        }
                    }
                    out.append(alloc, '"') catch return null;
                    return .{ .val = out.items, .ty = "string" };
                } else {
                    return .{ .val = trimmed, .ty = "string" };
                }
            }
            return null;
        }

        // Safe numeric literal
        var num_ok = true;
        var has_dot = false;
        for (trimmed) |b| {
            if (b == '.') {
                has_dot = true;
            } else if (!std.ascii.isDigit(b) and b != '-') {
                num_ok = false;
                break;
            }
        }
        if (num_ok) {
            if (std.fmt.parseFloat(f64, trimmed)) |f| {
                if (std.math.isFinite(f)) {
                    return .{ .val = trimmed, .ty = if (has_dot) "f32" else "i32" };
                }
            } else |_| {}
        }

        // Array literal
        if (trimmed.len >= 2 and trimmed[0] == '[' and trimmed[trimmed.len - 1] == ']') {
            const inner = trimAscii(trimmed[1 .. trimmed.len - 1]);
            if (inner.len == 0) return .{ .val = "[]", .ty = "list" };
            const items = splitTopLevelComma(alloc, inner) orelse return null;
            var out: std.ArrayList(u8) = .empty;
            out.append(alloc, '[') catch return null;
            for (items, 0..) |item, idx| {
                if (idx > 0) out.appendSlice(alloc, ", ") catch return null;
                const norm = normalizeSafeLiteral(alloc, item, js) orelse return null;
                out.appendSlice(alloc, norm.val) catch return null;
            }
            out.append(alloc, ']') catch return null;
            return .{ .val = out.items, .ty = "list" };
        }

        // Object literal
        if (trimmed.len >= 2 and trimmed[0] == '{' and trimmed[trimmed.len - 1] == '}') {
            const inner = trimAscii(trimmed[1 .. trimmed.len - 1]);
            if (inner.len == 0) return .{ .val = "{}", .ty = "dict" };
            const pairs = splitTopLevelComma(alloc, inner) orelse return null;
            var out: std.ArrayList(u8) = .empty;
            out.append(alloc, '{') catch return null;
            for (pairs, 0..) |pair, idx| {
                if (idx > 0) out.appendSlice(alloc, ", ") catch return null;
                const colon = findTopLevelColon(pair) orelse return null;
                const key = trimAscii(pair[0..colon]);
                if (js and isValidIdent(key)) {
                    out.append(alloc, '"') catch return null;
                    out.appendSlice(alloc, key) catch return null;
                    out.append(alloc, '"') catch return null;
                } else {
                    const k_norm = normalizeSafeLiteral(alloc, key, js) orelse return null;
                    if (!std.mem.eql(u8, k_norm.ty, "string")) return null;
                    out.appendSlice(alloc, k_norm.val) catch return null;
                }
                const v_norm = normalizeSafeLiteral(alloc, pair[colon + 1 ..], js) orelse return null;
                out.appendSlice(alloc, ": ") catch return null;
                out.appendSlice(alloc, v_norm.val) catch return null;
            }
            out.append(alloc, '}') catch return null;
            return .{ .val = out.items, .ty = "dict" };
        }

        return null;
    }

    pub fn isValidIdent(name: []const u8) bool {
        if (name.len == 0) return false;
        for (name, 0..) |b, i| {
            if (i == 0) {
                if (!(std.ascii.isAlphabetic(b) or b == '_' or b >= 0x80)) return false;
            } else {
                if (!(std.ascii.isAlphanumeric(b) or b == '_' or b >= 0x80)) return false;
            }
        }
        return true;
    }

    fn normalizeEventAttr(alloc: std.mem.Allocator, attr_name: []const u8) !?struct {
        name: []const u8,
        modifiers: []const []const u8,
    } {
        var it = std.mem.splitScalar(u8, attr_name, '|');
        const base_raw = it.next() orelse return null;

        const base: []const u8 = if (std.mem.startsWith(u8, base_raw, "on:"))
            base_raw["on:".len..]
        else if (std.mem.startsWith(u8, base_raw, "on")) blk: {
            const candidate = base_raw["on".len..];
            if (!supported_events.has(candidate)) return null;
            break :blk candidate;
        } else base_raw;

        if (!supported_events.has(base)) return null;

        var mods: std.ArrayList([]const u8) = .empty;
        while (it.next()) |m| {
            if (m.len > 0) try mods.append(alloc, m);
        }
        return .{ .name = base, .modifiers = mods.items };
    }

    fn countBracesInLine(line: []const u8) i32 {
        var delta: i32 = 0;
        var in_q: ?u8 = null;
        var esc = false;
        for (line) |c| {
            if (in_q) |q| {
                if (esc) {
                    esc = false;
                } else if (c == '\\') {
                    esc = true;
                } else if (c == q) {
                    in_q = null;
                }
            } else if (c == '"' or c == '\'' or c == '`') {
                in_q = c;
            } else if (c == '{') {
                delta += 1;
            } else if (c == '}') {
                delta -= 1;
            }
        }
        return delta;
    }

    fn isEqOpChar(b: u8) bool {
        return switch (b) {
            '=', '+', '-', '*', '/', '<', '>', '!' => true,
            else => false,
        };
    }

    fn extractScriptDeclarations(
        self: *Parser,
        imports: *std.ArrayList(ast.ComponentImport),
        props: *std.ArrayList(ast.PropDecl),
        states: *std.ArrayList(ast.StateVar),
        derived: *std.ArrayList(ast.DerivedVar),
        effects: *std.ArrayList(ast.ReactiveEffect),
        script: *const ast.ScriptBlock,
    ) !void {
        var lines: std.ArrayList([]const u8) = .empty;
        var line_it = std.mem.splitScalar(u8, script.code, '\n');
        while (line_it.next()) |raw| {
            try lines.append(self.alloc, std.mem.trimEnd(u8, raw, "\r"));
        }

        var idx: usize = 0;
        var brace_depth: i32 = 0;

        while (idx < lines.items.len) {
            const line_offset = idx;
            const raw_line = lines.items[idx];
            idx += 1;

            if (brace_depth > 0) {
                brace_depth += countBracesInLine(raw_line);
                if (brace_depth < 0) brace_depth = 0;
                continue;
            }

            if (raw_line.len == 0 or raw_line[0] == ' ' or raw_line[0] == '\t') {
                brace_depth += countBracesInLine(raw_line);
                continue;
            }

            const line = trimAscii(raw_line);

            if (script.lang == .js) {
                if (std.mem.startsWith(u8, line, "import ")) {
                    const after_imp = line["import ".len..];
                    const clean_imp = trimAscii(std.mem.trimEnd(u8, after_imp, "; \t\r"));
                    if (std.mem.findPos(u8, clean_imp, 0, " from ")) |from_idx| {
                        const name = trimAscii(clean_imp[0..from_idx]);
                        const path_raw = trimAscii(clean_imp[from_idx + 6 ..]);
                        const path = std.mem.trim(u8, path_raw, "'\"");
                        if (isValidIdent(name) and std.mem.endsWith(u8, path, ".zvelte")) {
                            var dup = false;
                            for (imports.items) |imp| {
                                if (std.mem.eql(u8, imp.name, name)) {
                                    dup = true;
                                    break;
                                }
                            }
                            if (!dup) {
                                try imports.append(self.alloc, .{
                                    .name = name,
                                    .path = path,
                                    .line = script.line + line_offset,
                                });
                            }
                        }
                    }
                    continue;
                }

                if (std.mem.startsWith(u8, line, "export let ")) {
                    const after_exp = line["export let ".len..];
                    const clean_prop = trimAscii(std.mem.trimEnd(u8, after_exp, "; \t\r"));
                    if (std.mem.findScalar(u8, clean_prop, '=')) |eq_idx| {
                        const lhs_raw = if (std.mem.findScalar(u8, clean_prop[0..eq_idx], ':')) |ci|
                            clean_prop[0..ci]
                        else
                            clean_prop[0..eq_idx];
                        const lhs = trimAscii(lhs_raw);
                        const rhs = trimAscii(clean_prop[eq_idx + 1 ..]);
                        if (isValidIdent(lhs) and !hasProp(props.items, lhs)) {
                            try props.append(self.alloc, .{
                                .name = lhs,
                                .default_value = if (rhs.len == 0) null else rhs,
                                .line = script.line + line_offset,
                            });
                        }
                    } else {
                        const lhs_raw = if (std.mem.findScalar(u8, clean_prop, ':')) |ci|
                            clean_prop[0..ci]
                        else
                            clean_prop;
                        const lhs = trimAscii(lhs_raw);
                        if (isValidIdent(lhs) and !hasProp(props.items, lhs)) {
                            try props.append(self.alloc, .{
                                .name = lhs,
                                .default_value = null,
                                .line = script.line + line_offset,
                            });
                        }
                    }
                    continue;
                }

                if (std.mem.find(u8, line, "$props()") != null) {
                    const clean_p = trimAscii(std.mem.trimEnd(u8, line, "; \t\r"));
                    if (std.mem.findScalar(u8, clean_p, '{')) |lb| {
                        if (std.mem.findScalar(u8, clean_p, '}')) |rb| {
                            if (lb < rb) {
                                const inner = clean_p[lb + 1 .. rb];
                                if (splitTopLevelComma(self.alloc, inner)) |items| {
                                    for (items) |item| {
                                        if (std.mem.findScalar(u8, item, '=')) |eq_idx| {
                                            const lhs = trimAscii(item[0..eq_idx]);
                                            const rhs = trimAscii(item[eq_idx + 1 ..]);
                                            if (isValidIdent(lhs) and !hasProp(props.items, lhs)) {
                                                try props.append(self.alloc, .{
                                                    .name = lhs,
                                                    .default_value = rhs,
                                                    .line = script.line + line_offset,
                                                });
                                            }
                                        } else if (isValidIdent(item) and !hasProp(props.items, item)) {
                                            try props.append(self.alloc, .{
                                                .name = item,
                                                .default_value = null,
                                                .line = script.line + line_offset,
                                            });
                                        }
                                    }
                                }
                                continue;
                            }
                        }
                    }
                }

                if (std.mem.startsWith(u8, line, "onMount(") or
                    std.mem.startsWith(u8, line, "onDestroy(") or
                    std.mem.startsWith(u8, line, "$effect("))
                {
                    brace_depth += countBracesInLine(raw_line);
                    continue;
                }
            }

            if (line.len == 0 or
                line[0] == '#' or
                std.mem.startsWith(u8, line, "//") or
                std.mem.startsWith(u8, line, "/*") or
                std.mem.startsWith(u8, line, "import ") or
                std.mem.startsWith(u8, line, "from ") or
                std.mem.startsWith(u8, line, "def ") or
                std.mem.startsWith(u8, line, "async def ") or
                std.mem.startsWith(u8, line, "class ") or
                std.mem.startsWith(u8, line, "pub ") or
                std.mem.startsWith(u8, line, "fn ") or
                std.mem.startsWith(u8, line, "return ") or
                std.mem.startsWith(u8, line, "use ") or
                std.mem.startsWith(u8, line, "extern "))
            {
                brace_depth += countBracesInLine(raw_line);
                continue;
            }

            if (script.lang == .js and std.mem.startsWith(u8, line, "$:")) {
                const after_trim = trimAscii(line[2..]);
                var is_derived_assign = false;
                const clean_stmt = trimAscii(std.mem.trimEnd(u8, after_trim, "; \t\r"));
                if (!std.mem.startsWith(u8, after_trim, "{") and
                    !std.mem.startsWith(u8, after_trim, "if") and
                    !std.mem.startsWith(u8, after_trim, "for"))
                {
                    if (std.mem.findScalar(u8, clean_stmt, '=')) |eq_idx| {
                        const prev_ok = eq_idx == 0 or !isEqOpChar(clean_stmt[eq_idx - 1]);
                        const next_ok = eq_idx + 1 >= clean_stmt.len or clean_stmt[eq_idx + 1] != '=';
                        if (prev_ok and next_ok) {
                            const lhs = trimAscii(clean_stmt[0..eq_idx]);
                            const rhs = trimAscii(clean_stmt[eq_idx + 1 ..]);
                            if (isValidIdent(lhs) and rhs.len > 0) {
                                is_derived_assign = true;
                                var found = false;
                                for (derived.items) |*d| {
                                    if (std.mem.eql(u8, d.name, lhs)) {
                                        d.expression = rhs;
                                        found = true;
                                        break;
                                    }
                                }
                                if (!found) {
                                    try derived.append(self.alloc, .{
                                        .name = lhs,
                                        .expression = rhs,
                                        .line = script.line + line_offset,
                                    });
                                }
                            }
                        }
                    }
                }

                if (!is_derived_assign and after_trim.len > 0) {
                    var eff_buf: std.ArrayList(u8) = .empty;
                    try eff_buf.appendSlice(self.alloc, after_trim);
                    var eff_depth = countBracesInLine(after_trim);
                    while (eff_depth > 0 and idx < lines.items.len) {
                        const next_line = lines.items[idx];
                        idx += 1;
                        try eff_buf.append(self.alloc, '\n');
                        try eff_buf.appendSlice(self.alloc, next_line);
                        eff_depth += countBracesInLine(next_line);
                    }
                    try effects.append(self.alloc, .{
                        .code = eff_buf.items,
                        .line = script.line + line_offset,
                    });
                }
                continue;
            }

            brace_depth += countBracesInLine(raw_line);
            if (brace_depth > 0) continue;

            var clean_line = line;
            if (script.lang == .js) {
                if (std.mem.startsWith(u8, clean_line, "let ")) {
                    clean_line = trimAscii(clean_line["let ".len..]);
                } else if (std.mem.startsWith(u8, clean_line, "var ")) {
                    clean_line = trimAscii(clean_line["var ".len..]);
                } else if (std.mem.startsWith(u8, clean_line, "const ")) {
                    clean_line = trimAscii(clean_line["const ".len..]);
                }
            } else if (script.lang == .rust) {
                if (std.mem.startsWith(u8, clean_line, "let mut ")) {
                    clean_line = trimAscii(clean_line["let mut ".len..]);
                } else if (std.mem.startsWith(u8, clean_line, "let ")) {
                    clean_line = trimAscii(clean_line["let ".len..]);
                } else if (std.mem.startsWith(u8, clean_line, "const ")) {
                    clean_line = trimAscii(clean_line["const ".len..]);
                } else if (std.mem.startsWith(u8, clean_line, "static ")) {
                    clean_line = trimAscii(clean_line["static ".len..]);
                }
            }

            const eq_idx = std.mem.findScalar(u8, clean_line, '=') orelse continue;
            if (eq_idx > 0 and isEqOpChar(clean_line[eq_idx - 1])) continue;
            if (eq_idx + 1 < clean_line.len and clean_line[eq_idx + 1] == '=') continue;

            var raw_lhs = trimAscii(clean_line[0..eq_idx]);
            const raw_rhs = trimAscii(std.mem.trimEnd(u8, trimAscii(clean_line[eq_idx + 1 ..]), "; \t\r"));

            if (std.mem.findScalar(u8, raw_lhs, ':')) |ci| {
                raw_lhs = trimAscii(raw_lhs[0..ci]);
            }
            if (!isValidIdent(raw_lhs)) continue;

            const safe = normalizeSafeLiteral(self.alloc, raw_rhs, script.lang == .js) orelse continue;
            var dup = false;
            for (states.items) |s| {
                if (std.mem.eql(u8, s.name, raw_lhs)) {
                    dup = true;
                    break;
                }
            }
            if (!dup) {
                try states.append(self.alloc, .{
                    .name = raw_lhs,
                    .type_name = safe.ty,
                    .initial_value = safe.val,
                    .line = script.line,
                });
            }
        }
    }

    fn hasProp(props: []const ast.PropDecl, name: []const u8) bool {
        for (props) |p| {
            if (std.mem.eql(u8, p.name, name)) return true;
        }
        return false;
    }

    fn parseStateBlock(self: *Parser) ParseError![]const ast.StateVar {
        self.advanceBytes("<state>".len);
        const body_start = self.pos;
        const close_idx = std.mem.findPos(u8, self.source, self.pos, "</state>") orelse {
            self.advanceBytes(self.source.len - self.pos);
            return ParseError.UnterminatedState;
        };
        const body = self.source[body_start..close_idx];
        self.advanceBytes((close_idx - self.pos) + "</state>".len);

        var states: std.ArrayList(ast.StateVar) = .empty;
        var it = std.mem.splitScalar(u8, body, '\n');
        while (it.next()) |raw_line| {
            const trimmed = trimAscii(raw_line);
            if (trimmed.len == 0 or trimmed[0] == '#' or std.mem.startsWith(u8, trimmed, "//")) {
                continue;
            }
            const colon_idx = std.mem.findScalar(u8, trimmed, ':') orelse return ParseError.InvalidStateDeclaration;
            const eq_idx = std.mem.findScalar(u8, trimmed, '=') orelse return ParseError.InvalidStateDeclaration;
            if (colon_idx >= eq_idx) return ParseError.InvalidStateDeclaration;

            const name = trimAscii(trimmed[0..colon_idx]);
            const ty = trimAscii(trimmed[colon_idx + 1 .. eq_idx]);
            const init_val = trimAscii(std.mem.trimEnd(u8, trimAscii(trimmed[eq_idx + 1 ..]), "; \t\r"));

            try states.append(self.alloc, .{
                .name = name,
                .type_name = ty,
                .initial_value = init_val,
                .line = self.line,
            });
        }
        return states.items;
    }

    fn parseStyleBlock(self: *Parser) ParseError![]const u8 {
        self.advanceBytes("<style".len);
        while (self.peek()) |c| {
            _ = self.advanceByte();
            if (c == '>') break;
        }
        const body_start = self.pos;
        const close_idx = std.mem.findPos(u8, self.source, self.pos, "</style>") orelse {
            self.advanceBytes(self.source.len - self.pos);
            return ParseError.UnterminatedStyle;
        };
        const raw = self.source[body_start..close_idx];
        self.advanceBytes((close_idx - self.pos) + "</style>".len);
        return trimAscii(raw);
    }

    fn parseTransitionAttr(attr_name: []const u8) ?struct { dir: []const u8, kind: []const u8 } {
        var dir: []const u8 = "";
        var rest_slice: []const u8 = "";
        if (std.mem.startsWith(u8, attr_name, "transition:")) {
            dir = "both";
            rest_slice = attr_name["transition:".len..];
        } else if (std.mem.startsWith(u8, attr_name, "in:")) {
            dir = "in";
            rest_slice = attr_name["in:".len..];
        } else if (std.mem.startsWith(u8, attr_name, "out:")) {
            dir = "out";
            rest_slice = attr_name["out:".len..];
        } else {
            return null;
        }
        const pipe_idx = std.mem.findScalar(u8, rest_slice, '|') orelse rest_slice.len;
        const kind = trimAscii(rest_slice[0..pipe_idx]);
        if (kind.len == 0) return null;
        return .{ .dir = dir, .kind = kind };
    }

    fn parseElement(self: *Parser) ParseError!ast.Node {
        const start_line = self.line;
        _ = self.advanceByte(); // '<'

        const tag_start = self.pos;
        while (self.peek()) |c| {
            if (c == '>' or c == '/' or c == ' ' or c == '\t' or c == '\n' or c == '\r') break;
            _ = self.advanceByte();
        }
        const tag = self.source[tag_start..self.pos];
        if (tag.len == 0) return ParseError.InvalidTag;

        var attributes: std.ArrayList(ast.Attribute) = .empty;
        var events: std.ArrayList(ast.EventBinding) = .empty;
        var bindings: std.ArrayList(ast.Binding) = .empty;
        var actions: std.ArrayList(ast.ActionBinding) = .empty;
        var transitions: std.ArrayList(ast.TransitionBinding) = .empty;

        while (self.pos < self.source.len and self.peek() != '>' and !self.startsWith("/>")) {
            self.skipWhitespace();
            if (self.peek() == '>' or self.startsWith("/>")) break;

            const aname_start = self.pos;
            while (self.peek()) |c| {
                if (c == '=' or c == '>' or c == ' ' or c == '\t' or c == '\n' or c == '\r' or
                    (c == '/' and self.startsWith("/>")))
                {
                    break;
                }
                _ = self.advanceByte();
            }
            const attr_name = self.source[aname_start..self.pos];

            self.skipWhitespace();
            if (self.peek() == '=') {
                _ = self.advanceByte();
                self.skipWhitespace();
                if (self.peek() == '{') {
                    const expr = try self.readBracedExpression();
                    if (std.mem.startsWith(u8, attr_name, "bind:")) {
                        try bindings.append(self.alloc, .{
                            .property = attr_name["bind:".len..],
                            .variable = expr,
                            .line = start_line,
                        });
                    } else if (std.mem.startsWith(u8, attr_name, "use:")) {
                        const raw_act = attr_name["use:".len..];
                        const pipe_idx = std.mem.findScalar(u8, raw_act, '|') orelse raw_act.len;
                        try actions.append(self.alloc, .{
                            .name = trimAscii(raw_act[0..pipe_idx]),
                            .param = if (expr.len == 0) null else expr,
                            .line = start_line,
                        });
                    } else if (parseTransitionAttr(attr_name)) |tr| {
                        try transitions.append(self.alloc, .{
                            .kind = tr.kind,
                            .direction = tr.dir,
                            .params = if (expr.len == 0) null else expr,
                            .line = start_line,
                        });
                    } else if (try normalizeEventAttr(self.alloc, attr_name)) |ev| {
                        try events.append(self.alloc, .{
                            .event_name = ev.name,
                            .expression = expr,
                            .modifiers = ev.modifiers,
                            .line = start_line,
                        });
                    } else {
                        const wrapped = try std.fmt.allocPrint(self.alloc, "{{{s}}}", .{expr});
                        try attributes.append(self.alloc, .{
                            .name = attr_name,
                            .value = wrapped,
                        });
                    }
                } else if (self.peek()) |q| {
                    if (q == '"' or q == '\'') {
                        _ = self.advanceByte();
                        const val_start = self.pos;
                        while (self.peek()) |c| {
                            if (c == q) break;
                            _ = self.advanceByte();
                        }
                        const val = self.source[val_start..self.pos];
                        if (self.peek() == q) _ = self.advanceByte();
                        try attributes.append(self.alloc, .{
                            .name = attr_name,
                            .value = val,
                        });
                    }
                }
            } else if (std.mem.startsWith(u8, attr_name, "use:")) {
                const raw_act = attr_name["use:".len..];
                const pipe_idx = std.mem.findScalar(u8, raw_act, '|') orelse raw_act.len;
                try actions.append(self.alloc, .{
                    .name = trimAscii(raw_act[0..pipe_idx]),
                    .param = null,
                    .line = start_line,
                });
            } else if (parseTransitionAttr(attr_name)) |tr| {
                try transitions.append(self.alloc, .{
                    .kind = tr.kind,
                    .direction = tr.dir,
                    .params = null,
                    .line = start_line,
                });
            } else if (attr_name.len > 0) {
                try attributes.append(self.alloc, .{
                    .name = attr_name,
                    .value = "",
                });
            }
        }

        const is_self_closing = if (self.startsWith("/>")) blk: {
            self.advanceBytes(2);
            break :blk true;
        } else if (self.peek() == '>') blk: {
            _ = self.advanceByte();
            break :blk void_elements.has(tag);
        } else false;

        const node_type: ast.NodeType = if (std.mem.eql(u8, tag, "slot")) .slot else .element;
        var slot_name: []const u8 = "";
        if (node_type == .slot) {
            for (attributes.items) |attr| {
                if (std.mem.eql(u8, attr.name, "name")) {
                    slot_name = attr.value;
                    break;
                }
            }
        }

        if (is_self_closing) {
            return .{
                .node_type = node_type,
                .tag = tag,
                .attributes = attributes.items,
                .events = events.items,
                .bindings = bindings.items,
                .actions = actions.items,
                .transitions = transitions.items,
                .content = slot_name,
                .line = start_line,
            };
        }

        var children: std.ArrayList(ast.Node) = .empty;
        const closing_tag = try std.fmt.allocPrint(self.alloc, "</{s}>", .{tag});

        while (self.pos < self.source.len) {
            if (self.startsWith(closing_tag)) {
                self.advanceBytes(closing_tag.len);
                return .{
                    .node_type = node_type,
                    .tag = tag,
                    .attributes = attributes.items,
                    .events = events.items,
                    .bindings = bindings.items,
                    .actions = actions.items,
                    .transitions = transitions.items,
                    .children = children.items,
                    .content = slot_name,
                    .line = start_line,
                };
            } else if (self.startsWith("</")) {
                return ParseError.MismatchedTag;
            } else if (try self.parseTemplateChild(ParseError.UnexpectedEOF)) |sub| {
                try children.append(self.alloc, sub);
            }
        }

        return ParseError.UnexpectedEOF;
    }

    fn parseTemplateChild(self: *Parser, block_close_err: ParseError) ParseError!?ast.Node {
        if (self.startsWith("<!--")) {
            _ = try self.skipHtmlComment();
            return null;
        } else if (self.startsWith("{#if")) {
            return try self.parseIfBlock();
        } else if (self.startsWith("{#each")) {
            return try self.parseEachBlock();
        } else if (self.startsWith("{#await")) {
            return try self.parseAwaitBlock();
        } else if (self.startsWith("{@html")) {
            return try self.parseRawHtml();
        } else if (self.peek() == '<') {
            return try self.parseElement();
        } else if (self.peek() == '{' and !self.startsWith("{/") and !self.startsWith("{:")) {
            return try self.parseInterpolation();
        } else if (self.peek() == '{') {
            return block_close_err;
        } else {
            const text = self.parseText();
            if (text.len == 0) return null;
            return .{
                .node_type = .text,
                .content = text,
                .line = self.line,
            };
        }
    }

    fn parseRawHtml(self: *Parser) ParseError!ast.Node {
        const line = self.line;
        const full = try self.readBracedExpression();
        const expr = if (std.mem.startsWith(u8, full, "@html"))
            trimAscii(full["@html".len..])
        else
            trimAscii(full);
        return .{
            .node_type = .raw_html,
            .content = expr,
            .line = line,
        };
    }

    fn readBracedExpression(self: *Parser) ParseError![]const u8 {
        _ = self.advanceByte(); // '{'
        const start = self.pos;
        var depth: usize = 1;
        var in_quote: ?u8 = null;
        var escaped = false;

        while (self.peek()) |c| {
            if (in_quote) |q| {
                if (escaped) {
                    escaped = false;
                } else if (c == '\\') {
                    escaped = true;
                } else if (c == q) {
                    in_quote = null;
                }
            } else {
                switch (c) {
                    '"', '\'', '`' => in_quote = c,
                    '{' => depth += 1,
                    '}' => {
                        depth -= 1;
                        if (depth == 0) {
                            const expr = self.source[start..self.pos];
                            _ = self.advanceByte();
                            return trimAscii(expr);
                        }
                    },
                    else => {},
                }
            }
            _ = self.advanceByte();
        }

        return ParseError.UnexpectedEOF;
    }

    fn parseInterpolation(self: *Parser) ParseError!ast.Node {
        const line = self.line;
        const expr = try self.readBracedExpression();
        return .{
            .node_type = .dynamic_text,
            .content = expr,
            .line = line,
        };
    }

    fn parseIfBlock(self: *Parser) ParseError!ast.Node {
        const start_line = self.line;
        self.advanceBytes("{#if".len);
        return self.parseIfBranch(start_line);
    }

    fn parseIfBranch(self: *Parser, start_line: usize) ParseError!ast.Node {
        self.skipWhitespace();
        const cond_start = self.pos;
        while (self.peek()) |c| {
            if (c == '}') break;
            _ = self.advanceByte();
        }
        const condition = trimAscii(self.source[cond_start..self.pos]);
        if (self.peek() == '}') _ = self.advanceByte();

        var consequent: std.ArrayList(ast.Node) = .empty;
        var alternate: std.ArrayList(ast.Node) = .empty;
        var in_else = false;

        while (self.pos < self.source.len) {
            if (self.startsWith("{/if}")) {
                self.advanceBytes("{/if}".len);
                return .{
                    .node_type = .if_block,
                    .condition = condition,
                    .consequent = consequent.items,
                    .alternate = alternate.items,
                    .line = start_line,
                };
            } else if (self.startsWith("{:else if")) {
                if (in_else) return ParseError.UnterminatedIfBlock;
                const branch_line = self.line;
                self.advanceBytes("{:else if".len);
                const nested_if = try self.parseIfBranch(branch_line);
                try alternate.append(self.alloc, nested_if);
                return .{
                    .node_type = .if_block,
                    .condition = condition,
                    .consequent = consequent.items,
                    .alternate = alternate.items,
                    .line = start_line,
                };
            } else if (self.startsWith("{:else}")) {
                self.advanceBytes("{:else}".len);
                in_else = true;
            } else if (self.startsWith("</")) {
                return ParseError.UnterminatedIfBlock;
            } else if (try self.parseTemplateChild(ParseError.UnterminatedIfBlock)) |sub| {
                if (in_else) {
                    try alternate.append(self.alloc, sub);
                } else {
                    try consequent.append(self.alloc, sub);
                }
            }
        }
        return ParseError.UnterminatedIfBlock;
    }

    fn parseEachBlock(self: *Parser) ParseError!ast.Node {
        const start_line = self.line;
        self.advanceBytes("{#each".len);
        self.skipWhitespace();

        const hdr_start = self.pos;
        while (self.peek()) |c| {
            if (c == '}') break;
            _ = self.advanceByte();
        }
        const header = self.source[hdr_start..self.pos];
        if (self.peek() == '}') _ = self.advanceByte();

        const as_idx = std.mem.find(u8, header, " as ") orelse return ParseError.InvalidEachSyntax;
        const collection = trimAscii(header[0..as_idx]);
        const rest_hdr = trimAscii(header[as_idx + 4 ..]);

        var binding_part: []const u8 = rest_hdr;
        var key_name: ?[]const u8 = null;
        if (std.mem.findScalar(u8, rest_hdr, '(')) |paren_idx| {
            binding_part = trimAscii(rest_hdr[0..paren_idx]);
            if (rest_hdr[rest_hdr.len - 1] != ')') return ParseError.InvalidEachSyntax;
            key_name = trimAscii(rest_hdr[paren_idx + 1 .. rest_hdr.len - 1]);
            if (key_name.?.len == 0) return ParseError.InvalidEachSyntax;
        }

        var item_name: []const u8 = binding_part;
        var index_name: ?[]const u8 = null;
        if (std.mem.findScalar(u8, binding_part, ',')) |comma_idx| {
            item_name = trimAscii(binding_part[0..comma_idx]);
            const idx_s = trimAscii(binding_part[comma_idx + 1 ..]);
            if (idx_s.len > 0) index_name = idx_s;
        }

        var children: std.ArrayList(ast.Node) = .empty;
        while (self.pos < self.source.len) {
            if (self.startsWith("{/each}")) {
                self.advanceBytes("{/each}".len);
                return .{
                    .node_type = .each_block,
                    .collection = collection,
                    .item_name = item_name,
                    .index_name = index_name,
                    .key_name = key_name,
                    .children = children.items,
                    .line = start_line,
                };
            } else if (self.startsWith("</")) {
                return ParseError.UnterminatedEachBlock;
            } else if (try self.parseTemplateChild(ParseError.UnterminatedEachBlock)) |sub| {
                try children.append(self.alloc, sub);
            }
        }
        return ParseError.UnterminatedEachBlock;
    }

    fn readTagHeader(self: *Parser) ParseError![]const u8 {
        const start = self.pos;
        var depth: usize = 1;
        var in_q: ?u8 = null;
        var esc = false;

        while (self.peek()) |c| {
            if (in_q) |q| {
                if (esc) {
                    esc = false;
                } else if (c == '\\') {
                    esc = true;
                } else if (c == q) {
                    in_q = null;
                }
            } else if (c == '"' or c == '\'' or c == '`') {
                in_q = c;
            } else if (c == '{') {
                depth += 1;
            } else if (c == '}') {
                depth -= 1;
                if (depth == 0) {
                    const hdr = self.source[start..self.pos];
                    _ = self.advanceByte();
                    return hdr;
                }
            }
            _ = self.advanceByte();
        }
        return ParseError.UnterminatedAwaitBlock;
    }

    fn parseAwaitBlock(self: *Parser) ParseError!ast.Node {
        const AwaitSection = enum { pending, then_sec, catch_sec };
        const start_line = self.line;
        self.advanceBytes("{#await".len);
        const hdr_raw = try self.readTagHeader();
        const hdr = trimAscii(hdr_raw);
        if (hdr.len == 0) return ParseError.InvalidAwaitSyntax;

        var await_expr: []const u8 = hdr;
        var then_binding: ?[]const u8 = null;
        var section: AwaitSection = .pending;

        if (std.mem.findLast(u8, hdr, " then ")) |t_idx| {
            const lhs = trimAscii(hdr[0..t_idx]);
            const rhs = trimAscii(hdr[t_idx + 6 ..]);
            if (lhs.len == 0 or !isValidIdent(rhs)) return ParseError.InvalidAwaitSyntax;
            await_expr = lhs;
            then_binding = rhs;
            section = .then_sec;
        }

        var catch_binding: ?[]const u8 = null;
        var pending: std.ArrayList(ast.Node) = .empty;
        var then_nodes: std.ArrayList(ast.Node) = .empty;
        var catch_nodes: std.ArrayList(ast.Node) = .empty;

        while (self.pos < self.source.len) {
            if (self.startsWith("{/await}")) {
                self.advanceBytes("{/await}".len);
                return .{
                    .node_type = .await_block,
                    .await_expr = await_expr,
                    .then_binding = then_binding,
                    .catch_binding = catch_binding,
                    .children = pending.items,
                    .consequent = then_nodes.items,
                    .alternate = catch_nodes.items,
                    .line = start_line,
                };
            } else if (self.startsWith("{:then")) {
                if (section == .catch_sec) return ParseError.InvalidAwaitSyntax;
                self.advanceBytes("{:then".len);
                const h = try self.readTagHeader();
                const b = trimAscii(h);
                if (b.len > 0) {
                    if (!isValidIdent(b)) return ParseError.InvalidAwaitSyntax;
                    then_binding = b;
                }
                section = .then_sec;
            } else if (self.startsWith("{:catch")) {
                self.advanceBytes("{:catch".len);
                const h = try self.readTagHeader();
                const b = trimAscii(h);
                if (b.len > 0) {
                    if (!isValidIdent(b)) return ParseError.InvalidAwaitSyntax;
                    catch_binding = b;
                }
                section = .catch_sec;
            } else if (self.startsWith("</")) {
                return ParseError.UnterminatedAwaitBlock;
            } else if (try self.parseTemplateChild(ParseError.UnterminatedAwaitBlock)) |sub| {
                switch (section) {
                    .pending => try pending.append(self.alloc, sub),
                    .then_sec => try then_nodes.append(self.alloc, sub),
                    .catch_sec => try catch_nodes.append(self.alloc, sub),
                }
            }
        }
        return ParseError.UnterminatedAwaitBlock;
    }

    fn parseText(self: *Parser) []const u8 {
        const start = self.pos;
        while (self.peek()) |c| {
            if (c == '<' or c == '{') break;
            _ = self.advanceByte();
        }
        return self.source[start..self.pos];
    }
};

pub fn parseComponent(alloc: std.mem.Allocator, source: []const u8) ParseError!ast.Component {
    var parser = Parser.init(alloc, source);
    return parser.parse();
}

test "parseComponent full syntax" {
    const src =
        \\<script>
        \\import Card from './Card.zvelte';
        \\export let title = "Hello";
        \\let count = 0;
        \\$: doubled = count * 2;
        \\</script>
        \\<Card {title}>
        \\  {#if count > 0}
        \\    <p in:fade>{doubled}</p>
        \\  {:else if count == 0}
        \\    <p>zero</p>
        \\  {/if}
        \\</Card>
    ;
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const comp = try parseComponent(arena.allocator(), src);
    try std.testing.expectEqual(@as(usize, 1), comp.imports.len);
    try std.testing.expectEqualStrings("Card", comp.imports[0].name);
    try std.testing.expectEqual(@as(usize, 1), comp.props.len);
    try std.testing.expectEqualStrings("title", comp.props[0].name);
}

test "Python alert handlers stay in the browser and respect explicit server context" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();
    const source = "<script lang='py'>\r\n\tdef greet() :\r\n\talert('Welcome to Svelte!');\r\n</script>" ++
        "<script lang='py' context='server'>def hello():\n  alert('server')</script>" ++
        "<script lang='python'>def api():\n  alert('x'); run('payload')</script>";
    const comp = try parseComponent(alloc, source);
    try std.testing.expect(comp.scripts[0].context == .client and comp.scripts[0].lang == .js);
    try std.testing.expect(std.mem.find(u8, comp.scripts[0].code, "window.alert('Welcome to Svelte!');") != null);
    try std.testing.expect(comp.scripts[1].context == .server and comp.scripts[2].context == .server);
    try std.testing.expectError(ParseError.UnsupportedPythonClient, parseComponent(alloc, "<script lang='py' context='client'>def show():\n  alert(secret)</script>"));
}

test "Python UI resolves parameters and loops before JS generation" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const comp = try parseComponent(arena.allocator(),
        \\<script lang="py">
        \\    count = 0
        \\    def total(count):
        \\        value = 0
        \\        for i in range(1,count):
        \\            value += i
        \\        return value
        \\    def compute():
        \\        count = total(6)
        \\</script><button onclick={compute}>{count}</button>
    );
    const sc = comp.scripts[0];
    try std.testing.expect(sc.context == .client and sc.compiled_python);
    try std.testing.expect(std.mem.find(u8, sc.code, "state.count = total(6)") != null);
    try std.testing.expect(std.mem.find(u8, sc.code, "__end=count") != null);
    try std.testing.expect(std.mem.find(u8, sc.code, "state.value") == null);
    try std.testing.expect(std.mem.find(u8, sc.code, "__py_range") == null);
}
test "Python keeps server modules private and rejects invalid browser names" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    for ([_][]const u8{ "import os", "class Widget: pass", "def f(): return missing", "def update(): pass", "x = derived(1)\ndef change(): x = 2", "count = 9007199254740993" }) |bad| {
        try std.testing.expectError(ParseError.UnsupportedPythonClient, parseComponent(a, try std.mem.concat(a, u8, &.{ "<script lang='py' context='client'>", bad, "</script><p>Test</p>" })));
    }
    for ([_][]const u8{ "<script lang='py'>def api(): return 3</script>", "<script lang='py'>import os</script><p>Backend</p>", "<script lang='python'>def api(): return 3</script><p>Backend</p>" }) |src| {
        const comp = try parseComponent(a, src);
        try std.testing.expect(comp.scripts[0].context == .server);
    }
}
test "Python derived filtered count emits only required helpers" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const comp = try parseComponent(arena.allocator(), "<script lang='py'>rows = []\nn = derived(len([row for row in rows if not row.done]))</script><p>{n}</p>");
    try std.testing.expectEqualStrings("__py_count(rows,\"done\",false)", comp.derived[0].expression);
    try std.testing.expectEqual(@as(usize, 1), std.mem.count(u8, comp.scripts[0].code, "function __py_truth("));
    try std.testing.expect(std.mem.find(u8, comp.scripts[0].code, "__py_mul") == null);
}

test "native modules and CPython fallback resolve names across scripts" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const a = arena.allocator();
    const comp = try parseComponent(a,
        \\<script lang="py">
        \\count = 0
        \\def inc(n):
        \\    count += double(n)
        \\</script>
        \\<script lang="py">
        \\def double(n: int):
        \\    return n * 2
        \\</script>
        \\<button onclick={inc(2)}>{count if count else 0}</button>
    );
    try std.testing.expect(std.mem.find(u8, comp.scripts[0].code, "state.count += double(n)") != null);
    try std.testing.expect(std.mem.find(u8, comp.scripts[0].code, "function __py_truth(") != null);
    try std.testing.expect(std.mem.find(u8, comp.scripts[1].code, "function double(n)") != null);
}
