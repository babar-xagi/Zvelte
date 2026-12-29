const std = @import("std");

pub const ScriptLang = enum {
    python,
    rust,
    js,

    const map = std.StaticStringMap(ScriptLang).initComptime(.{
        .{ "python", .python },
        .{ "py", .python },
        .{ "rust", .rust },
        .{ "rs", .rust },
        .{ "js", .js },
        .{ "javascript", .js },
    });

    pub fn fromStr(s: []const u8) ?ScriptLang {
        return map.get(s);
    }

    pub fn asStr(self: ScriptLang) []const u8 {
        return switch (self) {
            .python => "python",
            .rust => "rust",
            .js => "js",
        };
    }
};

pub const ScriptContext = enum {
    server,
    native,
    wasm,
    client,

    const map = std.StaticStringMap(ScriptContext).initComptime(.{
        .{ "server", .server },
        .{ "native", .native },
        .{ "wasm", .wasm },
        .{ "client", .client },
    });

    pub fn fromStr(s: []const u8) ?ScriptContext {
        return map.get(s);
    }

    pub fn asStr(self: ScriptContext) []const u8 {
        return switch (self) {
            .server => "server",
            .native => "native",
            .wasm => "wasm",
            .client => "client",
        };
    }
};

pub const ScriptBlock = struct {
    lang: ScriptLang,
    compiled_python: bool = false,
    implicit_py: bool = false,
    context: ScriptContext,
    code: []const u8,
    line: usize,
    col: usize,
};

pub const StateVar = struct {
    name: []const u8,
    type_name: []const u8,
    initial_value: []const u8,
    line: usize,
};

pub const ComponentImport = struct {
    name: []const u8,
    path: []const u8,
    line: usize,
};

pub const PropDecl = struct {
    name: []const u8,
    default_value: ?[]const u8 = null,
    line: usize,
};

pub const DerivedVar = struct {
    name: []const u8,
    expression: []const u8,
    line: usize,
};

pub const ReactiveEffect = struct {
    code: []const u8,
    line: usize,
};

pub const Attribute = struct {
    name: []const u8,
    value: []const u8,
};

pub const EventBinding = struct {
    event_name: []const u8,
    expression: []const u8,
    modifiers: []const []const u8 = &.{},
    line: usize,
};

pub const Binding = struct {
    property: []const u8,
    variable: []const u8,
    line: usize,
};

pub const ActionBinding = struct {
    name: []const u8,
    param: ?[]const u8 = null,
    line: usize,
};

pub const TransitionBinding = struct {
    kind: []const u8,
    direction: []const u8, // "both", "in", or "out"
    params: ?[]const u8 = null,
    line: usize,
};

pub const NodeType = enum {
    element,
    text,
    dynamic_text,
    raw_html,
    if_block,
    each_block,
    await_block,
    slot,
};

pub const Node = struct {
    hot_text_id: ?usize = null,
    node_type: NodeType = .element,
    tag: []const u8 = "",
    attributes: []const Attribute = &.{},
    events: []const EventBinding = &.{},
    bindings: []const Binding = &.{},
    actions: []const ActionBinding = &.{},
    transitions: []const TransitionBinding = &.{},
    children: []const Node = &.{},
    condition: ?[]const u8 = null,
    consequent: []const Node = &.{},
    alternate: []const Node = &.{},
    collection: ?[]const u8 = null,
    item_name: ?[]const u8 = null,
    index_name: ?[]const u8 = null,
    key_name: ?[]const u8 = null,
    await_expr: ?[]const u8 = null,
    then_binding: ?[]const u8 = null,
    catch_binding: ?[]const u8 = null,
    content: []const u8 = "",
    line: usize = 1,
};

pub const Component = struct {
    scripts: []const ScriptBlock = &.{},
    imports: []const ComponentImport = &.{},
    props: []const PropDecl = &.{},
    states: []const StateVar = &.{},
    derived: []const DerivedVar = &.{},
    effects: []const ReactiveEffect = &.{},
    root_nodes: []const Node = &.{},
    styles: []const u8 = "",
};
