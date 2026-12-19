const std = @import("std");
const Io = std.Io;
const Dir = std.Io.Dir;
const builtin = @import("builtin");

const scaffold = @import("scaffold.zig");
const toml = @import("../config/toml_parser.zig");
const analyzer = @import("../semantic/analyzer.zig");
const components = @import("../compiler/components.zig");
const codegen = @import("../compiler/codegen.zig");
const devserver = @import("../devserver/server.zig");

pub const version = "0.4.0";

fn writeStdout(io: Io, msg: []const u8) void {
    Io.File.stdout().writeStreamingAll(io, msg) catch {};
}

fn writeStderr(io: Io, msg: []const u8) void {
    Io.File.stderr().writeStreamingAll(io, msg) catch {};
}

pub fn printHelp(io: Io) void {
    writeStdout(io,
        \\Zvelte Compiler v0.4.0 (Zig Core)
        \\A high-performance, multi-language reactive web framework supporting Python server blocks
        \\and Rust native C-ABI / wasm32 modules with fine-grained DOM reactivity.
        \\
        \\USAGE:
        \\  zvelte <command> [options]
        \\  zvelte-zig <command> [options]
        \\
        \\COMMANDS:
        \\  new <name>       Create a new project with strict two-file layout (app.toml + app.zvelte)
        \\  check [dir]      Type-check and validate component markup, state, and scripts
        \\  build [dir]      Compile project to optimized production artifacts in dist/
        \\  start [dir]      Serve an existing production build (start --help)
        \\  dev [dir]        Start local development server with automatic port probing & Python RPC
        \\  clean [dir]      Remove build outputs and caches while strictly preserving user sources
        \\  version, -v      Print version information
        \\  help, -h         Print this help message
        \\
    );
}

pub fn run(gpa: std.mem.Allocator, arena: std.mem.Allocator, io: Io, args: []const []const u8) !void {
    if (args.len < 2) {
        printHelp(io);
        return;
    }

    const command = args[1];
    if (std.mem.eql(u8, command, "start")) {
        if (builtin.os.tag != .linux) return error.LinuxRequired;
        return @import("../server/main.zig").run(arena, io, args[2..]);
    }

    if (std.mem.eql(u8, command, "--version") or std.mem.eql(u8, command, "-v") or std.mem.eql(u8, command, "version")) {
        writeStdout(io, try std.fmt.allocPrint(arena, "zvelte version {s}\n", .{version}));
        return;
    }

    if (std.mem.eql(u8, command, "--help") or std.mem.eql(u8, command, "-h") or std.mem.eql(u8, command, "help")) {
        printHelp(io);
        return;
    }

    if (std.mem.eql(u8, command, "new")) {
        if (args.len < 3) {
            writeStderr(io, "\x1b[31mError:\x1b[0m 'zvelte new' requires a project name.\nUsage: zvelte new <project-name>\n");
            return error.InvalidArguments;
        }
        const proj_name = args[2];
        try scaffold.createProject(arena, io, proj_name);
        writeStdout(io, try std.fmt.allocPrint(arena,
            \\✔ Created Zvelte project {s}
            \\  ├── app.toml
            \\  └── app.zvelte
            \\
            \\Next steps:
            \\  cd {s}
            \\  zvelte dev
            \\
            \\
        , .{ proj_name, proj_name }));
        return;
    }

    if (std.mem.eql(u8, command, "check")) {
        const proj_dir = if (args.len >= 3) args[2] else ".";
        const cwd = Dir.cwd();
        const toml_path = try Dir.path.join(arena, &.{ proj_dir, "app.toml" });
        const toml_source = cwd.readFileAlloc(io, toml_path, arena, .unlimited) catch |err| {
            writeStderr(io, try std.fmt.allocPrint(arena, "\x1b[31mError:\x1b[0m failed to read app.toml: {s}\n", .{@errorName(err)}));
            return err;
        };
        const cfg = toml.parseAppToml(arena, toml_source) catch |err| {
            writeStderr(io, try std.fmt.allocPrint(arena, "\x1b[31mError:\x1b[0m invalid configuration in app.toml: {s}\n", .{@errorName(err)}));
            return err;
        };

        const graph = try components.loadComponentGraph(arena, io, proj_dir, cfg.project.entry);
        for (graph.components) |loaded| {
            var import_set = analyzer.StringSet.init(arena);
            var it = loaded.child_imports.keyIterator();
            while (it.next()) |k| try import_set.put(k.*, {});
            _ = try analyzer.analyzeWithImports(arena, loaded.component, &cfg, &import_set);
        }

        const root = &graph.components[0].component;
        writeStdout(io, try std.fmt.allocPrint(
            arena,
            "\x1b[32m✔\x1b[0m Check passed: '{s}' (mode: {s}, renderer: {s}, {d} state vars, {d} scripts, {d} components)\n",
            .{
                cfg.project.name,
                cfg.app.mode.asStr(),
                cfg.app.renderer.asStr(),
                root.states.len,
                root.scripts.len,
                graph.components.len,
            },
        ));
        return;
    }

    if (std.mem.eql(u8, command, "build")) {
        const proj_dir = if (args.len >= 3) args[2] else ".";
        const cwd = Dir.cwd();
        const toml_path = try Dir.path.join(arena, &.{ proj_dir, "app.toml" });
        const toml_source = try cwd.readFileAlloc(io, toml_path, arena, .unlimited);
        const cfg = try toml.parseAppToml(arena, toml_source);
        const out_dir = if (cfg.build.output.len == 0) "dist" else cfg.build.output;

        writeStdout(io, "Building project for production via Zig engine...\n");
        const res = try codegen.buildConfigured(arena, io, proj_dir, out_dir, &cfg);

        writeStdout(io, try std.fmt.allocPrint(arena, "\x1b[32m✔\x1b[0m Production build complete in \x1b[1m{s}/\x1b[0m\n", .{res.output_dir}));
        if (res.tailwind_utilities > 0 and res.unocss_rules > 0) {
            writeStdout(io, try std.fmt.allocPrint(arena, "  ├── index.html ({d} bytes, {d} Tailwind utilities, {d} UnoCSS rules)\n", .{ res.html_bytes, res.tailwind_utilities, res.unocss_rules }));
        } else if (res.tailwind_utilities > 0) {
            writeStdout(io, try std.fmt.allocPrint(arena, "  ├── index.html ({d} bytes, {d} Tailwind utilities)\n", .{ res.html_bytes, res.tailwind_utilities }));
        } else if (res.unocss_rules > 0) {
            writeStdout(io, try std.fmt.allocPrint(arena, "  ├── index.html ({d} bytes, {d} UnoCSS rules)\n", .{ res.html_bytes, res.unocss_rules }));
        } else {
            writeStdout(io, try std.fmt.allocPrint(arena, "  ├── index.html ({d} bytes)\n", .{res.html_bytes}));
        }

        var trailing: std.ArrayList([]const u8) = .empty;
        if (res.ssr_pages > 0) try trailing.append(arena, try std.fmt.allocPrint(arena, "{d} pre-rendered SSR/SSG route(s)", .{res.ssr_pages}));
        if (res.source_map_bytes > 0) {
            try trailing.append(arena, try std.fmt.allocPrint(arena, "{s}.map ({d} bytes) [Source Map v3]", .{ res.js_filename, res.source_map_bytes }));
        }
        if (res.wasm_bytes > 0) {
            try trailing.append(arena, try std.fmt.allocPrint(arena, "app.wasm ({d} bytes) [WebAssembly wasm32]", .{res.wasm_bytes}));
        }
        if (res.worker_bytes > 0) {
            try trailing.append(arena, try std.fmt.allocPrint(arena, "worker.py ({d} bytes) [Python Server RPC]", .{res.worker_bytes}));
        }
        if (res.native_bytes > 0) {
            const lib_name = switch (builtin.os.tag) {
                .windows => "native.dll",
                .macos => "libnative.dylib",
                else => "libnative.so",
            };
            try trailing.append(arena, try std.fmt.allocPrint(arena, "{s} ({d} bytes) [Rust Native C-ABI cdylib]", .{ lib_name, res.native_bytes }));
        }

        const js_branch: []const u8 = if (trailing.items.len == 0) "└──" else "├──";
        writeStdout(io, try std.fmt.allocPrint(arena, "  {s} {s} ({d} bytes)\n", .{ js_branch, res.js_filename, res.js_bytes }));
        for (trailing.items, 0..) |line, idx| {
            const branch: []const u8 = if (idx + 1 == trailing.items.len) "└──" else "├──";
            writeStdout(io, try std.fmt.allocPrint(arena, "  {s} {s}\n", .{ branch, line }));
        }
        return;
    }

    if (std.mem.eql(u8, command, "dev")) {
        const proj_dir = if (args.len >= 3) args[2] else ".";
        const cwd = Dir.cwd();
        const toml_path = try Dir.path.join(arena, &.{ proj_dir, "app.toml" });
        const toml_source = try cwd.readFileAlloc(io, toml_path, arena, .unlimited);
        const cfg = try toml.parseAppToml(arena, toml_source);

        var server = try devserver.DevServer.init(gpa, io, proj_dir, &cfg);
        defer server.deinit();
        try server.serve(null, &cfg);
        return;
    }

    if (std.mem.eql(u8, command, "clean")) {
        const proj_dir = if (args.len >= 3) args[2] else ".";
        writeStdout(io, "Cleaning build artifacts and cache...\n");
        var dist_name: []const u8 = "dist";
        var cache_name: []const u8 = ".zvelte";

        const cwd = Dir.cwd();
        const toml_path = try Dir.path.join(arena, &.{ proj_dir, "app.toml" });
        if (cwd.readFileAlloc(io, toml_path, arena, .unlimited)) |toml_src| {
            if (toml.parseAppToml(arena, toml_src)) |cfg| {
                if (cfg.build.output.len > 0) dist_name = cfg.build.output;
                if (cfg.build.cache.len > 0) cache_name = cfg.build.cache;
            } else |_| {}
        } else |_| {}

        const targets = [_][]const u8{ dist_name, cache_name, "dist", ".zvelte", ".rustby" };
        for (targets) |dname| {
            if (dname.len == 0 or dname[0] == '/' or std.mem.findAny(u8, dname, "\\:") != null) return error.InvalidOutputPath;
            var parts = std.mem.tokenizeScalar(u8, dname, '/');
            while (parts.next()) |part| if (std.mem.eql(u8, part, ".") or std.mem.eql(u8, part, "..")) return error.InvalidOutputPath;
        }
        for (targets) |dname| {
            const p = try Dir.path.join(arena, &.{ proj_dir, dname });
            cwd.deleteTree(io, p) catch {};
        }

        writeStdout(io, "\x1b[32m✔\x1b[0m Clean complete. User source files preserved.\n");
        return;
    }

    writeStderr(io, try std.fmt.allocPrint(arena, "\x1b[31mError:\x1b[0m unknown command '{s}'. Run 'zvelte --help' for available commands.\n", .{command}));
    return error.UnknownCommand;
}
