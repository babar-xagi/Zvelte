const std = @import("std");
const os = @import("io.zig");
const S = os.S;
const A = os.A;
const eq = os.eq;
const Bucket = struct { at: i64, tokens: f64 };
const Key = struct { name: S, token: S };
const Session = struct { name: S, expires: i64 };
const prefix = "__Host-zvelte=";
pub const User = struct { name: S = "", session: ?[64]u8 = null };
pub const Access = struct {
    keys: std.ArrayList(Key) = .empty,
    sessions: std.AutoHashMapUnmanaged([64]u8, Session) = .empty,
    buckets: std.AutoHashMapUnmanaged([16]u8, Bucket) = .empty,
    rate: f64 = 0,
    capacity: f64 = 0,
    pub fn load(self: *Access, a: A, raw: S) !void {
        var lines = std.mem.tokenizeAny(u8, raw, "\r\n");
        while (lines.next()) |line| {
            const i = std.mem.findScalar(u8, line, ':') orelse return error.InvalidCredential;
            const name = line[0..i];
            const token = line[i + 1 ..];
            if (name.len == 0 or name.len > 64 or token.len < 32 or token.len > 128 or self.keys.items.len >= 256) return error.InvalidCredential;
            for (name) |x| if (!std.ascii.isAlphanumeric(x) and x != '_' and x != '-' and x != '.') return error.InvalidCredential;
            for (token) |x| if (!std.ascii.isAlphanumeric(x) and x != '_' and x != '-') return error.InvalidCredential;
            for (self.keys.items) |k| if (eq(k.token, token)) return error.DuplicateCredential;
            try self.keys.append(a, .{ .name = name, .token = token });
        }
        if (self.keys.items.len == 0) return error.EmptyCredentials;
    }
    fn refill(self: *Access, b: Bucket, now: i64) f64 {
        return @min(self.capacity, b.tokens + @as(f64, @floatFromInt(now - b.at)) * self.rate / 1000.0);
    }
    pub fn admit(self: *Access, peer: [16]u8) bool {
        if (self.rate == 0) return true;
        os.zv_lock();
        defer os.zv_unlock();
        const now = os.zv_now();
        if (self.buckets.count() >= 16384 and !self.buckets.contains(peer)) {
            var it = self.buckets.iterator();
            for (0..32) |_| {
                const e = it.next() orelse break;
                if (self.refill(e.value_ptr.*, now) >= self.capacity) {
                    _ = self.buckets.remove(e.key_ptr.*);
                    break;
                }
            }
            if (self.buckets.count() >= 16384) return false;
        }
        const entry = self.buckets.getOrPut(std.heap.c_allocator, peer) catch return false;
        const b = entry.value_ptr;
        const replenished = if (entry.found_existing) self.refill(b.*, now) else self.capacity;
        b.* = .{ .at = now, .tokens = replenished };
        if (b.tokens < 1) return false;
        b.tokens -= 1;
        return true;
    }
    pub fn authenticate(self: *Access, auth: ?S, cookie: ?S) ?User {
        if (self.keys.items.len == 0) return .{};
        if (auth) |h| {
            if (h.len < 8 or !std.ascii.eqlIgnoreCase(h[0..7], "Bearer ")) return null;
            var found: ?User = null;
            for (self.keys.items) |k| {
                if (k.token.len == h.len - 7 and os.CRYPTO_memcmp(k.token.ptr, h[7..].ptr, k.token.len) == 0) found = .{ .name = k.name };
            }
            return found;
        }
        var cookies = std.mem.splitScalar(u8, cookie orelse return null, ';');
        while (cookies.next()) |c| {
            const item = std.mem.trim(u8, c, " \t");
            if (!std.mem.startsWith(u8, item, prefix) or item.len != prefix.len + 64) continue;
            const id = item[prefix.len..][0..64].*;
            os.zv_lock();
            defer os.zv_unlock();
            const s = self.sessions.get(id) orelse return null;
            if (s.expires <= os.zv_now()) return null;
            return .{ .name = s.name, .session = id };
        }
        return null;
    }
    pub fn valid(self: *Access, user: User) bool {
        const id = user.session orelse return true;
        os.zv_lock();
        defer os.zv_unlock();
        return (self.sessions.get(id) orelse return false).expires > os.zv_now();
    }
    pub fn setCookie(self: *Access, a: A, user: User, logout: bool) !S {
        os.zv_lock();
        defer os.zv_unlock();
        var id: [64]u8 = undefined;
        if (logout) {
            if (user.session) |sid| _ = self.sessions.remove(sid);
        } else {
            var random: [32]u8 = undefined;
            if (os.RAND_bytes(&random, 32) != 1) return error.NoEntropy;
            id = std.fmt.bytesToHex(random, .lower);
            const now = os.zv_now();
            if (self.sessions.count() >= 4096) {
                var it = self.sessions.iterator();
                while (it.next()) |s| if (s.value_ptr.expires <= now) {
                    _ = self.sessions.remove(s.key_ptr.*);
                };
                if (self.sessions.count() >= 4096) return error.Busy;
            }
            try self.sessions.put(std.heap.c_allocator, id, .{ .name = user.name, .expires = now + 3600000 });
        }
        return std.fmt.allocPrint(a, "Set-Cookie: " ++ prefix ++ "{s}; Path=/; Max-Age={d}; Secure; HttpOnly; SameSite=Strict\r\n", .{ if (logout) @as(S, "") else &id, @as(u16, if (logout) 0 else 3600) });
    }
};
pub fn originOk(a: A, expected: ?S, secure: bool, host: S, origin: S) bool {
    if (expected) |v| return eq(v, origin);
    const scheme: S = if (secure) "https://" else "http://";
    if (!std.mem.startsWith(u8, origin, scheme) or !eq(origin[scheme.len..], host)) return false;
    const ip = if (host.len > 0 and host[0] == '[') host[1 .. std.mem.findScalar(u8, host, ']') orelse return false] else host[0 .. std.mem.findScalar(u8, host, ':') orelse host.len];
    return eq(ip, "localhost") or os.zv_ip(a.dupeSentinel(u8, ip, 0) catch return false) == 1;
}
