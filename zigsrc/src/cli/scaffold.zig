const std = @import("std");
const Io = std.Io;

pub fn validateProjectName(name: []const u8) bool {
    if (name.len == 0 or name.len > 128) return false;
    if (std.mem.eql(u8, name, ".") or std.mem.eql(u8, name, "..")) return false;
    for (name) |c| {
        if (c == '/' or c == '\\') return false;
        const ok = std.ascii.isAlphanumeric(c) or c == '-' or c == '_';
        if (!ok) return false;
    }
    return true;
}

pub fn getAppTomlTemplate(alloc: std.mem.Allocator, project_name: []const u8) ![]u8 {
    return std.fmt.allocPrint(alloc,
        \\[project]
        \\name = "{s}"
        \\version = "0.1.0"
        \\entry = "app.zvelte"
        \\
        \\[app]
        \\target = "web"
        \\mode = "python"
        \\renderer = "js"
        \\strict = true
        \\
        \\[python]
        \\enabled = true
        \\executable = "python3"
        \\version = "3.10+"
        \\
        \\[tailwind]
        \\enabled = true
        \\preflight = true
        \\dark_mode = "media"
        \\mode = "auto"
        \\
        \\[dev]
        \\host = "127.0.0.1"
        \\port = 3000
        \\hot_reload = true
        \\open_browser = false
        \\
        \\[build]
        \\output = "dist"
        \\cache = ".zvelte"
        \\optimization = "release"
        \\minify = false
        \\source_maps = true
        \\
    , .{project_name});
}

pub const app_zvelte_template =
    \\<script lang="py">
    \\    name = "Babar"
    \\    count = 0
    \\
    \\    def increment():
    \\        count += 1
    \\
    \\    def reset():
    \\        count = 0
    \\</script>
    \\
    \\<script context="server">
    \\def greeting(user):
    \\    return f"Hello {user}! Greetings from Python server."
    \\
    \\def calculate_square(n):
    \\    return int(n) ** 2
    \\</script>
    \\
    \\<main>
    \\    <h1>Hello {name}</h1>
    \\    <p>{greeting(name)}</p>
    \\
    \\    <div class="card">
    \\        <button onclick={increment}>
    \\            Clicked {count} times
    \\        </button>
    \\        <button onclick={reset}>
    \\            Reset
    \\        </button>
    \\    </div>
    \\
    \\    <div class="card">
    \\        <p>Square of {count} is: <strong>{calculate_square(count)}</strong></p>
    \\    </div>
    \\</main>
    \\
    \\<style>
    \\main {
    \\    font-family: system-ui, -apple-system, sans-serif;
    \\    max-width: 36rem;
    \\    margin: 4rem auto;
    \\    text-align: center;
    \\    padding: 2.5rem;
    \\    background: #ffffff;
    \\    border-radius: 12px;
    \\    box-shadow: 0 4px 6px -1px rgba(0, 0, 0, 0.1);
    \\}
    \\h1 {
    \\    color: #1e293b;
    \\    margin-bottom: 0.5rem;
    \\}
    \\p {
    \\    color: #64748b;
    \\    margin-bottom: 1.5rem;
    \\}
    \\.card {
    \\    background: #f8fafc;
    \\    border: 1px solid #e2e8f0;
    \\    border-radius: 8px;
    \\    padding: 1.5rem;
    \\    margin-bottom: 1rem;
    \\}
    \\button {
    \\    background: #0284c7;
    \\    color: white;
    \\    border: none;
    \\    padding: 0.625rem 1.25rem;
    \\    border-radius: 6px;
    \\    font-weight: 600;
    \\    cursor: pointer;
    \\    margin: 0 0.25rem;
    \\    transition: background 0.15s;
    \\}
    \\button:hover {
    \\    background: #0369a1;
    \\}
    \\</style>
    \\
;

pub const ScaffoldError = error{
    InvalidProjectName,
    DirectoryAlreadyExists,
    IoFailed,
    OutOfMemory,
};

pub fn createProject(alloc: std.mem.Allocator, io: Io, project_name: []const u8) ScaffoldError!void {
    if (!validateProjectName(project_name)) return ScaffoldError.InvalidProjectName;

    const cwd = Io.Dir.cwd();
    if (cwd.access(io, project_name, .{})) |_| {
        return ScaffoldError.DirectoryAlreadyExists;
    } else |_| {}

    cwd.createDirPath(io, project_name) catch return ScaffoldError.IoFailed;

    var proj_dir = cwd.openDir(io, project_name, .{}) catch return ScaffoldError.IoFailed;
    defer proj_dir.close(io);

    const toml_content = try getAppTomlTemplate(alloc, project_name);
    proj_dir.writeFile(io, .{ .sub_path = "app.toml", .data = toml_content }) catch return ScaffoldError.IoFailed;
    proj_dir.writeFile(io, .{ .sub_path = "app.zvelte", .data = app_zvelte_template }) catch return ScaffoldError.IoFailed;
}

test "validateProjectName" {
    try std.testing.expect(validateProjectName("my-app_1"));
    try std.testing.expect(!validateProjectName(""));
    try std.testing.expect(!validateProjectName(".."));
    try std.testing.expect(!validateProjectName("bad/name"));
}
