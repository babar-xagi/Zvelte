const std = @import("std");

pub fn build(b: *std.Build) void {
    const target = b.standardTargetOptions(.{});
    const optimize = b.standardOptimizeOption(.{});
    const strip = b.option(bool, "strip", "Strip debug symbols");

    const mod = b.addModule("zvelte", .{
        .root_source_file = b.path("src/root.zig"),
        .target = target,
        .optimize = optimize,
        .strip = strip,
    });

    mod.link_libc = true;
    mod.linkSystemLibrary("python3-embed", .{ .use_pkg_config = .force });
    mod.addCSourceFile(.{ .file = b.path("src/source/pyast.c"), .flags = &.{ "-std=c11", "-Wall" } });

    const exe = b.addExecutable(.{
        .name = "zvelte",
        .root_module = b.createModule(.{
            .root_source_file = b.path("src/main.zig"),
            .target = target,
            .optimize = optimize,
            .strip = strip,
            .imports = &.{
                .{ .name = "zvelte", .module = mod },
            },
        }),
    });

    if (target.result.os.tag == .linux) {
        mod.link_libc = true;
        mod.linkSystemLibrary("ssl", .{});
        mod.linkSystemLibrary("crypto", .{});
        mod.addCSourceFile(.{ .file = b.path("src/server/platform.c"), .flags = &.{ "-std=c11", "-Wall" } });
    }
    b.installArtifact(exe);

    const run_cmd = b.addRunArtifact(exe);
    run_cmd.step.dependOn(b.getInstallStep());
    run_cmd.addPassthruArgs();

    const run_step = b.step("run", "Run the Zvelte CLI (Zig)");
    run_step.dependOn(&run_cmd.step);

    const mod_tests = b.addTest(.{
        .root_module = mod,
    });
    const run_mod_tests = b.addRunArtifact(mod_tests);

    const exe_tests = b.addTest(.{
        .root_module = exe.root_module,
    });
    const run_exe_tests = b.addRunArtifact(exe_tests);

    const test_step = b.step("test", "Run Zvelte Zig tests");
    test_step.dependOn(&run_mod_tests.step);
    test_step.dependOn(&run_exe_tests.step);
}
