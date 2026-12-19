const std = @import("std");

pub const AppMode = enum {
    python,
    rust,
    hybrid,

    const map = std.StaticStringMap(AppMode).initComptime(.{
        .{ "python", .python },
        .{ "py", .python },
        .{ "rust", .rust },
        .{ "rs", .rust },
        .{ "hybrid", .hybrid },
    });

    pub fn fromStr(s: []const u8) ?AppMode {
        return map.get(s);
    }

    pub fn asStr(self: AppMode) []const u8 {
        return switch (self) {
            .python => "python",
            .rust => "rust",
            .hybrid => "hybrid",
        };
    }
};

pub const Renderer = enum {
    js,
    wasm,
    auto,

    const map = std.StaticStringMap(Renderer).initComptime(.{
        .{ "js", .js },
        .{ "wasm", .wasm },
        .{ "auto", .auto },
    });

    pub fn fromStr(s: []const u8) ?Renderer {
        return map.get(s);
    }

    pub fn asStr(self: Renderer) []const u8 {
        return switch (self) {
            .js => "js",
            .wasm => "wasm",
            .auto => "auto",
        };
    }
};

pub const Shortcut = struct {
    name: []const u8,
    value: []const u8,
};

pub const ProjectConfig = struct {
    name: []const u8 = "zvelte-app",
    version: []const u8 = "0.1.0",
    entry: []const u8 = "app.zvelte",
};

pub const AppSection = struct {
    target: []const u8 = "web",
    mode: AppMode = .hybrid,
    renderer: Renderer = .js,
    strict: bool = true,
};

pub const ToolchainConfig = struct {
    rust: []const u8 = "1.80+",
    python: []const u8 = "3.10+",
};

pub const PythonConfig = struct {
    enabled: bool = true,
    executable: []const u8 = "python3",
    execution: []const u8 = "server",
    rust_acceleration: bool = true,
};

pub const RustConfig = struct {
    enabled: bool = true,
    executable: []const u8 = "rustc",
    native_modules: bool = true,
    wasm_modules: bool = true,
};

pub const DevConfig = struct {
    host: []const u8 = "127.0.0.1",
    port: u16 = 3000,
    hot_reload: bool = true,
    open_browser: bool = false,
};

pub const BuildConfig = struct {
    output: []const u8 = "dist",
    cache: []const u8 = ".zvelte",
    optimization: []const u8 = "release",
    minify: bool = false,
    source_maps: bool = true,
    ssr: bool = false,
    asset_hashing: bool = false,
};

pub const TailwindConfig = struct {
    enabled: bool = true,
    preflight: bool = true,
    dark_mode: []const u8 = "media",
    mode: []const u8 = "auto",
    explicit: bool = false,
};

pub const UnoCssConfig = struct {
    enabled: bool = true,
    preflight: bool = true,
    attributify: bool = true,
    variant_group: bool = true,
    dark_mode: []const u8 = "media",
    preset: []const u8 = "uno",
    mode: []const u8 = "auto",
    shortcuts: std.ArrayList(Shortcut) = .empty,
    explicit: bool = false,
};

pub const RoutingConfig = struct {
    enabled: bool = true,
    mode: []const u8 = "history",
    base: []const u8 = "",
    prerender: []const []const u8 = &.{},
};

pub const AppConfig = struct {
    project: ProjectConfig = .{},
    app: AppSection = .{},
    toolchain: ToolchainConfig = .{},
    python: PythonConfig = .{},
    rust: RustConfig = .{},
    dev: DevConfig = .{},
    routing: RoutingConfig = .{},
    build: BuildConfig = .{},
    tailwind: TailwindConfig = .{},
    unocss: UnoCssConfig = .{},
};
