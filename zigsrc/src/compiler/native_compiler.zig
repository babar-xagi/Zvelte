const std = @import("std");
const Io = std.Io;
const builtin = @import("builtin");

pub const NativeParam = struct {
    name: []const u8,
    type_name: []const u8,
};

pub const NativeFunction = struct {
    name: []const u8,
    params: []const NativeParam,
    return_type: []const u8,
};

fn trimAscii(s: []const u8) []const u8 {
    return std.mem.trim(u8, s, " \t\r\n");
}

pub fn parseExportedFunctions(alloc: std.mem.Allocator, code: []const u8) ![]const NativeFunction {
    var funcs: std.ArrayList(NativeFunction) = .empty;
    var lines = std.mem.splitScalar(u8, code, '\n');

    while (lines.next()) |raw_line| {
        const line = trimAscii(raw_line);
        if (std.mem.startsWith(u8, line, "//") or std.mem.startsWith(u8, line, "/*")) continue;
        if (std.mem.find(u8, line, "extern \"C\" fn ") == null and
            std.mem.find(u8, line, "extern fn ") == null)
        {
            continue;
        }

        const fn_pos = (std.mem.find(u8, line, "fn ") orelse continue) + 3;
        const after_fn = line[fn_pos..];
        const paren_open = std.mem.findScalar(u8, after_fn, '(') orelse continue;
        const fn_name = trimAscii(after_fn[0..paren_open]);
        const paren_close = std.mem.findScalar(u8, after_fn, ')') orelse continue;
        const params_str = after_fn[paren_open + 1 .. paren_close];

        var params: std.ArrayList(NativeParam) = .empty;
        var pit = std.mem.splitScalar(u8, params_str, ',');
        while (pit.next()) |chunk| {
            const p_trim = trimAscii(chunk);
            if (p_trim.len == 0) continue;
            if (std.mem.findScalar(u8, p_trim, ':')) |colon_idx| {
                try params.append(alloc, .{
                    .name = trimAscii(p_trim[0..colon_idx]),
                    .type_name = trimAscii(p_trim[colon_idx + 1 ..]),
                });
            }
        }

        const after_paren = after_fn[paren_close + 1 ..];
        var ret_type: []const u8 = "void";
        if (std.mem.find(u8, after_paren, "->")) |arrow_idx| {
            const after_arrow = trimAscii(after_paren[arrow_idx + 2 ..]);
            if (std.mem.findScalar(u8, after_arrow, '{')) |bi| {
                ret_type = trimAscii(after_arrow[0..bi]);
            } else {
                ret_type = after_arrow;
            }
        } else if (std.mem.findScalar(u8, after_paren, '{')) |bi| {
            const mid = trimAscii(after_paren[0..bi]);
            if (mid.len > 0) ret_type = mid;
        }

        try funcs.append(alloc, .{
            .name = fn_name,
            .params = params.items,
            .return_type = if (ret_type.len == 0 or std.mem.eql(u8, ret_type, "()")) "void" else ret_type,
        });
    }

    return funcs.items;
}

pub fn generateCtypesBindings(alloc: std.mem.Allocator, funcs: []const NativeFunction) ![]const u8 {
    var out: std.ArrayList(u8) = .empty;
    try out.appendSlice(alloc,
        \\# === Zvelte Native Rust C-ABI ctypes Loader ===
        \\import ctypes
        \\import os
        \\import sys
        \\
        \\_native_lib = None
        \\_lib_names = ["libnative.so", "libnative.dylib", "native.dll"]
        \\for _name in _lib_names:
        \\    _candidate = os.path.join(os.path.dirname(__file__), _name)
        \\    if os.path.exists(_candidate):
        \\        try:
        \\            _native_lib = ctypes.CDLL(_candidate)
        \\            break
        \\        except Exception:
        \\            pass
        \\
        \\def _get_ctypes_type(t_name):
        \\    m = {
        \\        "i32": ctypes.c_int32,
        \\        "i64": ctypes.c_int64,
        \\        "isize": ctypes.c_ssize_t,
        \\        "u32": ctypes.c_uint32,
        \\        "u64": ctypes.c_uint64,
        \\        "usize": ctypes.c_size_t,
        \\        "f32": ctypes.c_float,
        \\        "f64": ctypes.c_double,
        \\        "bool": ctypes.c_bool,
        \\        "*const c_char": ctypes.c_char_p,
        \\        "*mut c_char": ctypes.c_char_p,
        \\        "*const i8": ctypes.c_char_p,
        \\        "*const u8": ctypes.c_char_p,
        \\        "&str": ctypes.c_char_p,
        \\        "String": ctypes.c_char_p,
        \\        "c_str": ctypes.c_char_p,
        \\        "void": None,
        \\    }
        \\    return m.get(t_name, ctypes.c_int32)
        \\
    );

    for (funcs) |f| {
        const name = f.name;
        var argtypes: std.ArrayList(u8) = .empty;
        for (f.params, 0..) |p, idx| {
            if (idx > 0) try argtypes.appendSlice(alloc, ", ");
            try argtypes.appendSlice(alloc, try std.fmt.allocPrint(alloc, "_get_ctypes_type(\"{s}\")", .{p.type_name}));
        }

        const block = try std.fmt.allocPrint(alloc,
            \\
            \\if _native_lib and hasattr(_native_lib, "{s}"):
            \\    _func_{s} = getattr(_native_lib, "{s}")
            \\    _func_{s}.argtypes = [{s}]
            \\    _func_{s}.restype = _get_ctypes_type("{s}")
            \\    def {s}(*args):
            \\        c_args = []
            \\        for i, a in enumerate(args):
            \\            if i < len(_func_{s}.argtypes) and _func_{s}.argtypes[i] in (ctypes.c_int32, ctypes.c_int64, ctypes.c_uint32, ctypes.c_uint64, ctypes.c_size_t, ctypes.c_ssize_t):
            \\                c_args.append(int(a))
            \\            elif i < len(_func_{s}.argtypes) and _func_{s}.argtypes[i] in (ctypes.c_float, ctypes.c_double):
            \\                c_args.append(float(a))
            \\            elif isinstance(a, str) and i < len(_func_{s}.argtypes) and _func_{s}.argtypes[i] is ctypes.c_char_p:
            \\                c_args.append(a.encode("utf-8"))
            \\            else:
            \\                c_args.append(a)
            \\        result = _func_{s}(*c_args)
            \\        return result.decode("utf-8", errors="replace") if isinstance(result, bytes) else result
            \\else:
            \\    def {s}(*args):
            \\        raise RuntimeError("Native function '{s}' not available (libnative.so not loaded)")
            \\
        , .{ name, name, name, name, argtypes.items, name, f.return_type, name, name, name, name, name, name, name, name, name, name });
        try out.appendSlice(alloc, block);
    }

    return out.items;
}

pub var rustc_path: ?[]const u8 = null;
pub fn resolveRustcCmd(_: std.mem.Allocator, _: Io) []const u8 {
    return rustc_path orelse "rustc";
}

pub fn compileNativeLibrary(alloc: std.mem.Allocator, io: Io, out_dir_path: []const u8, code: []const u8) !usize {
    const cwd = Io.Dir.cwd();
    const native_src_path = try Io.Dir.path.join(alloc, &.{ out_dir_path, "native.rs" });
    try cwd.writeFile(io, .{ .sub_path = native_src_path, .data = code });

    const lib_name = switch (builtin.os.tag) {
        .windows => "native.dll",
        .macos => "libnative.dylib",
        else => "libnative.so",
    };

    var out_dir = try cwd.openDir(io, out_dir_path, .{});
    defer out_dir.close(io);

    const rustc_cmd = resolveRustcCmd(alloc, io);
    const res = try std.process.run(alloc, io, .{
        .argv = &.{ rustc_cmd, "--crate-type", "cdylib", "-O", "native.rs", "-o", lib_name },
        .cwd = .{ .dir = out_dir },
    });
    switch (res.term) {
        .exited => |code_val| if (code_val != 0) return error.RustcFailed,
        else => return error.RustcFailed,
    }
    const st = try out_dir.statFile(io, lib_name, .{});
    return @intCast(st.size);
}

test "parseExportedFunctions and ctypes" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    const funcs = try parseExportedFunctions(alloc,
        \\#[no_mangle]
        \\pub extern "C" fn add_nums(a: i32, b: i32) -> i32 { a + b }
    );
    try std.testing.expectEqual(@as(usize, 1), funcs.len);
    try std.testing.expectEqualStrings("add_nums", funcs[0].name);
    const py = try generateCtypesBindings(alloc, funcs);
    try std.testing.expect(std.mem.find(u8, py, "_func_add_nums.argtypes") != null);
}
