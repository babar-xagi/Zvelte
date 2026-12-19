const std = @import("std");
const os = @import("io.zig");
const S = os.S;
const A = os.A;
const eq = os.eq;
const access = @import("access.zig");
const assets = @import("assets.zig");
const ws = @import("../devserver/websocket.zig");
const Pool = @import("pool.zig").Pool;
const toml = @import("../config/toml_parser.zig");
const json = "application/json";
const limit = 256 * 1024;
const Options = struct {
    dir: S = ".",
    host: S = "127.0.0.1",
    port: u16 = 3000,
    workers: usize = 4,
    timeout: i64 = 30000,
    allow: S = "",
    serial: S = "",
    origin: ?S = null,
    cert: ?S = null,
    key: ?S = null,
    auth: ?S = null,
    rate: u32 = 0,
    burst: u32 = 0,
    fn parse(args: []const S) !Options {
        var o = Options{ .workers = @min(4, std.Thread.getCpuCount() catch 1) };
        var i: usize = 0;
        if (args.len > 0 and !std.mem.startsWith(u8, args[0], "--")) {
            o.dir = args[0];
            i = 1;
        }
        while (i < args.len) : (i += 2) {
            if (i + 1 >= args.len) return error.MissingValue;
            const k = args[i];
            const v = args[i + 1];
            if (v.len == 0) return error.MissingValue;
            if (eq(k, "--host")) o.host = v else if (eq(k, "--port")) o.port = try std.fmt.parseInt(u16, v, 10) else if (eq(k, "--workers")) o.workers = try std.fmt.parseInt(usize, v, 10) else if (eq(k, "--timeout-ms")) o.timeout = try std.fmt.parseInt(i64, v, 10) else if (eq(k, "--allow")) o.allow = v else if (eq(k, "--serialize")) o.serial = v else if (eq(k, "--origin")) {
                const origin = std.mem.trimEnd(u8, v, "/");
                const uri = try std.Uri.parse(origin);
                if (uri.host == null or uri.user != null or uri.query != null or uri.fragment != null or !uri.path.isEmpty() or !(eq(uri.scheme, "http") or eq(uri.scheme, "https"))) return error.InvalidOrigin;
                o.origin = origin;
            } else if (eq(k, "--auth-file")) o.auth = v else if (eq(k, "--tls-cert")) o.cert = v else if (eq(k, "--tls-key")) o.key = v else if (eq(k, "--rate-limit") or eq(k, "--burst")) {
                const n = try std.fmt.parseInt(u32, v, 10);
                if (n == 0 or n > 1000000) return error.InvalidRate;
                if (eq(k, "--burst")) o.burst = n else o.rate = n;
            } else return error.UnknownOption;
        }
        if (o.workers < 1 or o.workers > 32 or o.timeout < 10 or o.timeout > 300000 or (o.burst > 0 and o.rate == 0) or (o.cert == null) != (o.key == null)) return error.InvalidOptions;
        if (o.burst == 0) o.burst = o.rate;
        if (o.allow.len > 0) {
            var names = std.mem.splitScalar(u8, o.allow, ',');
            while (names.next()) |name| {
                if (name.len == 0 or !std.ascii.isAlphabetic(name[0]) or os.has("main,handle_rpc,handle_rpc_stream", name)) return error.InvalidExport;
                for (name) |ch| if (!std.ascii.isAlphanumeric(ch) and ch != '_') return error.InvalidExport;
            }
        }
        if (o.serial.len > 0) {
            var names = std.mem.splitScalar(u8, o.serial, ',');
            while (names.next()) |name| if (name.len == 0 or !os.has(o.allow, name)) return error.InvalidSerial;
        }
        return o;
    }
};
const App = struct {
    options: Options,
    cache: assets.Cache,
    pool: Pool = .{},
    access: access.Access = .{},
    tls: os.Tls = null,
    active: usize = 0,
};
pub fn run(a: A, io: std.Io, args: []const S) !void {
    if (args.len == 1 and eq(args[0], "--help")) return std.Io.File.stdout().writeStreamingAll(io,
        \\zvelte start [dir] [--host IP] [--port N] [--workers N] [--allow fn,fn] [--serialize fn,fn]
        \\  [--origin URL] [--timeout-ms N] [--tls-cert PEM --tls-key PEM] [--auth-file FILE] [--rate-limit N --burst N]
        \\
    );
    const o = try Options.parse(args);
    const cwd = std.Io.Dir.cwd();
    const cfg = try toml.parseAppToml(a, try cwd.readFileAlloc(io, try std.Io.Dir.path.join(a, &.{ o.dir, "app.toml" }), a, .limited(1024 * 1024)));
    const dir = try std.Io.Dir.path.join(a, &.{ o.dir, cfg.build.output });
    const app = try a.create(App);
    app.* = .{ .options = o, .cache = try assets.Cache.load(a, io, dir, cfg) };
    if (o.cert) |cert| app.tls = os.zv_tls(try a.dupeSentinel(u8, cert, 0), try a.dupeSentinel(u8, o.key.?, 0)) orelse return error.InvalidCertificate;
    if (o.auth) |path| try app.access.load(a, try cwd.readFileAlloc(io, path, a, .limited(65536)));
    app.access.rate = @floatFromInt(o.rate);
    app.access.capacity = @floatFromInt(o.burst);
    const restricted = app.cache.rpc and (app.tls == null or o.auth == null or o.rate == 0);
    const fd = os.zv_listen(try a.dupeSentinel(u8, o.host, 0), &app.options.port, @intFromBool(restricted));
    if (fd < 0) return error.BindFailedOrUnprotectedPublicApi;
    defer os.zv_close(null, fd);
    if (app.cache.rpc) try app.pool.init(a, o.dir, cfg.python.executable, try std.Io.Dir.path.join(a, &.{ app.cache.root, "worker.py" }), o.allow, o.workers);
    defer app.pool.deinit();
    try std.Io.File.stdout().writeStreamingAll(io, try std.fmt.allocPrint(a, "Zvelte production listening on {s}://{s}:{d} ({d} Python workers)\n", .{ if (app.tls == null) "http" else "https", o.host, app.options.port, app.pool.workers.len }));
    while (os.zv_stop() == 0) {
        var peer: [16]u8 = undefined;
        const client = os.zv_accept(fd, &peer);
        if (client < 0) continue;
        os.zv_lock();
        if (app.active >= 256) {
            os.zv_unlock();
            os.zv_close(null, client);
            continue;
        }
        app.active += 1;
        os.zv_unlock();
        const thread = std.Thread.spawn(.{ .stack_size = 2 * 1024 * 1024 }, serve, .{ app, client, peer }) catch {
            os.zv_lock();
            app.active -= 1;
            os.zv_unlock();
            os.zv_close(null, client);
            continue;
        };
        thread.detach();
    }
    const until = os.zv_now() + 10000;
    os.zv_lock();
    while (app.active > 0 and os.zv_now() < until) os.zv_wait(until);
    if (app.active > 0) std.process.exit(0);
    os.zv_unlock();
}
fn serve(app: *App, fd: c_int, peer: [16]u8) void {
    defer {
        os.zv_lock();
        app.active -= 1;
        os.zv_notify();
        os.zv_unlock();
    }
    var sock = os.Socket{ .fd = fd };
    defer sock.close();
    if (app.tls != null) sock.tls = os.zv_handshake(app.tls, fd) orelse return;
    var arena = std.heap.ArenaAllocator.init(std.heap.c_allocator);
    defer arena.deinit();
    const end = os.zv_now() + 600000;
    while (os.zv_stop() == 0 and os.zv_now() < end) {
        _ = arena.reset(.{ .retain_with_limit = 65536 });
        var r = Request{ .app = app, .sock = &sock, .peer = peer, .a = arena.allocator() };
        r.dispatch() catch return;
        if (!r.keep) return;
    }
}
const Request = struct {
    app: *App,
    sock: *os.Socket,
    peer: [16]u8,
    a: A,
    keep: bool = false,
    api: bool = false,
    head_only: bool = false,
    fn answer(r: *Request, code: u16, mime: S, body: S, extra: S) !void {
        const status: std.http.Status = @fromBackingInt(@intCast(code));
        const header = try std.fmt.allocPrint(r.a, "HTTP/1.1 {d} {s}\r\nContent-Type: {s}\r\nContent-Length: {d}\r\nConnection: {s}\r\nX-Content-Type-Options: nosniff\r\nX-Frame-Options: DENY\r\nReferrer-Policy: same-origin\r\n{s}{s}\r\n", .{ code, status.phrase() orelse "", mime, body.len, if (r.keep) "keep-alive" else "close", if (r.api) "Cache-Control: no-store\r\n" else "", extra });
        const end = os.zv_now() + 5000;
        if (!r.head_only and body.len < 8192) return r.sock.send(try std.mem.concat(r.a, u8, &.{ header, body }), end);
        try r.sock.send(header, end);
        if (!r.head_only) try r.sock.send(body, end);
    }
    fn statusOnly(r: *Request, code: u16) !void {
        return r.answer(code, "text/plain", "", "");
    }
    fn dispatch(r: *Request) !void {
        const raw = try r.sock.until(r.a, "\r\n\r\n", 32768, os.zv_now() + 10000);
        const h = std.http.Server.Request.Head.parse(raw) catch return r.statusOnly(400);
        if (h.transfer_encoding != .none or h.expect != null) return r.statusOnly(400);
        const size = h.content_length orelse 0;
        if (size > limit) return r.statusOnly(413);
        var seen: u16 = 0;
        var lines = std.mem.tokenizeSequence(u8, raw, "\r\n");
        _ = lines.next();
        while (lines.next()) |line| {
            const colon = std.mem.findScalar(u8, line, ':') orelse return r.statusOnly(400);
            if (colon == 0 or std.mem.findAny(u8, line[0..colon], " \t") != null or std.mem.findScalar(u8, line, 0) != null) return r.statusOnly(400);
            for ([_]S{ "Origin", "Authorization", "Host", "Content-Length", "Cookie", "Content-Type", "Sec-WebSocket-Key", "Transfer-Encoding" }, 0..) |field, i| {
                if (std.ascii.eqlIgnoreCase(line[0..colon], field)) {
                    const flag = @as(u16, 1) << @intCast(i);
                    if (seen & flag != 0 or i == 7) return r.statusOnly(400);
                    seen |= flag;
                }
            }
        }
        const host = ws.header(raw, "host") orelse return r.statusOnly(400);
        const path = h.target[0 .. std.mem.findScalar(u8, h.target, '?') orelse h.target.len];
        r.head_only = h.method == .HEAD;
        const body = try r.a.alloc(u8, @intCast(size));
        r.sock.read(body, os.zv_now() + 5000) catch return r.statusOnly(408);
        r.keep = h.keep_alive;
        r.api = std.mem.startsWith(u8, path, "/api/");
        const app = r.app;
        if (!r.api) {
            if (h.method != .GET and h.method != .HEAD) return r.statusOnly(405);
            if (eq(path, "/healthz") or eq(path, "/readyz")) {
                if (eq(path, "/readyz") and !app.pool.ready()) return r.statusOnly(503);
                return r.answer(200, "text/plain", "ok\n", "");
            }
            const file = app.cache.lookup(r.a, path) orelse return r.statusOnly(404);
            const zip = file.compressed != null and assets.gzip(ws.header(raw, "Accept-Encoding") orelse "");
            return r.answer(200, file.mime, if (zip) file.compressed.? else file.data, try std.mem.concat(r.a, u8, &.{ "Vary: Accept-Encoding\r\n", if (zip) "Content-Encoding: gzip\r\n" else "", if (file.immutable) "Cache-Control: public, max-age=31536000, immutable\r\n" else "Cache-Control: no-cache\r\n" }));
        }
        if (!app.access.admit(r.peer)) return r.answer(429, json, "{\"error\":\"Rate limit exceeded\"}", "Retry-After: 1\r\n");
        const origin = ws.header(raw, "origin");
        if (origin) |value| if (!access.originOk(r.a, app.options.origin, app.tls != null, host, value)) return r.statusOnly(403);
        const user = app.access.authenticate(ws.header(raw, "authorization"), if (app.tls != null and origin != null) ws.header(raw, "cookie") else null) orelse return r.answer(401, json, "{\"error\":\"Authentication required\"}", "WWW-Authenticate: Bearer\r\n");
        if (eq(path, "/api/session")) {
            if (app.tls == null or user.name.len == 0) return r.statusOnly(404);
            if (h.method != .POST and h.method != .DELETE) return r.statusOnly(405);
            if (user.session != null and h.method == .POST) return r.statusOnly(403);
            const cookie = app.access.setCookie(r.a, user, h.method == .DELETE) catch return r.statusOnly(503);
            return r.answer(204, json, "", cookie);
        }
        if (!app.cache.rpc) return r.answer(404, json, "{\"error\":\"Unknown method\"}", "");
        if (eq(path, "/api/ws")) {
            if (h.method != .GET) return r.statusOnly(405);
            return r.upgrade(raw, user);
        }
        const stream = eq(path, "/api/rpc/stream");
        if (!stream and !eq(path, "/api/rpc")) return r.statusOnly(404);
        if (h.method != .POST) return r.statusOnly(405);
        const mime = h.content_type orelse return r.statusOnly(415);
        if (!std.ascii.eqlIgnoreCase(std.mem.trim(u8, mime[0 .. std.mem.findScalar(u8, mime, ';') orelse mime.len], " \t"), json)) return r.statusOnly(415);
        try r.call(r.a, user, body, stream, false);
    }
    fn upgrade(r: *Request, raw: S, user: access.User) !void {
        const key = ws.header(raw, "Sec-WebSocket-Key") orelse return r.statusOnly(400);
        if (!std.ascii.eqlIgnoreCase(ws.header(raw, "upgrade") orelse "", "websocket") or !eq(ws.header(raw, "Sec-WebSocket-Version") orelse "", "13") or key.len != 24) return r.statusOnly(400);
        var keys: [16]u8 = undefined;
        if ((std.base64.standard.Decoder.calcSizeForSlice(key) catch 0) != 16) return r.statusOnly(400);
        std.base64.standard.Decoder.decode(&keys, key) catch return r.statusOnly(400);
        var tokens = std.mem.tokenizeAny(u8, ws.header(raw, "connection") orelse "", ", ");
        while (tokens.next()) |t| {
            if (std.ascii.eqlIgnoreCase(t, "upgrade")) break;
        } else return r.statusOnly(400);
        r.keep = false;
        try r.sock.send(try std.fmt.allocPrint(r.a, "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {s}\r\n\r\n", .{ws.acceptKey(key)}), os.zv_now() + 5000);
        var arena = std.heap.ArenaAllocator.init(std.heap.c_allocator);
        defer arena.deinit();
        while (os.zv_stop() == 0) {
            _ = arena.reset(.{ .retain_with_limit = 65536 });
            const a = arena.allocator();
            const end = os.zv_now() + 60000;
            var buf: [8]u8 = undefined;
            try r.sock.read(buf[0..2], end);
            if (buf[0] & 0xf0 != 128 or buf[1] & 128 == 0) break;
            const op = buf[0] & 15;
            var n: u64 = buf[1] & 127;
            if (n == 126) {
                try r.sock.read(buf[0..2], end);
                n = std.mem.readInt(u16, buf[0..2], .big);
            } else if (n == 127) {
                try r.sock.read(&buf, end);
                n = std.mem.readInt(u64, &buf, .big);
            }
            if (n > limit or (op >= 8 and n > 125)) break;
            try r.sock.read(buf[0..4], end);
            const msg = try a.alloc(u8, @intCast(n));
            try r.sock.read(msg, end);
            for (msg, 0..) |*ch, i| ch.* ^= buf[i % 4];
            if (op == 9) {
                try r.frame(10, msg);
                continue;
            }
            if (op == 10) continue;
            if (op != 1 or !r.app.access.admit(r.peer) or !r.app.access.valid(user)) break;
            try r.call(a, user, msg, false, true);
        }
        try r.frame(8, "");
    }
    fn frame(r: *Request, op: u8, data: S) !void {
        var buf: [10]u8 = undefined;
        buf[0] = 128 | op;
        const n: usize = if (data.len < 126) 2 else if (data.len < 65536) 4 else 10;
        if (n == 2) buf[1] = @intCast(data.len) else if (n == 4) {
            buf[1] = 126;
            std.mem.writeInt(u16, buf[2..4], @intCast(data.len), .big);
        } else {
            buf[1] = 127;
            std.mem.writeInt(u64, buf[2..10], data.len, .big);
        }
        const end = os.zv_now() + 5000;
        try r.sock.send(buf[0..n], end);
        try r.sock.send(data, end);
    }
    fn call(r: *Request, a: A, user: access.User, body: S, stream: bool, socket: bool) !void {
        var sink = Sink{ .request = r, .socket = socket };
        const Call = struct { method: S, params: ?std.json.Value = null, stream: bool = false, id: std.json.Value = .null };
        // Bound recursive serialization, including arbitrary nested params.
        var depth: usize = 0;
        var quoted = false;
        var escape = false;
        for (body) |ch| {
            if (escape) {
                escape = false;
                continue;
            }
            if (quoted and ch == '\\') {
                escape = true;
                continue;
            }
            if (ch == '"') {
                quoted = !quoted;
                continue;
            }
            if (quoted) continue;
            if (ch == '[' or ch == '{') {
                depth += 1;
                if (depth > 128) return sink.invalid();
            }
            if (ch == ']' or ch == '}') depth -|= 1;
        }
        const call_data = std.json.parseFromSliceLeaky(Call, a, body, .{ .parse_numbers = false }) catch return sink.invalid();
        if (socket) {
            if (call_data.id != .string and call_data.id != .number_string and call_data.id != .integer) return sink.invalid();
            sink.id = try std.json.Stringify.valueAlloc(a, call_data.id, .{});
        } else if (!stream and call_data.stream) return sink.invalid();
        if (call_data.method.len == 0 or !os.has(r.app.options.allow, call_data.method)) return sink.emit(404, "{\"error\":\"Unknown method\"}", true);
        sink.stream = stream or call_data.stream;
        const line = try std.json.Stringify.valueAlloc(a, .{ .method = call_data.method, .params = call_data.params orelse std.json.Value{ .array = std.json.Array.init(a) }, .stream = sink.stream, .principal = user.name }, .{});
        const end = os.zv_now() + r.app.options.timeout;
        r.app.pool.exchange(os.has(r.app.options.serial, call_data.method), sink.stream, try std.mem.concat(a, u8, &.{ line, "\n" }), end, &sink) catch |err| {
            switch (err) {
                error.Timeout => try sink.emit(504, "{\"error\":\"RPC timeout\"}", true),
                error.Busy => try sink.emit(503, "{\"error\":\"Server busy\"}", true),
                else => try sink.emit(502, "{\"error\":\"Worker unavailable\"}", true),
            }
        };
    }
};
const Sink = struct {
    request: *Request,
    socket: bool,
    stream: bool = false,
    started: bool = false,
    id: S = "null",
    fn invalid(self: *Sink) !void {
        return self.emit(400, "{\"error\":\"Invalid RPC request\"}", true);
    }
    pub fn emit(self: *Sink, status: u16, data: S, done: bool) !void {
        const r = self.request;
        if (self.socket) {
            const buf = try std.mem.concat(std.heap.c_allocator, u8, &.{ "{\"id\":", self.id, ",", data[1..] });
            defer std.heap.c_allocator.free(buf);
            return r.frame(1, buf);
        }
        if (!self.stream or (!self.started and status >= 502)) return r.answer(status, json, data, "");
        const end = os.zv_now() + 5000;
        if (!self.started) {
            try r.sock.send("HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\nTransfer-Encoding: chunked\r\nX-Content-Type-Options: nosniff\r\n\r\n", end);
            self.started = true;
        }
        var buf: [40]u8 = undefined;
        try r.sock.send(try std.fmt.bufPrint(&buf, "{x}\r\ndata: ", .{data.len + 8}), end);
        try r.sock.send(data, end);
        try r.sock.send(if (done) "\n\n\r\n0\r\n\r\n" else "\n\n\r\n", end);
    }
};
