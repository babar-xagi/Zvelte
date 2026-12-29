const std = @import("std");

pub const version = args.version;

pub const config_types = @import("config/types.zig");
pub const toml_parser = @import("config/toml_parser.zig");
pub const scaffold = @import("cli/scaffold.zig");
pub const ast = @import("source/ast.zig");
pub const parser = @import("source/parser.zig");
pub const analyzer = @import("semantic/analyzer.zig");
pub const tailwind = @import("compiler/tailwind.zig");
pub const unocss = @import("compiler/unocss.zig");
pub const components = @import("compiler/components.zig");
pub const native_compiler = @import("compiler/native_compiler.zig");
pub const wasm_compiler = @import("compiler/wasm_compiler.zig");
pub const js_codegen = @import("compiler/js_codegen.zig");
pub const codegen = @import("compiler/codegen.zig");
pub const devserver = @import("devserver/server.zig");
pub const args = @import("cli/args.zig");

test {
    _ = @import("compiler/minify.zig");
    _ = @import("devserver/websocket.zig");
    _ = @import("compiler/ssr.zig");
    _ = @import("compiler/expr.zig");
    _ = config_types;
    _ = toml_parser;
    _ = scaffold;
    _ = ast;
    _ = parser;
    _ = analyzer;
    _ = tailwind;
    _ = unocss;
    _ = components;
    _ = native_compiler;
    _ = wasm_compiler;
    _ = js_codegen;
    _ = codegen;
    _ = devserver;
    _ = args;
}
