const std = @import("std");
const os = @import("io.zig");
const S = os.S;
const A = os.A;
const html = "text/html; charset=utf-8";
const Asset = struct { data: S, compressed: ?S, mime: S, immutable: bool };
pub const Cache = struct {
    root: S,
    files: std.StringHashMapUnmanaged(Asset) = .empty,
    rpc: bool = false,
    history: bool = false,
    budget: usize = 128 * 1024 * 1024,
    fn add(self: *Cache, a: A, io: std.Io, name: S, mime: S, immutable: bool) !void {
        const cwd = std.Io.Dir.cwd();
        const path = try cwd.realPathFileAlloc(io, try std.Io.Dir.path.join(a, &.{ self.root, name }), a);
        if (!std.mem.startsWith(u8, path, self.root) or path.len <= self.root.len or path[self.root.len] != '/') return error.InvalidAsset;
        const data = try cwd.readFileAlloc(io, path, a, .limited(self.budget));
        self.budget -= data.len;
        var zipped = try std.Io.Writer.Allocating.initCapacity(std.heap.c_allocator, 4096);
        defer zipped.deinit();
        var scratch: [std.compress.flate.max_window_len]u8 = undefined;
        var compressor = try std.compress.flate.Compress.init(&zipped.writer, &scratch, .gzip, .default);
        try compressor.writer.writeAll(data);
        try compressor.finish();
        const raw = zipped.written();
        var compressed: ?S = null;
        if (raw.len < data.len) {
            if (raw.len > self.budget) return error.AssetCacheFull;
            self.budget -= raw.len;
            compressed = try a.dupe(u8, raw);
        }
        try self.files.put(a, try std.mem.concat(a, u8, &.{ "/", name }), .{ .data = data, .compressed = compressed, .mime = mime, .immutable = immutable });
    }
    pub fn load(a: A, io: std.Io, dir: S, config: anytype) !Cache {
        const cwd = std.Io.Dir.cwd();
        var c = Cache{ .root = try cwd.realPathFileAlloc(io, dir, a) };
        const meta = try cwd.readFileAlloc(io, try std.Io.Dir.path.join(a, &.{ dir, ".zvelte-build" }), a, .limited(1024));
        var lines = std.mem.tokenizeScalar(u8, meta, '\n');
        if (!os.eq(lines.next() orelse "", "zvelte-v1")) return error.BadManifest;
        const js = lines.next() orelse return error.BadManifest;
        const hashed = !os.eq(js, "app.js");
        if (hashed) {
            if (js.len != 15 or !std.mem.startsWith(u8, js, "app.") or !std.mem.endsWith(u8, js, ".js")) return error.InvalidBundle;
            for (js[4..12]) |x| if (!std.ascii.isHex(x)) return error.InvalidBundle;
        }
        var flags: [4]bool = undefined;
        for (&flags) |*flag| {
            const word = lines.next() orelse return error.BadManifest;
            flag.* = if (os.eq(word, "true")) true else if (os.eq(word, "false")) false else return error.BadManifest;
        }
        if (!flags[3] or lines.next() != null) return error.InvalidBuild;
        c.rpc = flags[0];
        c.history = flags[2] and os.eq(config.routing.mode, "history");
        try c.add(a, io, "index.html", html, false);
        try c.add(a, io, js, "text/javascript; charset=utf-8", hashed);
        if (flags[1]) try c.add(a, io, "app.wasm", "application/wasm", false);
        for (config.routing.prerender) |route| {
            const rel = std.mem.trim(u8, route, "/ ");
            if (rel.len == 0) continue;
            if (std.mem.find(u8, rel, "..") != null or std.mem.findAny(u8, rel, "\\:") != null) return error.InvalidRoute;
            try c.add(a, io, try std.mem.concat(a, u8, &.{ rel, "/index.html" }), html, false);
        }
        return c;
    }
    pub fn lookup(self: *const Cache, a: A, path: S) ?Asset {
        const rel = std.mem.trimEnd(u8, path, "/");
        if (self.files.get(rel)) |file| return file;
        if (std.mem.findAny(u8, rel, ".%\\") != null or std.mem.startsWith(u8, rel, "/__") or std.mem.startsWith(u8, rel, "/api/") or os.eq(rel, "/api")) return null;
        const name = std.mem.concat(a, u8, &.{ rel, "/index.html" }) catch return null;
        return self.files.get(name) orelse if (self.history) self.files.get("/index.html") else null;
    }
};
pub fn gzip(accept: S) bool {
    var enc = std.mem.splitScalar(u8, accept, ',');
    while (enc.next()) |v| {
        var parts = std.mem.splitScalar(u8, v, ';');
        if (!std.ascii.eqlIgnoreCase(std.mem.trim(u8, parts.next().?, " \t"), "gzip")) continue;
        while (parts.next()) |item| {
            const arg = std.mem.trim(u8, item, " \t");
            if (!std.mem.startsWith(u8, arg, "q=")) return false;
            const q = std.fmt.parseFloat(f32, arg[2..]) catch return false;
            if (!(q > 0 and q <= 1)) return false;
        }
        return true;
    }
    return false;
}
