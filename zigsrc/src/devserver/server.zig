const Cache = @import("../compiler/incremental.zig").Cache;
const ws = @import("websocket.zig");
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
    uses_routing: bool = false,
    worker_mutex: Io.Mutex = .init,
    python_child: ?std.process.Child = null,
    python_executable: []const u8,
    entry_file: []const u8,
    watch_paths: std.ArrayList([]const u8) = .empty,
    hot_reload: bool = true,
    cache: Cache,
    build_version: u64 = 1,
    reload_clients: std.ArrayList(net.Stream) = .empty,

    pub fn init(allocator: Allocator, io: Io, project_dir_path: []const u8, config: *const @import("../config/types.zig").AppConfig) !DevServer {
        const port = config.dev.port;
        const host = config.dev.host;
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

        errdefer active_server.deinit(io);
        const py_exe = try allocator.dupe(u8, config.python.executable);
        const entry_file = try allocator.dupe(u8, config.project.entry);
        const hot_reload = config.dev.hot_reload;

        var watch_paths: std.ArrayList([]const u8) = .empty;
        try watch_paths.append(allocator, try Dir.path.join(allocator, &.{ project_dir_path, entry_file }));

        return .{
            .allocator = allocator,
            .io = io,
            .project_dir_path = try allocator.dupe(u8, project_dir_path),
            .host = try allocator.dupe(u8, host),
            .port = active_port,
            .cache = Cache.init(allocator),
            .server = active_server,
            .python_executable = py_exe,
            .entry_file = entry_file,
            .watch_paths = watch_paths,
            .hot_reload = hot_reload,
        };
    }

    pub fn deinit(self: *DevServer) void {
        self.cache.deinit();
        self.stopWorker();
        for (self.reload_clients.items) |client| client.close(self.io);
        self.reload_clients.deinit(self.allocator);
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
        const toml_src = cwd.readFileAlloc(self.io, toml_path, ca, .unlimited) catch return;
        const cfg = toml.parseAppToml(ca, toml_src) catch |err| {
            std.debug.print("Invalid app.toml: {s}\n", .{@errorName(err)});
            return;
        };
        if (codegen.buildCached(ca, self.io, self.project_dir_path, ".zvelte/dev", &cfg, &self.cache, self.build_version + 1)) |res| {
            const exe = try self.allocator.dupe(u8, cfg.python.executable);
            const entry = try self.allocator.dupe(u8, cfg.project.entry);
            self.allocator.free(self.python_executable);
            self.allocator.free(self.entry_file);
            self.python_executable = exe;
            self.entry_file = entry;
            self.hot_reload = cfg.dev.hot_reload;
            if (res.watch_paths.len > 0) {
                try self.updateWatchPaths(res.watch_paths);
                var m_arena = std.heap.ArenaAllocator.init(self.allocator);
                defer m_arena.deinit();
                const updated = try self.readMtimes(m_arena.allocator());
                self.allocator.free(last_mtimes.*);
                last_mtimes.* = try self.allocator.dupe(i128, updated);
            }
            self.build_version += 1;
            const notice = try std.fmt.allocPrint(ca, "data: {s}\n\n", .{self.cache.patch orelse "reload"});
            std.debug.print("  reused {d}/{d} parses, {s}\n", .{ self.cache.parsed.hits, res.component_count, if (self.cache.patch != null) @as([]const u8, "hot patch") else "full reload" });
            for (self.reload_clients.items) |client| {
                var stream = client;
                writeStream(&stream, self.io, notice);
                stream.close(self.io);
            }
            self.reload_clients.clearRetainingCapacity();
            self.uses_routing = res.uses_routing;
            if (self.cache.patch != null) return;
            self.worker_mutex.lockUncancelable(self.io);
            defer self.worker_mutex.unlock(self.io);
            self.stopWorker();
            self.python_child = if (res.worker_bytes > 0) self.spawnWorker() else null;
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

    pub fn serve(self: *DevServer, max_requests: ?usize, config: *const @import("../config/types.zig").AppConfig) !void {
        {
            var build_arena = std.heap.ArenaAllocator.init(self.allocator);
            defer build_arena.deinit();
            const init_res = try codegen.buildCached(build_arena.allocator(), self.io, self.project_dir_path, ".zvelte/dev", config, &self.cache, self.build_version);
            self.uses_routing = init_res.uses_routing;
            self.python_child = if (init_res.worker_bytes > 0) self.spawnWorker() else null;
            if (init_res.watch_paths.len > 0) {
                try self.updateWatchPaths(init_res.watch_paths);
            }
        }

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
        var sockets: Io.Group = .init;
        defer self.stopWorker();
        defer sockets.cancel(self.io);
        var req_count: usize = 0;

        while (max_requests == null or req_count < max_requests.?) {
            const now = Io.Clock.Timestamp.now(self.io, .awake);
            if (self.hot_reload and last_poll.durationTo(now).raw.nanoseconds >= 16 * std.time.ns_per_ms) {
                try self.checkAndReload(&last_mtimes);
                last_poll = Io.Clock.Timestamp.now(self.io, .awake);
            }

            var pfds = [_]std.posix.pollfd{.{
                .fd = self.server.socket.handle,
                .events = std.posix.POLL.IN,
                .revents = 0,
            }};
            const ready = std.posix.poll(&pfds, 16) catch 0;
            if (ready == 0) continue;

            var stream = self.server.accept(self.io) catch |err| {
                if (err == error.Canceled) break;
                continue;
            };
            var detached = false;
            defer if (!detached) stream.close(self.io);

            if (self.hot_reload) {
                try self.checkAndReload(&last_mtimes);
            }
            req_count += 1;

            var req_arena = std.heap.ArenaAllocator.init(self.allocator);
            defer req_arena.deinit();
            const a = req_arena.allocator();
            const req = readHttpRequest(a, self.io, &stream) catch continue;
            if (self.hot_reload and (std.mem.startsWith(u8, req, "GET /__zvelte_reload?") or std.mem.startsWith(u8, req, "GET /__zvelte_reload "))) {
                writeStream(&stream, self.io, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n: ready\n\n");
                const expected = try std.fmt.allocPrint(a, "GET /__zvelte_reload?v={d} ", .{self.build_version});
                if (!std.mem.startsWith(u8, req, expected)) {
                    writeStream(&stream, self.io, "data: reload\n\n");
                    continue;
                }
                var i: usize = 0;
                while (i < self.reload_clients.items.len) {
                    var check = [_]std.posix.pollfd{.{ .fd = self.reload_clients.items[i].socket.handle, .events = std.posix.POLL.IN, .revents = 0 }};
                    if ((std.posix.poll(&check, 0) catch 1) > 0) {
                        self.reload_clients.swapRemove(i).close(self.io);
                    } else i += 1;
                }
                if (self.reload_clients.items.len >= 128) self.reload_clients.orderedRemove(0).close(self.io);
                try self.reload_clients.append(self.allocator, stream);
                detached = true;
                continue;
            }
            if (std.mem.startsWith(u8, req, "GET /api/ws ") and std.ascii.eqlIgnoreCase(ws.header(req, "Upgrade") orelse "", "websocket")) {
                const key = ws.header(req, "Sec-WebSocket-Key") orelse continue;
                try sockets.concurrent(self.io, webSocketTask, .{ self, stream, ws.acceptKey(key) });
                detached = true;
                continue;
            }
            self.handleClient(a, &stream, req) catch |err| {
                std.debug.print("  ! Request error: {s}\n", .{@errorName(err)});
            };
        }
    }

    fn readHttpRequest(alloc: Allocator, io: Io, stream: *net.Stream) ![]const u8 {
        var req_list: std.ArrayList(u8) = .empty;
        var buf: [4096]u8 = undefined;
        var header_end: ?struct { idx: usize, sep: usize } = null;

        while (header_end == null) {
            if (req_list.items.len > 65536) return error.RequestTooLarge;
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
                    if (cl > 16 * 1024 * 1024) return error.RequestTooLarge;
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

    fn webSocketTask(self: *DevServer, s: net.Stream, key: [28]u8) void {
        var stream = s;
        defer stream.close(self.io);
        var buf: [256]u8 = undefined;
        const response = std.fmt.bufPrint(&buf, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {s}\r\n\r\n", .{key}) catch return;
        writeStream(&stream, self.io, response);
        var arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
        defer arena.deinit();
        while (true) {
            _ = arena.reset(.{ .retain_with_limit = 65536 });
            const a = arena.allocator();
            const msg = ws.read(a, self.io, &stream) catch break;
            switch (msg.op) {
                1 => self.rpc(a, &stream, msg.payload, .socket) catch break,
                8 => {
                    ws.send(self.io, &stream, 8, msg.payload) catch {};
                    break;
                },
                9 => ws.send(self.io, &stream, 10, msg.payload) catch break,
                10 => continue,
                else => break,
            }
        }
    }
    const Transport = enum { http, sse, socket };
    fn rpc(self: *DevServer, a: Allocator, stream: *net.Stream, body: []const u8, mode: Transport) !void {
        // The worker protocol is newline-delimited. Keep the lock until the final
        // worker response, even if a streaming client has already disconnected.
        self.worker_mutex.lockUncancelable(self.io);
        defer self.worker_mutex.unlock(self.io);
        const child = if (self.python_child) |*c| c else {
            const err = "{\"error\":\"Python server worker is not running\"}";
            if (mode == .socket) return ws.send(self.io, stream, 1, err);
            writeStream(stream, self.io, "HTTP/1.1 503 Service Unavailable\r\nContent-Type: application/json\r\nConnection: close\r\n\r\n" ++ err);
            return;
        };
        var req = std.json.parseFromSliceLeaky(std.json.Value, a, body, .{ .parse_numbers = false }) catch {
            if (mode == .socket) return ws.send(self.io, stream, 1, "{\"error\":\"Invalid JSON\"}");
            writeStream(stream, self.io, "HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n");
            return;
        };
        if (req != .object) return error.InvalidRequest;
        if (mode != .socket) try req.object.put(a, "stream", .{ .bool = mode == .sse });
        const flag = req.object.get("stream") orelse std.json.Value.null;
        const streaming = flag == .bool and flag.bool;
        const payload = try std.json.Stringify.valueAlloc(a, req, .{});
        try child.stdin.?.writeStreamingAll(self.io, try std.mem.concat(a, u8, &.{ payload, "\n" }));
        if (mode == .sse) writeStream(stream, self.io, "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream; charset=utf-8\r\nCache-Control: no-cache\r\nAccess-Control-Allow-Origin: *\r\nConnection: close\r\n\r\n");
        var buf: [8192]u8 = undefined;
        var line: std.ArrayList(u8) = .empty;
        var disconnected = false;
        while (true) {
            const count = try child.stdout.?.readStreaming(self.io, &.{&buf});
            if (count == 0) return error.EndOfStream;
            var offset: usize = 0;
            while (std.mem.findScalarPos(u8, buf[0..count], offset, '\n')) |end| {
                try line.appendSlice(a, buf[offset..end]);
                offset = end + 1;
                const reply = trimAscii(line.items);
                if (reply.len == 0) {
                    line.clearRetainingCapacity();
                    continue;
                }
                switch (mode) {
                    .http => {
                        const hdr = try std.fmt.allocPrint(a, "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nAccess-Control-Allow-Origin: *\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{reply.len});
                        writeStream(stream, self.io, hdr);
                        writeStream(stream, self.io, reply);
                    },
                    .sse => {
                        writeStream(stream, self.io, "data: ");
                        writeStream(stream, self.io, reply);
                        writeStream(stream, self.io, "\n\n");
                    },
                    .socket => if (!disconnected) {
                        ws.send(self.io, stream, 1, reply) catch {
                            disconnected = true;
                        };
                    },
                }
                if (!streaming or !std.mem.startsWith(u8, reply, "{\"chunk\"")) return;
                line.clearRetainingCapacity();
            }
            try line.appendSlice(a, buf[offset..count]);
        }
    }
    fn handleClient(self: *DevServer, alloc: Allocator, stream: *net.Stream, req_str: []const u8) !void {
        if (req_str.len == 0) return;

        if (std.mem.startsWith(u8, req_str, "OPTIONS ")) {
            writeStream(stream, self.io, "HTTP/1.1 204 No Content\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: POST, GET, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\n\r\n");
            return;
        }

        if (std.mem.startsWith(u8, req_str, "POST /api/rpc")) {
            const start = if (std.mem.find(u8, req_str, "\r\n\r\n")) |idx| idx + 4 else if (std.mem.find(u8, req_str, "\n\n")) |idx| idx + 2 else req_str.len;
            return self.rpc(alloc, stream, trimAscii(req_str[start..]), if (std.mem.startsWith(u8, req_str, "POST /api/rpc/stream")) .sse else .http);
        }
        var path: []const u8 = "/";
        if (std.mem.startsWith(u8, req_str, "GET ")) {
            var end: usize = 4;
            while (end < req_str.len and req_str[end] != ' ' and req_str[end] != '\r' and req_str[end] != '\n') end += 1;
            path = req_str[4..end];
            if (std.mem.findAny(u8, path, "?#")) |i| path = path[0..i];
        }

        const cwd = Dir.cwd();
        const dev_dir_path = try Dir.path.join(alloc, &.{ self.project_dir_path, ".zvelte/dev" });

        if (self.hot_reload and std.mem.eql(u8, path, "/__zvelte_handlers.js")) {
            const request = try std.fmt.allocPrint(alloc, "GET /__zvelte_handlers.js?v={d} ", .{self.build_version});
            if (!std.mem.startsWith(u8, req_str, request)) return writeStream(stream, self.io, "HTTP/1.1 409 Conflict\r\nConnection: close\r\n\r\n");
            const body = try std.fmt.allocPrint(alloc, "window.__zvelteInstall({d},[{s}]);", .{ self.build_version, try std.mem.join(alloc, ",", self.cache.live.factories.items) });
            const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 200 OK\r\nContent-Type: application/javascript\r\nCache-Control: no-store\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{body.len});
            writeStream(stream, self.io, hdr);
            writeStream(stream, self.io, body);
        } else if (std.mem.eql(u8, path, "/__zvelte_version")) {
            const body = try std.fmt.allocPrint(alloc, "{d}", .{self.build_version});
            const hdr = try std.fmt.allocPrint(alloc, "HTTP/1.1 200 OK\r\nContent-Type: text/plain; charset=utf-8\r\nCache-Control: no-store\r\nContent-Length: {d}\r\nConnection: close\r\n\r\n", .{body.len});
            writeStream(stream, self.io, hdr);
            writeStream(stream, self.io, body);
        } else if (std.mem.eql(u8, path, "/") or std.mem.eql(u8, path, "/index.html") or (self.uses_routing and std.mem.findAny(u8, path, ".\\:") == null and !std.mem.startsWith(u8, path, "/api/"))) {
            var hp = try Dir.path.join(alloc, &.{ dev_dir_path, "index.html" });
            if (self.uses_routing and path.len > 1 and std.mem.findScalar(u8, path, '.') == null) {
                const candidate = try Dir.path.join(alloc, &.{ dev_dir_path, std.mem.trim(u8, path, "/"), "index.html" });
                if (cwd.access(self.io, candidate, .{})) |_| {
                    hp = candidate;
                } else |_| {}
            }
            if (cwd.readFileAlloc(self.io, hp, alloc, .unlimited)) |content_raw| {
                var content: []const u8 = content_raw;
                if (self.hot_reload) {
                    const styled = try std.mem.replaceOwned(u8, alloc, content_raw, "<style>", "<style data-zvelte-dev>");
                    if (std.mem.find(u8, styled, "<script src=")) |pos| {
                        const texts = try std.json.Stringify.valueAlloc(alloc, self.cache.live.texts.items, .{});
                        const escaped = try std.mem.replaceOwned(u8, alloc, texts, "<", "\\u003c");
                        const handlers = if (self.cache.live.factories.items.len == 0) "" else try std.fmt.allocPrint(alloc, "<script src=\"/__zvelte_handlers.js?v={d}\"></script>", .{self.build_version});
                        content = try std.fmt.allocPrint(alloc, "{s}<script>{s}({d},{s});</script>{s}{s}", .{ styled[0..pos], @embedFile("hot.js"), self.build_version, escaped, handlers, styled[pos..] });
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
    var srv = try DevServer.init(std.testing.allocator, std.testing.io, ".", &.{ .dev = .{ .port = 3199 } });
    defer srv.deinit();
    try std.testing.expect(srv.port >= 3199);
}
