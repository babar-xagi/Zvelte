const std = @import("std");
const Io = std.Io;
const Stream = Io.net.Stream;
const S = []const u8;
pub fn acceptKey(key: S) [28]u8 {
    var hash = std.crypto.hash.Sha1.init(.{});
    hash.update(key);
    hash.update("258EAFA5-E914-47DA-95CA-C5AB0DC85B11");
    var digest: [20]u8 = undefined;
    hash.final(&digest);
    var out: [28]u8 = undefined;
    _ = std.base64.standard.Encoder.encode(&out, &digest);
    return out;
}
pub fn header(req: S, name: S) ?S {
    var lines = std.mem.tokenizeAny(u8, req, "\r\n");
    while (lines.next()) |line| {
        const i = std.mem.findScalar(u8, line, ':') orelse continue;
        if (std.ascii.eqlIgnoreCase(name, line[0..i])) return std.mem.trim(u8, line[i + 1 ..], " \t");
    }
    return null;
}
fn exact(io: Io, stream: *Stream, buf: []u8) !void {
    var i: usize = 0;
    while (i < buf.len) {
        var parts = [1][]u8{buf[i..]};
        const n = try stream.read(io, &parts);
        if (n == 0) return error.EndOfStream;
        i += n;
    }
}
pub fn read(a: std.mem.Allocator, io: Io, stream: *Stream) !struct { op: u8, payload: S } {
    var buf: [8]u8 = undefined;
    try exact(io, stream, buf[0..2]);
    if (buf[0] & 0xf0 != 0x80 or buf[1] & 0x80 == 0) return error.BadFrame;
    const op = buf[0] & 15;
    var size: u64 = buf[1] & 127;
    if (size == 126) {
        try exact(io, stream, buf[0..2]);
        size = std.mem.readInt(u16, buf[0..2], .big);
    } else if (size == 127) {
        try exact(io, stream, &buf);
        size = std.mem.readInt(u64, &buf, .big);
    }
    if (size > 16 * 1024 * 1024 or (op >= 8 and size > 125)) return error.FrameTooLarge;
    try exact(io, stream, buf[0..4]);
    const payload = try a.alloc(u8, @intCast(size));
    try exact(io, stream, payload);
    for (payload, 0..) |*c, i| c.* ^= buf[i % 4];
    return .{ .op = op, .payload = payload };
}
pub fn send(io: Io, stream: *Stream, op: u8, data: S) !void {
    var buf: [4096]u8 = undefined;
    var w = Stream.Writer.init(stream.*, io, &buf);
    const out = &w.interface;
    try out.writeByte(128 | op);
    if (data.len < 126) try out.writeByte(@intCast(data.len)) else if (data.len <= 65535) {
        try out.writeByte(126);
        try out.writeInt(u16, @intCast(data.len), .big);
    } else {
        try out.writeByte(127);
        try out.writeInt(u64, data.len, .big);
    }
    try out.writeAll(data);
    try out.flush();
}
test "RFC 6455 accept key" {
    try std.testing.expectEqualStrings("s3pPLMBiTxaQ9kYGzzhZRbK+xOo=", &acceptKey("dGhlIHNhbXBsZSBub25jZQ=="));
}
