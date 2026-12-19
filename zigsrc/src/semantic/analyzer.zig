const std = @import("std");
const ast = @import("../source/ast.zig");
const cfg_types = @import("../config/types.zig");

pub const SemanticError = error{
    RustBlockNotAllowedInPythonMode,
    PythonBlockNotAllowedInRustMode,
    DuplicateStateVariable,
    UnsupportedStateType,
    UnknownStateInEvent,
    UnknownStateInBinding,
    UnknownCollectionInEach,
    UnknownStateInExpression,
    UnknownComponent,
    OutOfMemory,
};

pub const StringSet = std.StringHashMap(void);

pub const SemanticModel = struct {
    component: ast.Component,
    state_names: std.StringHashMap(ast.StateVar),
    func_names: StringSet,
};

const builtin_map = std.StaticStringMap(void).initComptime(.{
    .{ "update", {} },
    .{ "console", {} },
    .{ "alert", {} },
    .{ "fetch", {} },
    .{ "window", {} },
    .{ "document", {} },
    .{ "setTimeout", {} },
    .{ "setInterval", {} },
    .{ "clearTimeout", {} },
    .{ "clearInterval", {} },
    .{ "true", {} },
    .{ "false", {} },
    .{ "null", {} },
    .{ "undefined", {} },
    .{ "this", {} },
    .{ "event", {} },
    .{ "Math", {} },
    .{ "JSON", {} },
    .{ "Array", {} },
    .{ "Object", {} },
    .{ "String", {} },
    .{ "Number", {} },
    .{ "Boolean", {} },
    .{ "Date", {} },
    .{ "Promise", {} },
    .{ "Error", {} },
    .{ "Map", {} },
    .{ "Set", {} },
    .{ "Intl", {} },
    .{ "URL", {} },
    .{ "parseInt", {} },
    .{ "parseFloat", {} },
    .{ "isNaN", {} },
    .{ "isFinite", {} },
    .{ "encodeURIComponent", {} },
    .{ "decodeURIComponent", {} },
    .{ "Infinity", {} },
    .{ "NaN", {} },
    .{ "const", {} },
    .{ "let", {} },
    .{ "var", {} },
    .{ "function", {} },
    .{ "return", {} },
    .{ "new", {} },
    .{ "typeof", {} },
    .{ "instanceof", {} },
    .{ "void", {} },
    .{ "delete", {} },
    .{ "async", {} },
    .{ "await", {} },
    .{ "if", {} },
    .{ "else", {} },
    .{ "for", {} },
    .{ "while", {} },
    .{ "do", {} },
    .{ "switch", {} },
    .{ "case", {} },
    .{ "break", {} },
    .{ "continue", {} },
    .{ "default", {} },
    .{ "try", {} },
    .{ "catch", {} },
    .{ "finally", {} },
    .{ "throw", {} },
    .{ "in", {} },
    .{ "of", {} },
    .{ "onMount", {} },
    .{ "onDestroy", {} },
    .{ "WebAssembly", {} },
    .{ "WebSocket", {} },
    .{ "BigInt", {} },
    .{ "TextEncoder", {} },
    .{ "TextDecoder", {} },
    .{ "navigate", {} },
    .{ "$route", {} },
    .{ "$params", {} },
    .{ "$effect", {} },
    .{ "__zvelte_rpc", {} },
    .{ "__zvelte_rpc_stream", {} },
    .{ "__zvelte_ws_rpc", {} },
    .{ "__zvelte_ws_stream", {} },
    .{ "__zvelte_wasi_stdout", {} },
    .{ "__zvelte_wasm", {} },
    .{ "__zvelte_wasm_memory", {} },
});

const valid_state_types = std.StaticStringMap(void).initComptime(.{
    .{ "i32", {} },
    .{ "i64", {} },
    .{ "u32", {} },
    .{ "u64", {} },
    .{ "f32", {} },
    .{ "f64", {} },
    .{ "bool", {} },
    .{ "string", {} },
    .{ "any", {} },
    .{ "list", {} },
    .{ "dict", {} },
    .{ "object", {} },
    .{ "array", {} },
});

const builtin_transitions = std.StaticStringMap(void).initComptime(.{
    .{ "fade", {} },
    .{ "fly", {} },
    .{ "scale", {} },
    .{ "slide", {} },
});

fn isBuiltin(name: []const u8) bool {
    return builtin_map.has(name);
}

fn trimAscii(s: []const u8) []const u8 {
    return std.mem.trim(u8, s, " \t\r\n");
}

fn isWs(b: u8) bool {
    return b == ' ' or b == '\t' or b == '\n' or b == '\r';
}

fn isIdentStart(b: u8) bool {
    return std.ascii.isAlphabetic(b) or b == '_' or b == '$' or b >= 0x80;
}

fn isIdentCont(b: u8) bool {
    return std.ascii.isAlphanumeric(b) or b == '_' or b == '$' or b >= 0x80;
}

fn extractScriptFunctions(alloc: std.mem.Allocator, script: *const ast.ScriptBlock, funcs: *StringSet) !void {
    var lines = std.mem.splitScalar(u8, script.code, '\n');
    while (lines.next()) |raw_untrimmed| {
        const raw_line = std.mem.trimEnd(u8, raw_untrimmed, "\r");
        const line = trimAscii(raw_line);
        if (script.lang == .python) {
            if (line.ptr != raw_line.ptr) continue;
            const rest: ?[]const u8 = if (std.mem.startsWith(u8, line, "def "))
                line["def ".len..]
            else if (std.mem.startsWith(u8, line, "async def "))
                line["async def ".len..]
            else
                null;
            if (rest) |r| {
                if (std.mem.findScalar(u8, r, '(')) |paren_idx| {
                    const fn_name = trimAscii(r[0..paren_idx]);
                    if (fn_name.len > 0) {
                        try funcs.put(fn_name, {});
                        const stream_name = try std.fmt.allocPrint(alloc, "{s}_stream", .{fn_name});
                        try funcs.put(stream_name, {});
                        inline for (.{ "_ws", "_ws_stream" }) |suffix| try funcs.put(try std.mem.concat(alloc, u8, &.{ fn_name, suffix }), {});
                    }
                }
            }
        } else if (script.lang == .rust) {
            if (std.mem.find(u8, line, "fn ")) |fn_idx| {
                const after_fn = line[fn_idx + 3 ..];
                if (std.mem.findScalar(u8, after_fn, '(')) |paren_idx| {
                    const fn_name = trimAscii(after_fn[0..paren_idx]);
                    if (fn_name.len > 0) try funcs.put(fn_name, {});
                }
            }
        } else if (script.lang == .js) {
            const after_kw: ?[]const u8 = if (std.mem.startsWith(u8, line, "function "))
                line["function ".len..]
            else if (std.mem.startsWith(u8, line, "async function "))
                line["async function ".len..]
            else
                null;
            if (after_kw) |ak| {
                if (std.mem.findScalar(u8, ak, '(')) |paren_idx| {
                    const fn_name = trimAscii(ak[0..paren_idx]);
                    if (fn_name.len > 0) try funcs.put(fn_name, {});
                }
            } else if (raw_line.len > 0 and raw_line[0] != ' ' and raw_line[0] != '\t' and
                std.mem.find(u8, line, "$props()") == null)
            {
                const after_decl: ?[]const u8 = if (std.mem.startsWith(u8, line, "const "))
                    line["const ".len..]
                else if (std.mem.startsWith(u8, line, "let "))
                    line["let ".len..]
                else if (std.mem.startsWith(u8, line, "var "))
                    line["var ".len..]
                else
                    null;
                if (after_decl) |r| {
                    if (std.mem.findScalar(u8, r, '=')) |eq_idx| {
                        const before_eq = r[0..eq_idx];
                        const lhs_raw = if (std.mem.findScalar(u8, before_eq, ':')) |ci|
                            before_eq[0..ci]
                        else
                            before_eq;
                        const lhs = trimAscii(lhs_raw);
                        if (lhs.len > 0) {
                            var ok = true;
                            for (lhs) |b| {
                                if (!isIdentCont(b)) {
                                    ok = false;
                                    break;
                                }
                            }
                            if (ok) try funcs.put(lhs, {});
                        }
                    }
                }
            }
        }
    }
}

pub fn analyze(
    alloc: std.mem.Allocator,
    comp: ast.Component,
    cfg: *const cfg_types.AppConfig,
) SemanticError!SemanticModel {
    var empty_imports = StringSet.init(alloc);
    return analyzeWithImports(alloc, comp, cfg, &empty_imports);
}

pub fn analyzeWithImports(
    alloc: std.mem.Allocator,
    comp: ast.Component,
    cfg: *const cfg_types.AppConfig,
    imported_components: *const StringSet,
) SemanticError!SemanticModel {
    for (comp.scripts) |script| {
        switch (cfg.app.mode) {
            .python => {
                if (script.lang != .python and script.lang != .js) {
                    return SemanticError.RustBlockNotAllowedInPythonMode;
                }
            },
            .rust => {
                if (script.lang != .rust and script.lang != .js) {
                    return SemanticError.PythonBlockNotAllowedInRustMode;
                }
            },
            .hybrid => {},
        }
    }

    var state_map = std.StringHashMap(ast.StateVar).init(alloc);
    for (comp.states) |state| {
        if (state_map.contains(state.name)) {
            return SemanticError.DuplicateStateVariable;
        }
        const valid_type = valid_state_types.has(state.type_name) or std.mem.startsWith(u8, state.type_name, "[]");
        if (!valid_type) return SemanticError.UnsupportedStateType;
        try state_map.put(state.name, state);
    }

    for (comp.props) |prop| {
        if (!state_map.contains(prop.name)) {
            try state_map.put(prop.name, .{
                .name = prop.name,
                .type_name = "any",
                .initial_value = prop.default_value orelse "undefined",
                .line = prop.line,
            });
        }
    }

    var func_set = StringSet.init(alloc);
    for (comp.scripts) |*script| {
        try extractScriptFunctions(alloc, script, &func_set);
    }

    var known_imports = StringSet.init(alloc);
    var imp_it = imported_components.keyIterator();
    while (imp_it.next()) |k| {
        try known_imports.put(k.*, {});
    }
    for (comp.imports) |imp| {
        try known_imports.put(imp.name, {});
    }

    var scope_vars = StringSet.init(alloc);
    for (comp.derived) |der| {
        try validateExprIdentifiers(alloc, der.expression, &state_map, &func_set, &scope_vars, true);
        if (!state_map.contains(der.name)) {
            try state_map.put(der.name, .{
                .name = der.name,
                .type_name = "any",
                .initial_value = "null",
                .line = der.line,
            });
        }
    }

    for (comp.effects) |eff| {
        try validateExprIdentifiers(alloc, eff.code, &state_map, &func_set, &scope_vars, true);
    }

    try validateNodes(alloc, comp.root_nodes, &state_map, &func_set, &known_imports, &scope_vars);

    return .{
        .component = comp,
        .state_names = state_map,
        .func_names = func_set,
    };
}

fn validateNodes(
    alloc: std.mem.Allocator,
    nodes: []const ast.Node,
    states: *const std.StringHashMap(ast.StateVar),
    funcs: *const StringSet,
    imports: *const StringSet,
    scope_vars: *StringSet,
) SemanticError!void {
    for (nodes) |node| {
        const is_component_tag = node.node_type == .element and
            node.tag.len > 0 and std.ascii.isUpper(node.tag[0]);
        if (is_component_tag and !imports.contains(node.tag) and !std.mem.eql(u8, node.tag, "Router") and !std.mem.eql(u8, node.tag, "Route") and !std.mem.eql(u8, node.tag, "Link")) {
            return SemanticError.UnknownComponent;
        }

        for (node.attributes) |attr| {
            if (attr.value.len >= 2 and attr.value[0] == '{' and attr.value[attr.value.len - 1] == '}') {
                const expr = attr.value[1 .. attr.value.len - 1];
                try validateExprIdentifiers(alloc, expr, states, funcs, scope_vars, false);
            }
        }

        if ((node.node_type == .dynamic_text or node.node_type == .raw_html) and
            trimAscii(node.content).len > 0)
        {
            try validateExprIdentifiers(alloc, node.content, states, funcs, scope_vars, false);
        }

        for (node.bindings) |binding| {
            if (!states.contains(binding.variable) and !scope_vars.contains(binding.variable)) {
                return SemanticError.UnknownStateInBinding;
            }
        }

        for (node.actions) |act| {
            if (!funcs.contains(act.name) and !states.contains(act.name) and !isBuiltin(act.name)) {
                return SemanticError.UnknownStateInEvent;
            }
            if (act.param) |param| {
                try validateExprIdentifiers(alloc, param, states, funcs, scope_vars, false);
            }
        }

        for (node.transitions) |tr| {
            if (!builtin_transitions.has(tr.kind) and !funcs.contains(tr.kind)) {
                return SemanticError.UnknownStateInEvent;
            }
            if (tr.params) |params| {
                try validateExprIdentifiers(alloc, params, states, funcs, scope_vars, false);
            }
        }

        for (node.events) |event| {
            try validateExprIdentifiers(alloc, event.expression, states, funcs, scope_vars, true);
        }

        if (node.condition) |cond| {
            try validateExprIdentifiers(alloc, cond, states, funcs, scope_vars, false);
        }

        if (node.node_type == .await_block) {
            if (node.await_expr) |aexpr| {
                try validateExprIdentifiers(alloc, aexpr, states, funcs, scope_vars, false);
            }
            try validateNodes(alloc, node.children, states, funcs, imports, scope_vars);

            var pushed_then: ?struct { name: []const u8, was_present: bool } = null;
            if (node.then_binding) |tb| {
                const was_present = scope_vars.contains(tb);
                try scope_vars.put(tb, {});
                pushed_then = .{ .name = tb, .was_present = was_present };
            }
            try validateNodes(alloc, node.consequent, states, funcs, imports, scope_vars);
            if (pushed_then) |pt| {
                if (!pt.was_present) _ = scope_vars.remove(pt.name);
            }

            var pushed_catch: ?struct { name: []const u8, was_present: bool } = null;
            if (node.catch_binding) |cb| {
                const was_present = scope_vars.contains(cb);
                try scope_vars.put(cb, {});
                pushed_catch = .{ .name = cb, .was_present = was_present };
            }
            try validateNodes(alloc, node.alternate, states, funcs, imports, scope_vars);
            if (pushed_catch) |pc| {
                if (!pc.was_present) _ = scope_vars.remove(pc.name);
            }
            continue;
        }

        var pushed_item: ?struct { name: []const u8, was_present: bool } = null;
        var pushed_idx: ?struct { name: []const u8, was_present: bool } = null;
        if (node.collection) |col| {
            if (!states.contains(col) and !scope_vars.contains(col)) {
                return SemanticError.UnknownCollectionInEach;
            }
            if (node.item_name) |item| {
                const wp = scope_vars.contains(item);
                try scope_vars.put(item, {});
                pushed_item = .{ .name = item, .was_present = wp };
            }
            if (node.index_name) |idx_name| {
                const wp = scope_vars.contains(idx_name);
                try scope_vars.put(idx_name, {});
                pushed_idx = .{ .name = idx_name, .was_present = wp };
            }
            if (node.key_name) |key| try validateExprIdentifiers(alloc, key, states, funcs, scope_vars, false);
        }

        try validateNodes(alloc, node.children, states, funcs, imports, scope_vars);
        try validateNodes(alloc, node.consequent, states, funcs, imports, scope_vars);
        try validateNodes(alloc, node.alternate, states, funcs, imports, scope_vars);

        if (pushed_idx) |pi| {
            if (!pi.was_present) _ = scope_vars.remove(pi.name);
        }
        if (pushed_item) |pt| {
            if (!pt.was_present) _ = scope_vars.remove(pt.name);
        }
    }
}

fn validateExprIdentifiers(
    alloc: std.mem.Allocator,
    expr: []const u8,
    states: *const std.StringHashMap(ast.StateVar),
    funcs: *const StringSet,
    scope_vars: *const StringSet,
    is_event: bool,
) SemanticError!void {
    var i: usize = 0;
    var local_vars = StringSet.init(alloc);
    var prev_ident: ?[]const u8 = null;

    while (i < expr.len) {
        const c = expr[i];
        if (c == '"' or c == '\'') {
            const quote = c;
            i += 1;
            while (i < expr.len and expr[i] != quote) {
                if (expr[i] == '\\' and i + 1 < expr.len) i += 1;
                i += 1;
            }
            if (i < expr.len) i += 1;
            continue;
        }

        if (c == '`') {
            i += 1;
            while (i < expr.len) {
                const sc = expr[i];
                if (sc == '\\' and i + 1 < expr.len) {
                    i += 2;
                    continue;
                }
                if (sc == '$' and i + 1 < expr.len and expr[i + 1] == '{') {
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
                    var combined = StringSet.init(alloc);
                    var sv_it = scope_vars.keyIterator();
                    while (sv_it.next()) |k| try combined.put(k.*, {});
                    var lv_it = local_vars.keyIterator();
                    while (lv_it.next()) |k| try combined.put(k.*, {});
                    try validateExprIdentifiers(alloc, expr[inner_start..inner_end], states, funcs, &combined, is_event);
                    continue;
                }
                i += 1;
                if (sc == '`') break;
            }
            continue;
        }

        if (c == '(') {
            var p = i + 1;
            var depth: usize = 1;
            while (p < expr.len and depth > 0) : (p += 1) {
                if (expr[p] == '(') depth += 1 else if (expr[p] == ')') depth -= 1;
            }
            if (depth == 0) {
                var after = p;
                while (after < expr.len and isWs(expr[after])) after += 1;
                if (after + 1 < expr.len and expr[after] == '=' and expr[after + 1] == '>') {
                    const inner = expr[i + 1 .. p - 1];
                    var pit = std.mem.splitScalar(u8, inner, ',');
                    while (pit.next()) |param| {
                        const eq_idx = std.mem.findScalar(u8, param, '=') orelse param.len;
                        const name = trimAscii(param[0..eq_idx]);
                        if (name.len > 0) {
                            var ok = true;
                            for (name) |b| {
                                if (!isIdentCont(b)) {
                                    ok = false;
                                    break;
                                }
                            }
                            if (ok) try local_vars.put(name, {});
                        }
                    }
                }
            }
            prev_ident = null;
            i += 1;
            continue;
        }

        if (isIdentStart(c)) {
            const start = i;
            while (i < expr.len and isIdentCont(expr[i])) i += 1;
            const ident = expr[start..i];
            const is_prop_access = start > 0 and expr[start - 1] == '.';

            if (prev_ident) |p| {
                if (std.mem.eql(u8, p, "const") or std.mem.eql(u8, p, "let") or std.mem.eql(u8, p, "var")) {
                    try local_vars.put(ident, {});
                }
            }

            var peek_idx = i;
            while (peek_idx < expr.len and isWs(expr[peek_idx])) peek_idx += 1;
            if (peek_idx + 1 < expr.len and expr[peek_idx] == '=' and expr[peek_idx + 1] == '>') {
                try local_vars.put(ident, {});
            }

            var prev_sig: ?u8 = null;
            var bi = start;
            while (bi > 0) {
                bi -= 1;
                if (!isWs(expr[bi])) {
                    prev_sig = expr[bi];
                    break;
                }
            }
            const is_object_key = peek_idx < expr.len and expr[peek_idx] == ':' and
                (prev_sig == '{' or prev_sig == ',');

            if (!is_prop_access and
                !is_object_key and
                !isBuiltin(ident) and
                !local_vars.contains(ident) and
                !states.contains(ident) and
                !funcs.contains(ident) and
                !scope_vars.contains(ident))
            {
                var all_digits = true;
                for (ident) |b| {
                    if (!std.ascii.isDigit(b)) {
                        all_digits = false;
                        break;
                    }
                }
                if (!all_digits) {
                    return if (is_event)
                        SemanticError.UnknownStateInEvent
                    else
                        SemanticError.UnknownStateInExpression;
                }
            }
            prev_ident = ident;
        } else {
            if (!isWs(c)) {
                if (c == ';' or c == '{' or c == '}' or c == '(' or c == ')' or c == ',') {
                    prev_ident = null;
                }
            }
            i += 1;
        }
    }
}

test "analyze valid and invalid expressions" {
    const parser = @import("../source/parser.zig");
    const toml = @import("../config/toml_parser.zig");

    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    const cfg = try toml.parseAppToml(alloc, "[app]\nmode = \"python\"\n");
    const comp = try parser.parseComponent(alloc,
        \\<script lang="python">
        \\count = 0
        \\def greet(n): return n
        \\</script>
        \\<button on:click={count += 1}>{greet(count)}</button>
    );
    const model = try analyze(alloc, comp, &cfg);
    try std.testing.expect(model.state_names.contains("count"));
    try std.testing.expect(model.func_names.contains("greet_stream"));

    const bad_comp = try parser.parseComponent(alloc, "<p>{missing}</p>");
    try std.testing.expectError(SemanticError.UnknownStateInExpression, analyze(alloc, bad_comp, &cfg));
}
