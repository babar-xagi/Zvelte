const std = @import("std");
const Io = std.Io;
const ast = @import("../source/ast.zig");
const toml = @import("../config/toml_parser.zig");
const cfg_types = @import("../config/types.zig");
const analyzer = @import("../semantic/analyzer.zig");
const components = @import("components.zig");
const js_codegen = @import("js_codegen.zig");
const native_mod = @import("native_compiler.zig");
const wasm_mod = @import("wasm_compiler.zig");

pub const BuildResult = struct {
    output_dir: []const u8,
    js_filename: []const u8,
    html_bytes: usize,
    js_bytes: usize,
    source_map_bytes: usize,
    worker_bytes: usize,
    native_bytes: usize,
    wasm_bytes: usize,
    tailwind_utilities: usize,
    unocss_rules: usize,
    component_count: usize,
    watch_paths: []const []const u8,
};

pub fn generatePythonWorker(alloc: std.mem.Allocator, user_code: []const u8, ctypes_code: []const u8) ![]const u8 {
    return try std.fmt.allocPrint(alloc,
        \\#!/usr/bin/env python3
        \\import sys
        \\import json
        \\import traceback
        \\import asyncio
        \\import inspect
        \\
        \\{s}
        \\
        \\# === Zvelte User Python Server Logic ===
        \\{s}
        \\# =======================================
        \\
        \\def _invoke_callable(func, params):
        \\    if isinstance(params, list):
        \\        return func(*params)
        \\    elif isinstance(params, dict):
        \\        return func(**params)
        \\    return func(params)
        \\
        \\def handle_rpc(payload):
        \\    method = payload.get("method")
        \\    params = payload.get("params", [])
        \\    if not method:
        \\        return {{"error": "Missing 'method' in RPC request"}}
        \\    func = globals().get(method)
        \\    if not func or not callable(func):
        \\        return {{"error": f"Function '{{method}}' not found on Python server"}}
        \\    try:
        \\        res = _invoke_callable(func, params)
        \\        if inspect.isgenerator(res):
        \\            res = list(res)
        \\        elif inspect.isasyncgen(res):
        \\            async def _collect():
        \\                items = []
        \\                async for item in res:
        \\                    items.append(item)
        \\                return items
        \\            res = asyncio.run(_collect())
        \\        elif inspect.iscoroutine(res):
        \\            res = asyncio.run(res)
        \\        return {{"result": res}}
        \\    except Exception as e:
        \\        return {{"error": str(e), "traceback": traceback.format_exc()}}
        \\
        \\def _emit_line(obj):
        \\    sys.stdout.write(json.dumps(obj) + "\n")
        \\    sys.stdout.flush()
        \\
        \\def handle_rpc_stream(payload):
        \\    method = payload.get("method")
        \\    params = payload.get("params", [])
        \\    req_id = payload.get("id")
        \\    if not method:
        \\        err = {{"error": "Missing 'method' in RPC stream request"}}
        \\        if req_id is not None:
        \\            err["id"] = req_id
        \\        _emit_line(err)
        \\        return
        \\    func = globals().get(method)
        \\    if not func or not callable(func):
        \\        err = {{"error": f"Function '{{method}}' not found on Python server"}}
        \\        if req_id is not None:
        \\            err["id"] = req_id
        \\        _emit_line(err)
        \\        return
        \\    try:
        \\        res = _invoke_callable(func, params)
        \\        if inspect.isgenerator(res):
        \\            for chunk in res:
        \\                msg = {{"chunk": chunk}}
        \\                if req_id is not None:
        \\                    msg["id"] = req_id
        \\                _emit_line(msg)
        \\        elif inspect.isasyncgen(res):
        \\            async def _drain():
        \\                async for chunk in res:
        \\                    msg = {{"chunk": chunk}}
        \\                    if req_id is not None:
        \\                        msg["id"] = req_id
        \\                    _emit_line(msg)
        \\            asyncio.run(_drain())
        \\        elif inspect.iscoroutine(res):
        \\            val = asyncio.run(res)
        \\            msg = {{"chunk": val}}
        \\            if req_id is not None:
        \\                msg["id"] = req_id
        \\            _emit_line(msg)
        \\        else:
        \\            msg = {{"chunk": res}}
        \\            if req_id is not None:
        \\                msg["id"] = req_id
        \\            _emit_line(msg)
        \\        done = {{"done": True}}
        \\        if req_id is not None:
        \\            done["id"] = req_id
        \\        _emit_line(done)
        \\    except Exception as e:
        \\        err = {{"error": str(e), "traceback": traceback.format_exc()}}
        \\        if req_id is not None:
        \\            err["id"] = req_id
        \\        _emit_line(err)
        \\
        \\def main():
        \\    try:
        \\        while True:
        \\            line = sys.stdin.readline()
        \\            if not line:
        \\                break
        \\            line = line.strip()
        \\            if not line:
        \\                continue
        \\            try:
        \\                req = json.loads(line)
        \\                if req.get("stream"):
        \\                    handle_rpc_stream(req)
        \\                else:
        \\                    res = handle_rpc(req)
        \\                    if "id" in req:
        \\                        res["id"] = req["id"]
        \\                    _emit_line(res)
        \\            except Exception as err:
        \\                _emit_line({{"error": str(err)}})
        \\    except KeyboardInterrupt:
        \\        sys.exit(0)
        \\
        \\if __name__ == "__main__":
        \\    main()
        \\
    , .{ ctypes_code, user_code });
}

fn fnv1a8Hex(alloc: std.mem.Allocator, data: []const u8) ![]const u8 {
    var hash: u32 = 0x811c9dc5;
    for (data) |b| {
        hash ^= b;
        hash *%= 0x01000193;
    }
    return try std.fmt.allocPrint(alloc, "{x:0>8}", .{hash});
}

fn replaceFirst(alloc: std.mem.Allocator, haystack: []const u8, needle: []const u8, replacement: []const u8) ![]const u8 {
    const idx = std.mem.find(u8, haystack, needle) orelse return haystack;
    var out: std.ArrayList(u8) = .empty;
    try out.appendSlice(alloc, haystack[0..idx]);
    try out.appendSlice(alloc, replacement);
    try out.appendSlice(alloc, haystack[idx + needle.len ..]);
    return out.items;
}

pub fn buildProject(
    alloc: std.mem.Allocator,
    io: Io,
    project_dir_path: []const u8,
    output_dir_name: []const u8,
) !BuildResult {
    const cwd = Io.Dir.cwd();
    const toml_path = try Io.Dir.path.join(alloc, &.{ project_dir_path, "app.toml" });
    const toml_content = try cwd.readFileAlloc(io, toml_path, alloc, .unlimited);
    const config = try toml.parseAppToml(alloc, toml_content);

    const graph = try components.loadComponentGraph(alloc, io, project_dir_path, config.project.entry);
    const watch_paths = try graph.watchPaths(alloc);

    for (graph.components) |loaded| {
        var import_set = analyzer.StringSet.init(alloc);
        var it = loaded.child_imports.keyIterator();
        while (it.next()) |k| try import_set.put(k.*, {});
        _ = try analyzer.analyzeWithImports(alloc, loaded.component, &config, &import_set);
    }

    const out_dir_path = try Io.Dir.path.join(alloc, &.{ project_dir_path, output_dir_name });
    try cwd.createDirPath(io, out_dir_path);

    var wasm_parts: std.ArrayList([]const u8) = .empty;
    for (graph.components) |loaded| {
        for (loaded.component.scripts) |sc| {
            if (sc.lang == .rust and
                (sc.context == .wasm or (config.app.renderer == .wasm and sc.context == .native)))
            {
                try wasm_parts.append(alloc, sc.code);
            }
        }
    }

    var wasm_bytes: usize = 0;
    var wasm_bridge_js: []const u8 = "";
    const wasm_path = try Io.Dir.path.join(alloc, &.{ out_dir_path, "app.wasm" });
    if (wasm_parts.items.len > 0) {
        const merged_wasm = try std.mem.join(alloc, "\n\n", wasm_parts.items);
        const wasm_out = try wasm_mod.compileWasmModule(alloc, io, merged_wasm, out_dir_path);
        wasm_bytes = wasm_out.wasm_bytes.len;
        try cwd.writeFile(io, .{ .sub_path = wasm_path, .data = wasm_out.wasm_bytes });
        wasm_bridge_js = try wasm_mod.generateWasmJsBridge(alloc, wasm_out.exported_functions, wasm_out.wasm_bytes, "app.wasm");
    } else {
        cwd.deleteFile(io, wasm_path) catch {};
    }

    const styles = try components.compileGraphStyles(alloc, io, &graph, &config.tailwind, &config.unocss, project_dir_path);
    const codegen_out = try js_codegen.JsCodegen.generateGraphBundleWithWasm(
        alloc,
        config.project.name,
        &graph,
        &styles,
        &config.unocss,
        config.build.minify,
        config.build.source_maps,
        wasm_bridge_js,
    );

    var final_html = codegen_out.html;
    var final_js = codegen_out.js;
    var js_name: []const u8 = "app.js";
    var map_name: []const u8 = "app.js.map";

    if (config.build.asset_hashing) {
        const hash = try fnv1a8Hex(alloc, codegen_out.js);
        js_name = try std.fmt.allocPrint(alloc, "app.{s}.js", .{hash});
        map_name = try std.fmt.allocPrint(alloc, "app.{s}.js.map", .{hash});
        final_html = try replaceFirst(
            alloc,
            codegen_out.html,
            "<script src=\"app.js\"></script>",
            try std.fmt.allocPrint(alloc, "<script src=\"{s}\"></script>", .{js_name}),
        );
        final_js = try replaceFirst(
            alloc,
            codegen_out.js,
            "//# sourceMappingURL=app.js.map",
            try std.fmt.allocPrint(alloc, "//# sourceMappingURL={s}", .{map_name}),
        );
    }

    if (cwd.openDir(io, out_dir_path, .{ .iterate = true })) |dir_val| {
        var dir = dir_val;
        defer dir.close(io);
        var it = dir.iterate();
        while (it.next(io) catch null) |ent| {
            if (std.mem.startsWith(u8, ent.name, "app.") and
                (std.mem.endsWith(u8, ent.name, ".js") or std.mem.endsWith(u8, ent.name, ".js.map")) and
                !std.mem.eql(u8, ent.name, js_name) and
                !std.mem.eql(u8, ent.name, map_name))
            {
                dir.deleteFile(io, ent.name) catch {};
            }
        }
    } else |_| {}

    const html_path = try Io.Dir.path.join(alloc, &.{ out_dir_path, "index.html" });
    try cwd.writeFile(io, .{ .sub_path = html_path, .data = final_html });

    const js_path = try Io.Dir.path.join(alloc, &.{ out_dir_path, js_name });
    try cwd.writeFile(io, .{ .sub_path = js_path, .data = final_js });

    var source_map_bytes: usize = 0;
    const map_path = try Io.Dir.path.join(alloc, &.{ out_dir_path, map_name });
    if (codegen_out.source_map) |map_json| {
        try cwd.writeFile(io, .{ .sub_path = map_path, .data = map_json });
        source_map_bytes = map_json.len;
    } else {
        cwd.deleteFile(io, map_path) catch {};
    }

    var native_parts: std.ArrayList([]const u8) = .empty;
    var py_parts: std.ArrayList([]const u8) = .empty;
    for (graph.components) |loaded| {
        for (loaded.component.scripts) |sc| {
            if (sc.lang == .rust and sc.context == .native and config.app.renderer != .wasm) {
                try native_parts.append(alloc, sc.code);
            } else if (sc.lang == .python and sc.context == .server) {
                try py_parts.append(alloc, sc.code);
            }
        }
    }

    var native_bytes: usize = 0;
    var ctypes_code: []const u8 = "";
    const has_native = native_parts.items.len > 0;
    if (has_native) {
        const merged_rust = try std.mem.join(alloc, "\n\n", native_parts.items);
        if (native_mod.compileNativeLibrary(alloc, io, out_dir_path, merged_rust)) |bytes| {
            native_bytes = bytes;
        } else |err| {
            std.debug.print("  ! Warning: could not run 'rustc' ({s})\n", .{@errorName(err)});
        }
        const native_funcs = try native_mod.parseExportedFunctions(alloc, merged_rust);
        ctypes_code = try native_mod.generateCtypesBindings(alloc, native_funcs);
    }

    var worker_bytes: usize = 0;
    if (py_parts.items.len > 0 or has_native) {
        const merged_py = try std.mem.join(alloc, "\n\n", py_parts.items);
        const worker_code = try generatePythonWorker(alloc, merged_py, ctypes_code);
        const worker_path = try Io.Dir.path.join(alloc, &.{ out_dir_path, "worker.py" });
        try cwd.writeFile(io, .{ .sub_path = worker_path, .data = worker_code });
        worker_bytes = worker_code.len;
    }

    return .{
        .output_dir = output_dir_name,
        .js_filename = js_name,
        .html_bytes = final_html.len,
        .js_bytes = final_js.len,
        .source_map_bytes = source_map_bytes,
        .worker_bytes = worker_bytes,
        .native_bytes = native_bytes,
        .wasm_bytes = wasm_bytes,
        .tailwind_utilities = styles.tailwind_utilities,
        .unocss_rules = styles.unocss_rules,
        .component_count = graph.components.len,
        .watch_paths = watch_paths,
    };
}
