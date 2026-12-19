const std = @import("std");
const os = @import("io.zig");
const A = os.A;
const S = os.S;
const Worker = struct {
    socket: os.Socket = .{},
    pid: c_int = 0,
    busy: bool = false,
    fn stop(self: *Worker) void {
        self.socket.close();
        os.zv_reap(self.pid);
        self.pid = 0;
    }
    fn start(self: *Worker, p: *Pool) void {
        self.spawn(p) catch {
            self.stop();
        };
    }
    fn spawn(self: *Worker, p: *Pool) !void {
        self.socket.fd = os.zv_worker(p.args, p.root, &self.pid);
        if (self.socket.fd < 0) return error.SpawnFailed;
        errdefer self.stop();
        var tmp = std.heap.ArenaAllocator.init(std.heap.c_allocator);
        defer tmp.deinit();
        const line = try self.socket.until(tmp.allocator(), "\n", 128, os.zv_now() + 10000);
        if (!os.eq(line, "{\"ready\":true}\n")) return error.WorkerFailed;
    }
};
const Waiter = struct { serial: bool };
pub const Pool = struct {
    workers: []Worker = &.{},
    queue: [256]*Waiter = undefined,
    count: usize = 0,
    writing: bool = false,
    alive: usize = 0,
    root: [*:0]const u8 = undefined,
    args: [*]const ?[*:0]const u8 = undefined,
    pub fn init(self: *Pool, a: A, root: S, python: S, path: S, allowed: S, n: usize) !void {
        if (allowed.len == 0) return error.PleaseSpecifyAllow;
        self.root = try a.dupeSentinel(u8, root, 0);
        var args: std.ArrayList(?[*:0]const u8) = .empty;
        try args.appendSlice(a, &.{ try a.dupeSentinel(u8, python, 0), "-u", try a.dupeSentinel(u8, path, 0), "--zvelte-serve" });
        var names = std.mem.splitScalar(u8, allowed, ',');
        while (names.next()) |name| try args.append(a, try a.dupeSentinel(u8, name, 0));
        try args.append(a, null);
        self.args = args.items.ptr;
        self.workers = try a.alloc(Worker, n);
        for (self.workers) |*w| w.* = .{};
        errdefer self.deinit();
        var threads: [32]std.Thread = undefined;
        var started: usize = 0;
        {
            defer for (threads[0..started]) |t| t.join();
            for (self.workers) |*w| {
                threads[started] = try std.Thread.spawn(.{}, Worker.start, .{ w, self });
                started += 1;
            }
        }
        for (self.workers) |w| if (w.socket.fd < 0) return error.InvalidWorker;
        self.alive = n;
    }
    pub fn deinit(self: *Pool) void {
        for (self.workers) |*w| w.stop();
    }
    pub fn ready(self: *Pool) bool {
        os.zv_lock();
        defer os.zv_unlock();
        return self.workers.len == 0 or self.alive != 0;
    }
    // Select the oldest eligible job. A queued writer never holds a Python worker.
    fn acquire(self: *Pool, serial: bool, end: i64) !*Worker {
        os.zv_lock();
        defer os.zv_unlock();
        if (self.count >= self.workers.len * 4) return error.Busy;
        var waiter = Waiter{ .serial = serial };
        self.queue[self.count] = &waiter;
        self.count += 1;
        defer {
            const idx = std.mem.findScalar(*Waiter, self.queue[0..self.count], &waiter).?;
            self.count -= 1;
            std.mem.copyForwards(*Waiter, self.queue[idx..self.count], self.queue[idx + 1 .. self.count + 1]);
            os.zv_notify();
        }
        while (os.zv_now() < end) {
            for (self.queue[0..self.count]) |q| {
                if (q.serial and self.writing) continue;
                if (q == &waiter) {
                    for (self.workers) |*w| if (!w.busy) {
                        if (serial) self.writing = true;
                        w.busy = true;
                        return w;
                    };
                }
                break;
            }
            os.zv_wait(end);
        }
        return error.Timeout;
    }
    pub fn exchange(self: *Pool, serial: bool, stream: bool, line: S, end: i64, sink: anytype) !void {
        const w = try self.acquire(serial, end);
        var ok = false;
        var counted = w.socket.fd >= 0;
        defer {
            if (!ok) {
                os.zv_lock();
                if (counted) self.alive -= 1;
                os.zv_unlock();
                w.stop();
                w.spawn(self) catch {};
                os.zv_lock();
                if (w.socket.fd >= 0) self.alive += 1;
                os.zv_unlock();
            }
            os.zv_lock();
            w.busy = false;
            if (serial) self.writing = false;
            os.zv_notify();
            os.zv_unlock();
        }
        // Only one call per socket. Never replay an interrupted request.
        if (w.socket.fd < 0) {
            try w.spawn(self);
            counted = true;
            os.zv_lock();
            self.alive += 1;
            os.zv_unlock();
        }
        try w.socket.send(line, end);
        var arena = std.heap.ArenaAllocator.init(std.heap.c_allocator);
        defer arena.deinit();
        var left: usize = 16 * 1024 * 1024;
        while (true) {
            _ = arena.reset(.retain_capacity);
            const frame = try w.socket.until(arena.allocator(), "\n", 1024 * 1024 + 1, end);
            if (frame.len > left) return error.TooLarge;
            left -= frame.len;
            const body = frame[0 .. frame.len - 1];
            const fail = std.mem.startsWith(u8, body, "{\"error\":");
            const done = fail or if (stream) os.eq(body, "{\"done\":true}") else std.mem.startsWith(u8, body, "{\"result\":");
            if (!done and !(stream and std.mem.startsWith(u8, body, "{\"chunk\":"))) return error.InvalidResponse;
            if (done) ok = true;
            try sink.emit(if (fail) 500 else 200, if (fail) "{\"error\":\"RPC failed\"}" else body, done);
            if (done) return;
        }
    }
};
