const hot = @import("incremental.zig");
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
    uses_routing: bool,
    ssr_pages: usize,
    watch_paths: []const []const u8,
};

pub fn generatePythonWorker(alloc: std.mem.Allocator, user_code: []const u8, ctypes_code: []const u8) ![]const u8 {
    return std.mem.concat(alloc, u8, &.{
        @embedFile("worker_header.py"), ctypes_code, "\n\n# === Zvelte User Python Server Logic ===\n", user_code, @embedFile("worker_loop.py"),
    });
}

fn fnv1a8Hex(alloc: std.mem.Allocator, data: []const u8) ![]const u8 {
    var hash: u32 = 0x811c9dc5;
    for (data) |b| {
        hash ^= b;
        hash *%= 0x01000193;
    }
    return try std.fmt.allocPrint(alloc, "{x:0>8}", .{hash});
}

fn replaceLast(alloc: std.mem.Allocator, haystack: []const u8, needle: []const u8, replacement: []const u8) ![]const u8 {
    const idx = std.mem.findLast(u8, haystack, needle) orelse return haystack;
    return std.mem.concat(alloc, u8, &.{ haystack[0..idx], replacement, haystack[idx + needle.len ..] });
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

    return buildConfigured(alloc, io, project_dir_path, output_dir_name, &config);
}

pub fn buildConfigured(alloc: std.mem.Allocator, io: Io, project_dir_path: []const u8, output_dir_name: []const u8, config: *const cfg_types.AppConfig) !BuildResult {
    return buildCached(alloc, io, project_dir_path, output_dir_name, config, null, 0);
}
pub fn buildCached(alloc: std.mem.Allocator, io: Io, project_dir_path: []const u8, output_dir_name: []const u8, config: *const cfg_types.AppConfig, cache: ?*hot.Cache, version: u64) !BuildResult {
    const cwd = Io.Dir.cwd();
    const manifest = try Io.Dir.path.join(alloc, &.{ project_dir_path, output_dir_name, ".zvelte-build" });
    var graph = try components.loadCached(alloc, io, project_dir_path, config.project.entry, if (cache) |c| &c.parsed else null);
    const watch_paths = try graph.watchPaths(alloc);

    for (graph.components) |loaded| {
        var import_set = analyzer.StringSet.init(alloc);
        var it = loaded.child_imports.keyIterator();
        while (it.next()) |k| try import_set.put(k.*, {});
        _ = try analyzer.analyzeWithImports(alloc, loaded.component, config, &import_set);
    }

    const out_dir_path = try Io.Dir.path.join(alloc, &.{ project_dir_path, output_dir_name });
    try cwd.createDirPath(io, out_dir_path);

    var pending = hot.Snapshot.init(if (cache) |c| c.parsed.entries.allocator else alloc);
    errdefer pending.arena.deinit();
    if (cache) |c| {
        try pending.prepare(&graph, config);
        if (pending.active and c.live.active and !config.build.source_maps and !std.mem.eql(u8, config.tailwind.mode, "cli") and !std.mem.eql(u8, config.unocss.mode, "cli") and std.mem.eql(u8, pending.config, c.live.config) and std.mem.eql(u8, pending.signature, c.live.signature)) {
            if (c.live.result) |prev| reuse: {
                for ([_][]const u8{ "index.html", prev.js_filename, ".zvelte-build" }) |file| {
                    cwd.access(io, try Io.Dir.path.join(alloc, &.{ out_dir_path, file }), .{}) catch break :reuse;
                }
                try c.commit(pending, prev, c.live.js, null, version);
                var restored = c.live.result.?;
                restored.watch_paths = watch_paths;
                return restored;
            }
        }
        c.live.result = null;
    }
    cwd.deleteFile(io, manifest) catch |err| if (err != error.FileNotFound) return err;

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
    const ssr = @import("ssr.zig");
    const groups = config.unocss.enabled and config.unocss.variant_group;
    const pre = config.build.ssr or config.routing.prerender.len > 0;
    var pages: usize = @intFromBool(pre);
    const routing = config.routing.enabled and (config.routing.prerender.len > 0 or config.routing.base.len > 0 or std.mem.eql(u8, config.routing.mode, "hash") or usesRouter(&graph));
    const codegen_out = try js_codegen.JsCodegen.generateGraphBundleWithWasm(
        alloc,
        config.project.name,
        &graph,
        &styles,
        &config.unocss,
        config.build.minify,
        config.build.source_maps,
        wasm_bridge_js,
        if (routing) config.routing else null,
        if (pre) try ssr.render(alloc, &graph, "/", groups) else null,
    );

    var final_html = codegen_out.html;
    var final_js = codegen_out.js;
    var js_name: []const u8 = "app.js";
    var map_name: []const u8 = "app.js.map";

    if (config.build.asset_hashing) {
        const hash = try fnv1a8Hex(alloc, codegen_out.js);
        js_name = try std.fmt.allocPrint(alloc, "app.{s}.js", .{hash});
        map_name = try std.fmt.allocPrint(alloc, "app.{s}.js.map", .{hash});
        if (config.build.source_maps) final_js = try replaceLast(
            alloc,
            codegen_out.js,
            "//# sourceMappingURL=app.js.map",
            try std.fmt.allocPrint(alloc, "//# sourceMappingURL={s}", .{map_name}),
        );
    }

    // History fallback pages can be served at any depth.
    if (config.build.asset_hashing or routing) {
        final_html = try replaceLast(alloc, codegen_out.html, "<script src=\"app.js\"></script>", try std.fmt.allocPrint(alloc, "<script src=\"{s}{s}\"></script>", .{ if (routing) "/" else "", js_name }));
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

    if (config.routing.prerender.len > 0) {
        const gen = js_codegen.JsCodegen.init(alloc, &graph.components[0].component, config.project.name);
        const url = try std.mem.concat(alloc, u8, &.{ "/", js_name });
        var arena = std.heap.ArenaAllocator.init(alloc);
        defer arena.deinit();
        for (config.routing.prerender) |path| {
            const rel = std.mem.trim(u8, path, "/");
            if (rel.len == 0 or std.mem.find(u8, rel, "..") != null or std.mem.findAny(u8, rel, "\\:") != null) continue;
            _ = arena.reset(.retain_capacity);
            const a = arena.allocator();
            const body = try ssr.render(a, &graph, path, groups);
            var page_gen = gen;
            page_gen.alloc = a;
            const page = try page_gen.generatePage(body, url, styles.base_css, styles.processed_custom_style, styles.utilities_css);
            const dir = try Io.Dir.path.join(a, &.{ out_dir_path, rel });
            try cwd.createDirPath(io, dir);
            try cwd.writeFile(io, .{ .sub_path = try Io.Dir.path.join(a, &.{ dir, "index.html" }), .data = if (config.build.minify) try @import("minify.zig").html(a, page) else page });
            pages += 1;
        }
    }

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

    const metadata = try std.fmt.allocPrint(alloc, "zvelte-v1\n{s}\n{}\n{}\n{}\n{}\n", .{ js_name, worker_bytes > 0, wasm_bytes > 0, routing, !has_native or native_bytes > 0 });
    try cwd.writeFile(io, .{ .sub_path = manifest, .data = metadata });
    const result = BuildResult{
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
        .ssr_pages = pages,
        .uses_routing = routing,
        .watch_paths = watch_paths,
    };
    if (cache) |c| try c.commit(pending, result, final_js, final_html, version);
    return result;
}

fn usesRouter(graph: *const components.ResolvedComponentGraph) bool {
    for (graph.components) |c| {
        inline for (.{ "<Router", "<Route", "<Link", "$params", "$route", "navigate(" }) |k| if (std.mem.find(u8, c.source_text, k) != null) return true;
    }
    return false;
}
