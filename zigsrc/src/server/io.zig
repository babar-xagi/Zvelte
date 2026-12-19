const std = @import("std");
pub const S = []const u8;
pub const A = std.mem.Allocator;
pub const Tls = ?*anyopaque;
pub extern fn zv_now() i64;
pub extern fn zv_stop() c_int;
pub extern fn zv_lock() void;
pub extern fn zv_unlock() void;
pub extern fn zv_notify() void;
pub extern fn zv_wait(end: i64) void;
pub extern fn zv_listen(ip: [*:0]const u8, port: *u16, restricted: c_int) c_int;
pub extern fn zv_accept(fd: c_int, peer: *[16]u8) c_int;
pub extern fn zv_ip(ip: [*:0]const u8) c_int;
pub extern fn zv_tls(cert: [*:0]const u8, key: [*:0]const u8) Tls;
pub extern fn zv_handshake(ctx: Tls, fd: c_int) Tls;
pub extern fn zv_close(tls: Tls, fd: c_int) void;
pub extern fn zv_worker(argv: [*]const ?[*:0]const u8, cwd: [*:0]const u8, pid: *c_int) c_int;
pub extern fn zv_reap(pid: c_int) void;
pub extern fn CRYPTO_memcmp(a: [*]const u8, b: [*]const u8, n: usize) c_int;
pub extern fn RAND_bytes(buf: [*]u8, n: c_int) c_int;
extern fn zv_io(tls: Tls, fd: c_int, writing: c_int, data: [*]const u8, len: c_int, end: i64) c_int;
pub fn eq(a: S, b: S) bool {
    return std.mem.eql(u8, a, b);
}
pub fn has(list: S, name: S) bool {
    var it = std.mem.splitScalar(u8, list, ',');
    while (it.next()) |x| if (eq(x, name)) return true;
    return false;
}
pub const Socket = struct {
    fd: c_int = -1,
    tls: Tls = null,
    buf: [16384]u8 = undefined,
    pos: usize = 0,
    len: usize = 0,
    pub fn close(self: *Socket) void {
        if (self.fd >= 0) zv_close(self.tls, self.fd);
        self.* = .{};
    }
    fn transfer(self: *Socket, writing: bool, data: S, end: i64) !usize {
        const n = zv_io(self.tls, self.fd, @intFromBool(writing), data.ptr, @intCast(data.len), end);
        if (n == -2) return error.Timeout;
        if (n <= 0) return error.Disconnected;
        return @intCast(n);
    }
    pub fn send(self: *Socket, data: S, end: i64) !void {
        var i: usize = 0;
        while (i < data.len) i += try self.transfer(true, data[i..], end);
    }
    fn fill(self: *Socket, end: i64) !void {
        if (self.pos == self.len) {
            self.pos = 0;
            self.len = try self.transfer(false, &self.buf, end);
        }
    }
    pub fn read(self: *Socket, dst: []u8, end: i64) !void {
        var i: usize = 0;
        while (i < dst.len) {
            try self.fill(end);
            const n = @min(self.len - self.pos, dst.len - i);
            @memcpy(dst[i..][0..n], self.buf[self.pos..][0..n]);
            self.pos += n;
            i += n;
        }
    }
    pub fn until(self: *Socket, a: A, comptime delim: S, limit: usize, end: i64) !S {
        var list: std.ArrayList(u8) = .empty;
        while (true) {
            try self.fill(end);
            const rest = self.buf[self.pos..self.len];
            const n = if (std.mem.findScalar(u8, rest, delim[delim.len - 1])) |i| i + 1 else rest.len;
            if (list.items.len + n > limit) return error.TooLarge;
            try list.appendSlice(a, rest[0..n]);
            self.pos += n;
            if (std.mem.endsWith(u8, list.items, delim)) return list.items;
        }
    }
};
