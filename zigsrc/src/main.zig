const std = @import("std");
const zvelte = @import("zvelte");

pub fn main(init: std.process.Init) !void {
    var fast_arena = std.heap.ArenaAllocator.init(std.heap.page_allocator);
    defer fast_arena.deinit();
    const arena = fast_arena.allocator();
    const gpa = init.gpa;
    const args = try init.minimal.args.toSlice(arena);
    const io = init.io;
    zvelte.native_compiler.rustc_path = init.environ_map.get("RUSTC");
    zvelte.wasm_compiler.setEnvHints(
        init.environ_map.get("HOME"),
        init.environ_map.get("RUSTUP_HOME"),
        init.environ_map.get("PATH"),
    );

    zvelte.args.run(gpa, arena, io, args) catch |err| {
        std.debug.print("\x1b[31mError:\x1b[0m {s}\n", .{@errorName(err)});
        std.process.exit(1);
    };
}
