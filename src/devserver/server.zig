const std = @import("std");
const Allocator = std.mem.Allocator;
const Io = std.Io;
const Dir = std.Io.Dir;
const net = std.Io.net;

const toml = @import("../config/toml_parser.zig");
const codegen = @import("../compiler/codegen.zig");

pub const ServerError = error{
    BindFailed,
    BuildFailed,
    ReadFailed,
    OutOfMemory,
};

fn trimAscii(s: []const u8) []const u8 {
    return std.mem.trim(u8, s, " \t\r\n");
}

pub const DevServer = struct {
    allocator: Allocator,
    io: Io,
    project_dir_path: []const u8,
    host: []const u8,
    port: u16,
    server: net.Server,
    python_child: ?std.process.Child = null,
    python_executable: []const u8,
    entry_file: []const u8,
    watch_paths: std.ArrayList([]const u8) = .empty,
    hot_reload: bool = true,
    build_version: u64 = 1,

    pub fn init(allocator: Allocator, io: Io, project_dir_path: []const u8, host: []const u8, port: u16) !DevServer {
        var active_port = port;
        var bound = false;
        var active_server: net.Server = undefined;

        for (0..10) |offset| {
            const try_port: u16 = port +| @as(u16, @intCast(offset));
            var addr_buf: [128]u8 = undefined;
            const addr_str = std.fmt.bufPrint(&addr_buf, "{s}:{d}", .{ host, try_port }) catch continue;
            const addr = net.IpAddress.parseLiteral(addr_str) catch continue;
            const srv = addr.listen(io, .{ .reuse_address = true }) catch continue;
            active_server = srv;
            active_port = try_port;
            bound = true;
            if (offset > 0) {
                std.debug.print("  \x1b[33m!\x1b[0m Port {d} is in use, automatically switched to \x1b[1m{d}\x1b[0m\n", .{ port, active_port });
            }
            break;
        }

        if (!bound) return ServerError.BindFailed;

        var py_exe: []const u8 = try allocator.dupe(u8, "python3");
        var entry_file: []const u8 = try allocator.dupe(u8, "app.zvelte");
        var hot_reload: bool = true;

        const cwd = Dir.cwd();
        const toml_path = try Dir.path.join(allocator, &.{ project_dir_path, "app.toml" });
        defer allocator.free(toml_path);
        if (cwd.readFileAlloc(io, toml_path, allocator, .unlimited)) |toml_src| {
            defer allocator.free(toml_src);
            var cfg_arena = std.heap.ArenaAllocator.init(allocator);
            defer cfg_arena.deinit();
            if (toml.parseAppToml(cfg_arena.allocator(), toml_src)) |cfg| {
                if (cfg.python.executable.len > 0) {
                    allocator.free(py_exe);
                    py_exe = try allocator.dupe(u8, cfg.python.executable);
                }
                if (cfg.project.entry.len > 0) {
                    allocator.free(entry_file);
                    entry_file = try allocator.dupe(u8, cfg.project.entry);
                }
                hot_reload = cfg.dev.hot_reload;
            } else |_| {}
        } else |_| {}

        var watch_paths: std.ArrayList([]const u8) = .empty;
        try watch_paths.append(allocator, try Dir.path.join(allocator, &.{ project_dir_path, entry_file }));

        return .{
            .allocator = allocator,
            .io = io,
            .project_dir_path = try allocator.dupe(u8, project_dir_path),
            .host = try allocator.dupe(u8, host),
            .port = active_port,
            .server = active_server,
            .python_executable = py_exe,
            .entry_file = entry_file,
            .watch_paths = watch_paths,
            .hot_reload = hot_reload,
        };
    }

    pub fn deinit(self: *DevServer) void {
        self.stopWorker();
        self.server.deinit(self.io);
        for (self.watch_paths.items) |wp| self.allocator.free(wp);
        self.watch_paths.deinit(self.allocator);
        self.allocator.free(self.project_dir_path);
        self.allocator.free(self.host);
        self.allocator.free(self.python_executable);
        self.allocator.free(self.entry_file);
    }

    fn updateWatchPaths(self: *DevServer, new_paths: []const []const u8) !void {
        for (self.watch_paths.items) |old| self.allocator.free(old);
        self.watch_paths.clearRetainingCapacity();
        for (new_paths) |np| {
            try self.watch_paths.append(self.allocator, try self.allocator.dupe(u8, np));
        }
    }

    fn spawnWorker(self: *DevServer) ?std.process.Child {
        const cwd = Dir.cwd();
        const worker_rel = ".zvelte/dev/worker.py";
        const worker_full = Dir.path.join(self.allocator, &.{ self.project_dir_path, worker_rel }) catch return null;
        defer self.allocator.free(worker_full);

        cwd.access(self.io, worker_full, .{}) catch return null;

        var proj_dir = cwd.openDir(self.io, self.project_dir_path, .{}) catch return null;
        defer proj_dir.close(self.io);

        const candidates = [_][]const u8{ self.python_executable, "python3", "python" };
        for (candidates) |bin| {
            if (bin.len == 0) continue;
            if (std.process.spawn(self.io, .{
                .argv = &.{ bin, "-u", worker_rel },
                .cwd = .{ .dir = proj_dir },
                .stdin = .pipe,
                .stdout = .pipe,
            })) |child| {
                return child;
            } else |_| {}
        }
        return null;
    }

    fn stopWorker(self: *DevServer) void {
        if (self.python_child) |*child| {
            child.kill(self.io);
            self.python_child = null;
        }
    }

    fn readMtimes(self: *DevServer, alloc: Allocator) ![]i128 {
        const cwd = Dir.cwd();
        const out = try alloc.alloc(i128, self.watch_paths.items.len + 1);
        const toml_path = try Dir.path.join(alloc, &.{ self.project_dir_path, "app.toml" });
        out[0] = if (cwd.statFile(self.io, toml_path, .{})) |st| st.mtime.nanoseconds else |_| -1;
        for (self.watch_paths.items, 0..) |wp, idx| {
            out[idx + 1] = if (cwd.statFile(self.io, wp, .{})) |st| st.mtime.nanoseconds else |_| -1;
        }
        return out;
    }

    fn mtimesEqual(a: []const i128, b: []const i128) bool {
        if (a.len != b.len) return false;
        for (a, b) |x, y| {
            if (x != y) return false;
        }
        return true;
    }

    fn checkAndReload(self: *DevServer, last_mtimes: *[]i128) !void {
        var check_arena = std.heap.ArenaAllocator.init(self.allocator);
        defer check_arena.deinit();
        const ca = check_arena.allocator();

        const current = try self.readMtimes(ca);
        if (mtimesEqual(current, last_mtimes.*)) return;

        self.allocator.free(last_mtimes.*);
        last_mtimes.* = try self.allocator.dupe(i128, current);

        const cwd = Dir.cwd();
        const toml_path = try Dir.path.join(ca, &.{ self.project_dir_path, "app.toml" });
        if (cwd.readFileAlloc(self.io, toml_path, ca, .unlimited)) |toml_src| {
            if (toml.parseAppToml(ca, toml_src)) |cfg| {
                if (cfg.python.executable.len > 0) {
                    self.allocator.free(self.python_executable);
                    self.python_executable = try self.allocator.dupe(u8, cfg.python.executable);
                }
                if (cfg.project.entry.len > 0) {
                    self.allocator.free(self.entry_file);
                    self.entry_file = try self.allocator.dupe(u8, cfg.project.entry);
                }
                self.hot_reload = cfg.dev.hot_reload;
            } else |_| {}
        } else |_| {}

        var build_arena = std.heap.ArenaAllocator.init(self.allocator);
        defer build_arena.deinit();
        if (codegen.buildProject(build_arena.allocator(), self.io, self.project_dir_path, ".zvelte/dev")) |res| {
            if (res.watch_paths.len > 0) {
                try self.updateWatchPaths(res.watch_paths);
                var m_arena = std.heap.ArenaAllocator.init(self.allocator);
                defer m_arena.deinit();
                const updated = try self.readMtimes(m_arena.allocator());
                self.allocator.free(last_mtimes.*);
                last_mtimes.* = try self.allocator.dupe(i128, updated);
            }
            self.build_version += 1;
            self.stopWorker();
            self.python_child = self.spawnWorker();
            std.debug.print("  \x1b[36m↻\x1b[0m Source updated, rebuilt dev bundle (gen #{d})\n", .{self.build_version});
        } else |err| {
            std.debug.print("  \x1b[31m!\x1b[0m Hot reload compile error: {s}\n", .{@errorName(err)});
        }
    }

    fn writeStream(stream: *net.Stream, io: Io, data: []const u8) void {
        var write_buf: [4096]u8 = undefined;
        var writer = net.Stream.Writer.init(stream.*, io, &write_buf);
        writer.interface.writeAll(data) catch return;
        writer.interface.flush() catch return;
    }

    pub fn serve(self: *DevServer, max_requests: ?usize) !void {
        {
            var build_arena = std.heap.ArenaAllocator.init(self.allocator);
            defer build_arena.deinit();
            const init_res = try codegen.buildProject(build_arena.allocator(), self.io, self.project_dir_path, ".zvelte/dev");
            if (init_res.watch_paths.len > 0) {
                try self.updateWatchPaths(init_res.watch_paths);
            }
        }

        self.python_child = self.spawnWorker();
        if (self.python_child != null) {
            Io.File.stdout().writeStreamingAll(self.io, "  \x1b[32m✔\x1b[0m Python server worker supervisor online\n") catch {};
        }

        var banner_buf: [256]u8 = undefined;
        const banner = std.fmt.bufPrint(&banner_buf, "\n  \x1b[32m✔\x1b[0m Zvelte dev server running at \x1b[1mhttp://{s}:{d}/\x1b[0m\n\n", .{ self.host, self.port }) catch "";
        Io.File.stdout().writeStreamingAll(self.io, banner) catch {};

        var init_m_arena = std.heap.ArenaAllocator.init(self.allocator);
        const init_m = try self.readMtimes(init_m_arena.allocator());
        var last_mtimes = try self.allocator.dupe(i128, init_m);
        init_m_arena.deinit();
        defer self.allocator.free(last_mtimes);

        var last_poll = Io.Clock.Timestamp.now(self.io, .awake);
        var req_count: usize = 0;

        while (max_requests == null or req_count < max_requests.?) {
            const now = Io.Clock.Timestamp.now(self.io, .awake);
            if (self.hot_reload and last_poll.durationTo(now).raw.nanoseconds >= 200 * std.time.ns_per_ms) {
                try self.checkAndReload(&last_mtimes);
                last_poll = Io.Clock.Timestamp.now(self.io, .awake);
            }

            var pfds = [_]std.posix.pollfd{.{
                .fd = self.server.socket.handle,
                .events = std.posix.POLL.IN,
                .revents = 0,
            }};
            const ready = std.posix.poll(&pfds, 50) catch 0;
            if (ready == 0) continue;

            var stream = self.server.accept(self.io) catch |err| {
                if (err == error.Canceled) break;
                continue;
            };
            defer stream.close(self.io);

            if (self.hot_reload) {
                try self.checkAndReload(&last_mtimes);
            }
            req_count += 1;

            var req_arena = std.heap.ArenaAllocator.init(self.allocator);
            defer req_arena.deinit();
            self.handleClient(req_arena.allocator(), &stream) catch |err| {
                std.debug.print("  ! Request error: {s}\n", .{@errorName(err)});
            };
        }

        self.stopWorker();
    }

    fn readHttpRequest(alloc: Allocator, io: Io, stream: *net.Stream) ![]const u8 {
        var req_list: std.ArrayList(u8) = .empty;
        var buf: [4096]u8 = undefined;
        var header_end: ?struct { idx: usize, sep: usize } = null;

        while (header_end == null) {
            var slices: [1][]u8 = .{&buf};
            const n = stream.read(io, &slices) catch break;
            if (n == 0) break;
            try req_list.appendSlice(alloc, buf[0..n]);
            if (std.mem.find(u8, req_list.items, "\r\n\r\n")) |idx| {
                header_end = .{ .idx = idx, .sep = 4 };
            } else if (std.mem.find(u8, req_list.items, "\n\n")) |idx| {
                header_end = .{ .idx = idx, .sep = 2 };
            }
        }

        if (header_end) |he| {
            const hdr_lower = try alloc.dupe(u8, req_list.items[0..he.idx]);
            for (hdr_lower) |*b| b.* = std.ascii.toLower(b.*);
            if (std.mem.find(u8, hdr_lower, "content-length:")) |cl_idx| {
                const after = std.mem.trimStart(u8, hdr_lower[cl_idx + 15 ..], " \t");
                var cl_end: usize = 0;
                while (cl_end < after.len and std.ascii.isDigit(after[cl_end])) cl_end += 1;
                if (cl_end > 0) {
                    const cl = std.fmt.parseInt(usize, after[0..cl_end], 10) catch 0;
                    const body_start = he.idx + he.sep;
                    while (req_list.items.len - body_start < cl) {
                        var slices: [1][]u8 = .{&buf};
                        const n = stream.read(io, &slices) catch 0;
                        if (n == 0) break;
                        try req_list.appendSlice(alloc, buf[0..n]);
                    }
                }
            }
        }
        return req_list.items;
    }

    fn handleClient(self: *DevServer, alloc: Allocator, stream: *net.Stream) !void {
        const req_str = try readHttpRequest(alloc, self.io, stream);
        if (req_str.len == 0) return;

        if (std.mem.startsWith(u8, req_str, "OPTIONS ")) {
            writeStream(stream, self.io, "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n");
            return;
        }

        if (std.mem.startsWith(u8, req_str, "POST /api/rpc/stream")) {
            if (self.python_child == null) {
                const err_body = "{\"error\": \"Python server worker is not running\"}";
                const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{err_body.len});
                writeStream(stream, self.io, hdr);
                writeStream(stream, self.io, err_body);
                return;
            }

            const body_start = if (std.mem.find(u8, req_str, "\r\n\r\n")) |idx| idx + 4 else if (std.mem.find(u8, req_str, "\n\n")) |idx| idx + 2 else req_str.len;
            const req_body = trimAscii(req_str[body_start..]);
            const payload = if (std.mem.find(u8, req_body, "\"stream\"") != null)
                req_body
            else if (std.mem.startsWith(u8, req_body, "{"))
                try std.fmt.allocPrint(alloc, "{{\"stream\": true, {s}", .{req_body[1..]})
            else
                "{\"stream\": true}";

            var child = &self.python_child.?;
            try child.stdin.?.writeStreamingAll(self.io, payload);
            try child.stdin.?.writeStreamingAll(self.io, "\n");

            writeStream(stream, self.io, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n");

            var line_buf: std.ArrayList(u8) = .empty;
            var byte_buf: [1]u8 = undefined;
            while (true) {
                line_buf.clearRetainingCapacity();
                while (true) {
                    const n = child.stdout.?.readStreaming(self.io, &.{&byte_buf}) catch 0;
                    if (n == 0 or byte_buf[0] == '\n') break;
                    try line_buf.append(alloc, byte_buf[0]);
                }
                const t = trimAscii(line_buf.items);
                if (t.len == 0) {
                    if (line_buf.items.len == 0) break;
                    continue;
                }
                const frame = try std.fmt.allocPrint(alloc, "data: {s}\n\n", .{t});
                writeStream(stream, self.io, frame);
                if (std.mem.find(u8, t, "\"done\": true") != null or
                    std.mem.find(u8, t, "\"done\":true") != null or
                    std.mem.find(u8, t, "\"error\":") != null)
                {
                    break;
                }
            }
            return;
        }

        if (std.mem.startsWith(u8, req_str, "POST /api/rpc")) {
            if (self.python_child == null) {
                const err_body = "{\"error\": \"Python server worker is not running\"}";
                const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{err_body.len});
                writeStream(stream, self.io, hdr);
                writeStream(stream, self.io, err_body);
                return;
            }

            const body_start = if (std.mem.find(u8, req_str, "\r\n\r\n")) |idx| idx + 4 else if (std.mem.find(u8, req_str, "\n\n")) |idx| idx + 2 else req_str.len;
            const req_body = trimAscii(req_str[body_start..]);

            var child = &self.python_child.?;
            try child.stdin.?.writeStreamingAll(self.io, req_body);
            try child.stdin.?.writeStreamingAll(self.io, "\n");

            var resp_buf: std.ArrayList(u8) = .empty;
            var byte_buf: [1]u8 = undefined;
            while (true) {
                const n = child.stdout.?.readStreaming(self.io, &.{&byte_buf}) catch 0;
                if (n == 0 or byte_buf[0] == '\n') break;
                try resp_buf.append(alloc, byte_buf[0]);
            }
            const resp_t = trimAscii(resp_buf.items);
            const resp_body = if (resp_t.len > 0) resp_t else "{\"error\": \"Empty response from Python worker\"}";
            const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{resp_body.len});
            writeStream(stream, self.io, hdr);
            writeStream(stream, self.io, resp_body);
            return;
        }

        var path: []const u8 = "/";
        if (std.mem.startsWith(u8, req_str, "GET ")) {
            var end: usize = 4;
            while (end < req_str.len and req_str[end] != ' ' and req_str[end] != '\r' and req_str[end] != '\n') end += 1;
            path = req_str[4..end];
        }

        const cwd = Dir.cwd();
        const dev_dir_path = try Dir.path.join(alloc, &.{ self.project_dir_path, ".zvelte/dev" });

        if (std.mem.eql(u8, path, "/__zvelte_version")) {
            const body = try std.fmt.allocPrint(alloc, "{d}", .{self.build_version});
            const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{body.len});
            writeStream(stream, self.io, hdr);
            writeStream(stream, self.io, body);
        } else if (std.mem.eql(u8, path, "/") or std.mem.eql(u8, path, "/index.html")) {
            const hp = try Dir.path.join(alloc, &.{ dev_dir_path, "index.html" });
            if (cwd.readFileAlloc(self.io, hp, alloc, .unlimited)) |content_raw| {
                var content: []const u8 = content_raw;
                if (self.hot_reload) {
                    if (std.mem.find(u8, content_raw, "</body>")) |pos| {
                        const reload_script =
                            \\  <script>(function(){var v=null;setInterval(function(){fetch("/__zvelte_version").then(function(r){return r.text()}).then(function(n){if(v!==null&&v!==n){location.reload()}v=n}).catch(function(){})},500);})();</script>
                            \\</body>
                        ;
                        content = try std.fmt.allocPrint(alloc, "{s}{s}{s}", .{ content_raw[0..pos], reload_script, content_raw[pos + 7 ..] });
                    }
                }
                const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{content.len});
                writeStream(stream, self.io, hdr);
                writeStream(stream, self.io, content);
            } else |_| {
                writeStream(stream, self.io, "HTTP/1.1 500 Internal Error\r\n\r\n");
            }
        } else if (std.mem.eql(u8, path, "/app.wasm")) {
            const wp = try Dir.path.join(alloc, &.{ dev_dir_path, "app.wasm" });
            if (cwd.readFileAlloc(self.io, wp, alloc, .unlimited)) |bytes| {
                const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 200 OK\r\nContent-Type: application/wasm\r\nCache-Control: no-store\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{bytes.len});
                writeStream(stream, self.io, hdr);
                writeStream(stream, self.io, bytes);
            } else |_| {
                writeStream(stream, self.io, "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found");
            }
        } else if (std.mem.startsWith(u8, path, "/app") and
            (std.mem.endsWith(u8, path, ".js") or std.mem.endsWith(u8, path, ".js.map")) and
            std.mem.find(u8, path, "..") == null and
            std.mem.findScalar(u8, std.mem.trimStart(u8, path, "/"), '/') == null)
        {
            const fname = std.mem.trimStart(u8, path, "/");
            const fp = try Dir.path.join(alloc, &.{ dev_dir_path, fname });
            const mime: []const u8 = if (std.mem.endsWith(u8, fname, ".map"))
                "application/json; charset=utf-8"
            else
                "application/javascript; charset=utf-8";
            if (cwd.readFileAlloc(self.io, fp, alloc, .unlimited)) |bytes| {
                const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 200 OK\r\nContent-Type: {s}\r\nCache-Control: no-store\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{ mime, bytes.len });
                writeStream(stream, self.io, hdr);
                writeStream(stream, self.io, bytes);
            } else |_| {
                writeStream(stream, self.io, "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found");
            }
        } else {
            writeStream(stream, self.io, "HTTP/1.1 404 Not Found\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found");
        }
    }
};

test "dev server binds and initializes" {
    var srv = try DevServer.init(std.testing.allocator, std.testing.io, ".", "127.0.0.1", 3199);
    defer srv.deinit();
    try std.testing.expect(srv.port >= 3199);
}
