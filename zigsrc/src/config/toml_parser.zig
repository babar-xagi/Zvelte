const std = @import("std");
const types = @import("types.zig");

pub const AppConfig = types.AppConfig;
pub const AppMode = types.AppMode;
pub const Renderer = types.Renderer;

pub const TomlError = error{
    MissingSection,
    MissingField,
    InvalidValue,
    OutOfMemory,
};

const Section = enum {
    none,
    project,
    app,
    toolchain,
    python,
    rust,
    dev,
    build,
    routing,
    ssr,
    tailwind,
    unocss,
    unocss_shortcuts,
    other,

    const map = std.StaticStringMap(Section).initComptime(.{
        .{ "project", .project },
        .{ "app", .app },
        .{ "toolchain", .toolchain },
        .{ "python", .python },
        .{ "rust", .rust },
        .{ "zig", .rust },
        .{ "dev", .dev },
        .{ "build", .build },
        .{ "routing", .routing },
        .{ "router", .routing },
        .{ "ssr", .ssr },
        .{ "tailwind", .tailwind },
        .{ "style", .tailwind },
        .{ "unocss", .unocss },
        .{ "unocss.shortcuts", .unocss_shortcuts },
        .{ "shortcuts", .unocss_shortcuts },
    });
};

fn trimAscii(s: []const u8) []const u8 {
    return std.mem.trim(u8, s, " \t\r\n");
}

fn stripTomlComment(val: []const u8) []const u8 {
    var in_double = false;
    var in_single = false;
    var prev_backslash = false;

    for (val, 0..) |ch, idx| {
        if (in_double) {
            if (prev_backslash) {
                prev_backslash = false;
            } else if (ch == '\\') {
                prev_backslash = true;
            } else if (ch == '"') {
                in_double = false;
            }
        } else if (in_single) {
            if (ch == '\'') {
                in_single = false;
            }
        } else if (ch == '"') {
            in_double = true;
        } else if (ch == '\'') {
            in_single = true;
        } else if (ch == '#') {
            return trimAscii(val[0..idx]);
        }
    }
    return trimAscii(val);
}

fn unquote(val: []const u8) []const u8 {
    if (val.len >= 2) {
        if ((val[0] == '"' and val[val.len - 1] == '"') or
            (val[0] == '\'' and val[val.len - 1] == '\''))
        {
            return val[1 .. val.len - 1];
        }
    }
    return val;
}

fn isValidDarkMode(s: []const u8) bool {
    return std.mem.eql(u8, s, "media") or std.mem.eql(u8, s, "class");
}

fn isValidEngineMode(s: []const u8) bool {
    return std.mem.eql(u8, s, "auto") or
        std.mem.eql(u8, s, "builtin") or
        std.mem.eql(u8, s, "cli") or
        std.mem.eql(u8, s, "off");
}

fn isValidPreset(s: []const u8) bool {
    return std.mem.eql(u8, s, "uno") or
        std.mem.eql(u8, s, "wind3") or
        std.mem.eql(u8, s, "wind4") or
        std.mem.eql(u8, s, "mini");
}

/// Zero-copy TOML parser: all slices in the returned AppConfig borrow from `source`.
pub fn parseAppToml(alloc: std.mem.Allocator, source: []const u8) TomlError!AppConfig {
    var cfg = AppConfig{};
    var section: Section = .none;

    var lines = std.mem.splitScalar(u8, source, '\n');
    while (lines.next()) |raw_line| {
        const line = trimAscii(raw_line);
        if (line.len == 0 or line[0] == '#') continue;

        if (line[0] == '[' and line[line.len - 1] == ']') {
            const sec_name = trimAscii(line[1 .. line.len - 1]);
            section = Section.map.get(sec_name) orelse .other;
            if (section == .tailwind) {
                cfg.tailwind.explicit = true;
            } else if (section == .unocss or section == .unocss_shortcuts) {
                cfg.unocss.explicit = true;
            }
            continue;
        }

        const eq_idx = std.mem.findScalar(u8, line, '=') orelse continue;
        const key = trimAscii(line[0..eq_idx]);
        const val_str = stripTomlComment(trimAscii(line[eq_idx + 1 ..]));
        const val = unquote(val_str);

        switch (section) {
            .project => {
                if (std.mem.eql(u8, key, "name")) cfg.project.name = val else if (std.mem.eql(u8, key, "version")) cfg.project.version = val else if (std.mem.eql(u8, key, "entry")) cfg.project.entry = val;
            },
            .app => {
                if (std.mem.eql(u8, key, "target")) {
                    cfg.app.target = val;
                } else if (std.mem.eql(u8, key, "mode")) {
                    cfg.app.mode = AppMode.fromStr(val) orelse return TomlError.InvalidValue;
                } else if (std.mem.eql(u8, key, "renderer")) {
                    cfg.app.renderer = Renderer.fromStr(val) orelse return TomlError.InvalidValue;
                } else if (std.mem.eql(u8, key, "strict")) {
                    cfg.app.strict = std.mem.eql(u8, val, "true");
                }
            },
            .toolchain => {
                if (std.mem.eql(u8, key, "rust") or std.mem.eql(u8, key, "zig")) {
                    cfg.toolchain.rust = val;
                } else if (std.mem.eql(u8, key, "python")) {
                    cfg.toolchain.python = val;
                }
            },
            .python => {
                if (std.mem.eql(u8, key, "enabled")) {
                    cfg.python.enabled = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "executable")) {
                    cfg.python.executable = val;
                } else if (std.mem.eql(u8, key, "execution")) {
                    cfg.python.execution = val;
                } else if (std.mem.eql(u8, key, "version")) {
                    cfg.toolchain.python = val;
                } else if (std.mem.eql(u8, key, "rust_acceleration") or std.mem.eql(u8, key, "zig_acceleration")) {
                    cfg.python.rust_acceleration = std.mem.eql(u8, val, "true");
                }
            },
            .rust => {
                if (std.mem.eql(u8, key, "enabled")) {
                    cfg.rust.enabled = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "executable")) {
                    cfg.rust.executable = val;
                } else if (std.mem.eql(u8, key, "native_modules")) {
                    cfg.rust.native_modules = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "wasm_modules")) {
                    cfg.rust.wasm_modules = std.mem.eql(u8, val, "true");
                }
            },
            .dev => {
                if (std.mem.eql(u8, key, "host")) {
                    cfg.dev.host = val;
                } else if (std.mem.eql(u8, key, "port")) {
                    cfg.dev.port = std.fmt.parseInt(u16, val, 10) catch return TomlError.InvalidValue;
                } else if (std.mem.eql(u8, key, "hot_reload")) {
                    cfg.dev.hot_reload = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "open_browser")) {
                    cfg.dev.open_browser = std.mem.eql(u8, val, "true");
                }
            },
            .routing, .ssr => {
                if (std.mem.eql(u8, key, "enabled")) {
                    if (section == .ssr) cfg.build.ssr = std.mem.eql(u8, val, "true") else cfg.routing.enabled = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "mode")) {
                    if (!std.mem.eql(u8, val, "history") and !std.mem.eql(u8, val, "hash")) return error.InvalidValue;
                    cfg.routing.mode = val;
                } else if (std.mem.eql(u8, key, "base")) {
                    cfg.routing.base = val;
                } else if (std.mem.eql(u8, key, "routes") or std.mem.eql(u8, key, "prerender")) {
                    if (val.len < 2 or val[0] != '[' or val[val.len - 1] != ']') return error.InvalidValue;
                    var routes: std.ArrayList([]const u8) = .empty;
                    var rest = trimAscii(val[1 .. val.len - 1]);
                    while (rest.len != 0) {
                        const q = rest[0];
                        if (q == '"' or q == '\'') {
                            var n: usize = 1;
                            while (n < rest.len and rest[n] != q) : (n += 1) if (rest[n] == '\\') {
                                n += 1;
                            };
                            if (n >= rest.len) return error.InvalidValue;
                            try routes.append(alloc, rest[1..n]);
                            rest = rest[n + 1 ..];
                        } else {
                            const n = std.mem.findScalar(u8, rest, ',') orelse rest.len;
                            try routes.append(alloc, trimAscii(rest[0..n]));
                            rest = rest[n..];
                        }
                        rest = std.mem.trimStart(u8, rest, ", \t");
                    }
                    cfg.routing.prerender = routes.items;
                }
            },
            .build => {
                if (std.mem.eql(u8, key, "ssr")) cfg.build.ssr = std.mem.eql(u8, val, "true");
                if (std.mem.eql(u8, key, "output") or std.mem.eql(u8, key, "out_dir")) {
                    cfg.build.output = val;
                } else if (std.mem.eql(u8, key, "cache")) {
                    cfg.build.cache = val;
                } else if (std.mem.eql(u8, key, "optimization")) {
                    cfg.build.optimization = val;
                } else if (std.mem.eql(u8, key, "minify")) {
                    cfg.build.minify = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "source_maps")) {
                    cfg.build.source_maps = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "asset_hashing")) {
                    cfg.build.asset_hashing = std.mem.eql(u8, val, "true");
                }
            },
            .tailwind => {
                if (std.mem.eql(u8, key, "enabled") or std.mem.eql(u8, key, "tailwind")) {
                    cfg.tailwind.enabled = std.mem.eql(u8, val, "true");
                    cfg.tailwind.explicit = true;
                } else if (std.mem.eql(u8, key, "preflight")) {
                    cfg.tailwind.preflight = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "dark_mode") or std.mem.eql(u8, key, "darkMode")) {
                    if (!isValidDarkMode(val)) return TomlError.InvalidValue;
                    cfg.tailwind.dark_mode = val;
                } else if (std.mem.eql(u8, key, "mode")) {
                    if (!isValidEngineMode(val)) return TomlError.InvalidValue;
                    cfg.tailwind.mode = val;
                    if (std.mem.eql(u8, val, "off")) cfg.tailwind.enabled = false;
                } else if (std.mem.eql(u8, key, "unocss")) {
                    cfg.unocss.enabled = std.mem.eql(u8, val, "true");
                    cfg.unocss.explicit = true;
                }
            },
            .unocss => {
                if (std.mem.eql(u8, key, "enabled")) {
                    cfg.unocss.enabled = std.mem.eql(u8, val, "true");
                    cfg.unocss.explicit = true;
                } else if (std.mem.eql(u8, key, "preflight")) {
                    cfg.unocss.preflight = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "attributify")) {
                    cfg.unocss.attributify = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "variant_group") or std.mem.eql(u8, key, "variantGroup")) {
                    cfg.unocss.variant_group = std.mem.eql(u8, val, "true");
                } else if (std.mem.eql(u8, key, "dark_mode") or std.mem.eql(u8, key, "darkMode")) {
                    if (!isValidDarkMode(val)) return TomlError.InvalidValue;
                    cfg.unocss.dark_mode = val;
                } else if (std.mem.eql(u8, key, "preset")) {
                    if (!isValidPreset(val)) return TomlError.InvalidValue;
                    cfg.unocss.preset = val;
                } else if (std.mem.eql(u8, key, "mode")) {
                    if (!isValidEngineMode(val)) return TomlError.InvalidValue;
                    cfg.unocss.mode = val;
                    if (std.mem.eql(u8, val, "off")) cfg.unocss.enabled = false;
                }
            },
            .unocss_shortcuts => {
                cfg.unocss.explicit = true;
                try cfg.unocss.shortcuts.append(alloc, .{ .name = key, .value = val });
            },
            .none, .other => {},
        }
    }

    return cfg;
}

test "parseAppToml defaults and overrides" {
    const src =
        \\[project]
        \\name = "demo"
        \\[app]
        \\mode = "hybrid"
        \\renderer = "wasm"
        \\[build]
        \\minify = true
        \\asset_hashing = true
        \\[unocss]
        \\preset = "wind4"
        \\[unocss.shortcuts]
        \\btn = "px-4 py-2 rounded"
    ;
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const cfg = try parseAppToml(arena.allocator(), src);
    try std.testing.expectEqualStrings("demo", cfg.project.name);
    try std.testing.expectEqual(AppMode.hybrid, cfg.app.mode);
    try std.testing.expectEqual(Renderer.wasm, cfg.app.renderer);
    try std.testing.expect(cfg.build.minify);
    try std.testing.expect(cfg.build.asset_hashing);
    try std.testing.expect(cfg.unocss.explicit);
    try std.testing.expectEqualStrings("wind4", cfg.unocss.preset);
    try std.testing.expectEqual(@as(usize, 1), cfg.unocss.shortcuts.items.len);
    try std.testing.expectEqualStrings("btn", cfg.unocss.shortcuts.items[0].name);
}
