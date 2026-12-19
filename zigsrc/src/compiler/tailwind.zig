const std = @import("std");
const Io = std.Io;
const ast = @import("../source/ast.zig");
const cfg_types = @import("../config/types.zig");

pub const TailwindOutput = struct {
    processed_custom_style: []const u8,
    tailwind_base: []const u8,
    tailwind_utilities: []const u8,
    utility_count: usize,
};

pub const preflight_css =
    \\@layer base {
    \\  *, ::before, ::after { box-sizing: border-box; border-width: 0; border-style: solid; border-color: #e5e7eb; }
    \\  html { line-height: 1.5; -webkit-text-size-adjust: 100%; font-family: ui-sans-serif, system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif; }
    \\  body { margin: 0; line-height: inherit; }
    \\  h1, h2, h3, h4, h5, h6 { font-size: inherit; font-weight: inherit; }
    \\  a { color: inherit; text-decoration: inherit; }
    \\  button, input, optgroup, select, textarea { font-family: inherit; font-size: 100%; font-weight: inherit; line-height: inherit; color: inherit; margin: 0; padding: 0; }
    \\  button, select { text-transform: none; }
    \\  button, [type='button'], [type='reset'], [type='submit'] { -webkit-appearance: button; background-color: transparent; background-image: none; }
    \\  img, svg, video, canvas { display: block; vertical-align: middle; max-width: 100%; height: auto; }
    \\  ol, ul, menu { list-style: none; margin: 0; padding: 0; }
    \\}
;

pub const Rgb = struct { u8, u8, u8 };

const ShadeSpec = struct {
    shade: []const u8,
    rgb: Rgb,
    css: []const u8,
};

const PaletteFamily = struct {
    name: []const u8,
    shades: [11]ShadeSpec,
};

fn comptimeU8(comptime n: u8) []const u8 {
    if (n >= 100) {
        return &.{ '0' + (n / 100), '0' + ((n / 10) % 10), '0' + (n % 10) };
    } else if (n >= 10) {
        return &.{ '0' + (n / 10), '0' + (n % 10) };
    } else {
        return &.{'0' + n};
    }
}

fn mkShade(comptime sh: []const u8, comptime r: u8, comptime g: u8, comptime b: u8) ShadeSpec {
    return .{
        .shade = sh,
        .rgb = .{ r, g, b },
        .css = "rgb(" ++ comptimeU8(r) ++ " " ++ comptimeU8(g) ++ " " ++ comptimeU8(b) ++ ")",
    };
}

const raw_palette: [22]PaletteFamily = .{
    .{ .name = "slate", .shades = .{
        mkShade("50", 248, 250, 252),  mkShade("100", 241, 245, 249), mkShade("200", 226, 232, 240), mkShade("300", 203, 213, 225),
        mkShade("400", 148, 163, 184), mkShade("500", 100, 116, 139), mkShade("600", 71, 85, 105),   mkShade("700", 51, 65, 85),
        mkShade("800", 30, 41, 59),    mkShade("900", 15, 23, 42),    mkShade("950", 2, 6, 23),
    } },
    .{ .name = "gray", .shades = .{
        mkShade("50", 249, 250, 251),  mkShade("100", 243, 244, 246), mkShade("200", 229, 231, 235), mkShade("300", 209, 213, 219),
        mkShade("400", 156, 163, 175), mkShade("500", 107, 114, 128), mkShade("600", 75, 85, 99),    mkShade("700", 55, 65, 81),
        mkShade("800", 31, 41, 55),    mkShade("900", 17, 24, 39),    mkShade("950", 3, 7, 18),
    } },
    .{ .name = "zinc", .shades = .{
        mkShade("50", 250, 250, 250),  mkShade("100", 244, 244, 245), mkShade("200", 228, 228, 231), mkShade("300", 212, 212, 216),
        mkShade("400", 161, 161, 170), mkShade("500", 113, 113, 122), mkShade("600", 82, 82, 91),    mkShade("700", 63, 63, 70),
        mkShade("800", 39, 39, 42),    mkShade("900", 24, 24, 27),    mkShade("950", 9, 9, 11),
    } },
    .{ .name = "neutral", .shades = .{
        mkShade("50", 250, 250, 250),  mkShade("100", 245, 245, 245), mkShade("200", 229, 229, 229), mkShade("300", 212, 212, 212),
        mkShade("400", 163, 163, 163), mkShade("500", 115, 115, 115), mkShade("600", 82, 82, 82),    mkShade("700", 64, 64, 64),
        mkShade("800", 38, 38, 38),    mkShade("900", 23, 23, 23),    mkShade("950", 10, 10, 10),
    } },
    .{ .name = "stone", .shades = .{
        mkShade("50", 250, 250, 249),  mkShade("100", 245, 245, 244), mkShade("200", 231, 229, 228), mkShade("300", 214, 211, 209),
        mkShade("400", 168, 162, 158), mkShade("500", 120, 113, 108), mkShade("600", 87, 83, 78),    mkShade("700", 68, 64, 60),
        mkShade("800", 41, 37, 36),    mkShade("900", 28, 25, 23),    mkShade("950", 12, 10, 9),
    } },
    .{ .name = "red", .shades = .{
        mkShade("50", 254, 242, 242),  mkShade("100", 254, 226, 226), mkShade("200", 254, 202, 202), mkShade("300", 252, 165, 165),
        mkShade("400", 248, 113, 113), mkShade("500", 239, 68, 68),   mkShade("600", 220, 38, 38),   mkShade("700", 185, 28, 28),
        mkShade("800", 153, 27, 27),   mkShade("900", 127, 29, 29),   mkShade("950", 69, 10, 10),
    } },
    .{ .name = "orange", .shades = .{
        mkShade("50", 255, 247, 237), mkShade("100", 255, 237, 213), mkShade("200", 254, 215, 170), mkShade("300", 253, 186, 116),
        mkShade("400", 251, 146, 60), mkShade("500", 249, 115, 22),  mkShade("600", 234, 88, 12),   mkShade("700", 194, 65, 12),
        mkShade("800", 154, 52, 18),  mkShade("900", 124, 45, 18),   mkShade("950", 67, 20, 7),
    } },
    .{ .name = "amber", .shades = .{
        mkShade("50", 255, 251, 235), mkShade("100", 254, 243, 199), mkShade("200", 253, 230, 138), mkShade("300", 252, 211, 77),
        mkShade("400", 251, 191, 36), mkShade("500", 245, 158, 11),  mkShade("600", 217, 119, 6),   mkShade("700", 180, 83, 9),
        mkShade("800", 146, 64, 14),  mkShade("900", 120, 53, 15),   mkShade("950", 69, 26, 3),
    } },
    .{ .name = "yellow", .shades = .{
        mkShade("50", 254, 252, 232), mkShade("100", 254, 249, 195), mkShade("200", 254, 240, 138), mkShade("300", 253, 224, 71),
        mkShade("400", 250, 204, 21), mkShade("500", 234, 179, 8),   mkShade("600", 202, 138, 4),   mkShade("700", 161, 98, 7),
        mkShade("800", 133, 77, 14),  mkShade("900", 113, 63, 18),   mkShade("950", 66, 32, 6),
    } },
    .{ .name = "lime", .shades = .{
        mkShade("50", 247, 254, 231), mkShade("100", 236, 252, 203), mkShade("200", 217, 249, 157), mkShade("300", 190, 242, 100),
        mkShade("400", 163, 230, 53), mkShade("500", 132, 204, 22),  mkShade("600", 101, 163, 13),  mkShade("700", 77, 124, 15),
        mkShade("800", 63, 98, 18),   mkShade("900", 54, 83, 20),    mkShade("950", 26, 46, 5),
    } },
    .{ .name = "green", .shades = .{
        mkShade("50", 240, 253, 244), mkShade("100", 220, 252, 231), mkShade("200", 187, 247, 208), mkShade("300", 134, 239, 172),
        mkShade("400", 74, 222, 128), mkShade("500", 34, 197, 94),   mkShade("600", 22, 163, 74),   mkShade("700", 21, 128, 61),
        mkShade("800", 22, 101, 52),  mkShade("900", 20, 83, 45),    mkShade("950", 5, 46, 22),
    } },
    .{ .name = "emerald", .shades = .{
        mkShade("50", 236, 253, 245), mkShade("100", 209, 250, 229), mkShade("200", 167, 243, 208), mkShade("300", 110, 231, 183),
        mkShade("400", 52, 211, 153), mkShade("500", 16, 185, 129),  mkShade("600", 5, 150, 105),   mkShade("700", 4, 120, 87),
        mkShade("800", 6, 95, 70),    mkShade("900", 6, 78, 59),     mkShade("950", 2, 44, 34),
    } },
    .{ .name = "teal", .shades = .{
        mkShade("50", 240, 253, 250), mkShade("100", 204, 251, 241), mkShade("200", 153, 246, 228), mkShade("300", 94, 234, 212),
        mkShade("400", 45, 212, 191), mkShade("500", 20, 184, 166),  mkShade("600", 13, 148, 136),  mkShade("700", 15, 118, 110),
        mkShade("800", 17, 94, 89),   mkShade("900", 19, 78, 74),    mkShade("950", 4, 47, 46),
    } },
    .{ .name = "cyan", .shades = .{
        mkShade("50", 236, 254, 255), mkShade("100", 207, 250, 254), mkShade("200", 165, 243, 252), mkShade("300", 103, 232, 249),
        mkShade("400", 34, 211, 238), mkShade("500", 6, 182, 212),   mkShade("600", 8, 145, 178),   mkShade("700", 14, 116, 144),
        mkShade("800", 21, 94, 117),  mkShade("900", 22, 78, 99),    mkShade("950", 8, 51, 68),
    } },
    .{ .name = "sky", .shades = .{
        mkShade("50", 240, 249, 255), mkShade("100", 224, 242, 254), mkShade("200", 186, 230, 253), mkShade("300", 125, 211, 252),
        mkShade("400", 56, 189, 248), mkShade("500", 14, 165, 233),  mkShade("600", 2, 132, 199),   mkShade("700", 3, 105, 161),
        mkShade("800", 7, 89, 133),   mkShade("900", 12, 74, 110),   mkShade("950", 8, 47, 73),
    } },
    .{ .name = "blue", .shades = .{
        mkShade("50", 239, 246, 255), mkShade("100", 219, 234, 254), mkShade("200", 191, 219, 254), mkShade("300", 147, 197, 253),
        mkShade("400", 96, 165, 250), mkShade("500", 59, 130, 246),  mkShade("600", 37, 99, 235),   mkShade("700", 29, 78, 216),
        mkShade("800", 30, 64, 175),  mkShade("900", 30, 58, 138),   mkShade("950", 23, 37, 84),
    } },
    .{ .name = "indigo", .shades = .{
        mkShade("50", 238, 242, 255),  mkShade("100", 224, 231, 255), mkShade("200", 199, 210, 254), mkShade("300", 165, 180, 252),
        mkShade("400", 129, 140, 248), mkShade("500", 99, 102, 241),  mkShade("600", 79, 70, 229),   mkShade("700", 67, 56, 202),
        mkShade("800", 55, 48, 163),   mkShade("900", 49, 46, 129),   mkShade("950", 30, 27, 75),
    } },
    .{ .name = "violet", .shades = .{
        mkShade("50", 245, 243, 255),  mkShade("100", 237, 233, 254), mkShade("200", 221, 214, 254), mkShade("300", 196, 181, 253),
        mkShade("400", 167, 139, 250), mkShade("500", 139, 92, 246),  mkShade("600", 124, 58, 237),  mkShade("700", 109, 40, 217),
        mkShade("800", 91, 33, 182),   mkShade("900", 76, 29, 149),   mkShade("950", 46, 16, 101),
    } },
    .{ .name = "purple", .shades = .{
        mkShade("50", 250, 245, 255),  mkShade("100", 243, 232, 255), mkShade("200", 233, 213, 255), mkShade("300", 216, 180, 254),
        mkShade("400", 192, 132, 252), mkShade("500", 168, 85, 247),  mkShade("600", 147, 51, 234),  mkShade("700", 126, 34, 206),
        mkShade("800", 107, 33, 168),  mkShade("900", 88, 28, 135),   mkShade("950", 59, 7, 100),
    } },
    .{ .name = "fuchsia", .shades = .{
        mkShade("50", 253, 244, 255),  mkShade("100", 250, 232, 255), mkShade("200", 245, 208, 254), mkShade("300", 240, 171, 252),
        mkShade("400", 232, 121, 249), mkShade("500", 217, 70, 239),  mkShade("600", 192, 38, 211),  mkShade("700", 162, 28, 175),
        mkShade("800", 134, 25, 143),  mkShade("900", 112, 26, 117),  mkShade("950", 74, 4, 78),
    } },
    .{ .name = "pink", .shades = .{
        mkShade("50", 253, 242, 248),  mkShade("100", 252, 231, 243), mkShade("200", 251, 207, 232), mkShade("300", 249, 168, 212),
        mkShade("400", 244, 114, 182), mkShade("500", 236, 72, 153),  mkShade("600", 219, 39, 119),  mkShade("700", 190, 24, 93),
        mkShade("800", 157, 23, 77),   mkShade("900", 131, 24, 67),   mkShade("950", 80, 7, 36),
    } },
    .{ .name = "rose", .shades = .{
        mkShade("50", 255, 241, 242),  mkShade("100", 255, 228, 230), mkShade("200", 254, 205, 211), mkShade("300", 253, 164, 175),
        mkShade("400", 251, 113, 133), mkShade("500", 244, 63, 94),   mkShade("600", 225, 29, 72),   mkShade("700", 190, 18, 60),
        mkShade("800", 159, 18, 57),   mkShade("900", 136, 19, 55),   mkShade("950", 76, 5, 25),
    } },
};

const ColorEntry = struct {
    rgb: Rgb,
    css: []const u8,
};

const palette_map: std.StaticStringMap(ColorEntry) = blk: {
    @setEvalBranchQuota(100000);
    const total = raw_palette.len * 11;
    var entries: [total]struct { []const u8, ColorEntry } = undefined;
    var idx: usize = 0;
    for (raw_palette) |fam| {
        for (fam.shades) |sh| {
            entries[idx] = .{
                fam.name ++ "-" ++ sh.shade,
                .{ .rgb = sh.rgb, .css = sh.css },
            };
            idx += 1;
        }
    }
    break :blk std.StaticStringMap(ColorEntry).initComptime(&entries);
};

const spacing_map = std.StaticStringMap([]const u8).initComptime(.{
    .{ "0", "0px" },
    .{ "px", "1px" },
    .{ "auto", "auto" },
    .{ "full", "100%" },
    .{ "0.5", "0.125rem" },
    .{ "1", "0.25rem" },
    .{ "1.5", "0.375rem" },
    .{ "2", "0.5rem" },
    .{ "2.5", "0.625rem" },
    .{ "3", "0.75rem" },
    .{ "3.5", "0.875rem" },
    .{ "4", "1rem" },
    .{ "5", "1.25rem" },
    .{ "6", "1.5rem" },
    .{ "7", "1.75rem" },
    .{ "8", "2rem" },
    .{ "9", "2.25rem" },
    .{ "10", "2.5rem" },
    .{ "11", "2.75rem" },
    .{ "12", "3rem" },
    .{ "14", "3.5rem" },
    .{ "16", "4rem" },
    .{ "20", "5rem" },
    .{ "24", "6rem" },
    .{ "28", "7rem" },
    .{ "32", "8rem" },
    .{ "36", "9rem" },
    .{ "40", "10rem" },
    .{ "44", "11rem" },
    .{ "48", "12rem" },
    .{ "52", "13rem" },
    .{ "56", "14rem" },
    .{ "60", "15rem" },
    .{ "64", "16rem" },
    .{ "72", "18rem" },
    .{ "80", "20rem" },
    .{ "96", "24rem" },
});

const radius_map = std.StaticStringMap([]const u8).initComptime(.{
    .{ "", "0.25rem" },
    .{ "none", "0px" },
    .{ "sm", "0.125rem" },
    .{ "md", "0.375rem" },
    .{ "lg", "0.5rem" },
    .{ "xl", "0.75rem" },
    .{ "2xl", "1rem" },
    .{ "3xl", "1.5rem" },
    .{ "full", "9999px" },
});

const max_w_map = std.StaticStringMap([]const u8).initComptime(.{
    .{ "none", "none" },
    .{ "xs", "20rem" },
    .{ "sm", "24rem" },
    .{ "md", "28rem" },
    .{ "lg", "32rem" },
    .{ "xl", "36rem" },
    .{ "2xl", "42rem" },
    .{ "3xl", "48rem" },
    .{ "4xl", "56rem" },
    .{ "5xl", "64rem" },
    .{ "6xl", "72rem" },
    .{ "7xl", "80rem" },
    .{ "prose", "65ch" },
    .{ "screen-sm", "640px" },
    .{ "screen-md", "768px" },
    .{ "screen-lg", "1024px" },
    .{ "screen-xl", "1280px" },
    .{ "screen-2xl", "1536px" },
});

const size_keyword_map = std.StaticStringMap([]const u8).initComptime(.{
    .{ "screen", "100%" },
    .{ "svw", "100svw" },
    .{ "svh", "100svh" },
    .{ "dvw", "100dvw" },
    .{ "dvh", "100dvh" },
    .{ "min", "min-content" },
    .{ "max", "max-content" },
    .{ "fit", "fit-content" },
});

pub const Decl = struct {
    prop: []const u8,
    val: []const u8,
};

pub const StaticSpec = struct {
    decls: []const Decl,
    needs_keyframe: ?[]const u8 = null,
};

fn s1(comptime p: []const u8, comptime v: []const u8) StaticSpec {
    return .{ .decls = &.{.{ .prop = p, .val = v }} };
}
fn sm(comptime decls: []const Decl) StaticSpec {
    return .{ .decls = decls };
}
fn sk(comptime p: []const u8, comptime v: []const u8, comptime kf: []const u8) StaticSpec {
    return .{ .decls = &.{.{ .prop = p, .val = v }}, .needs_keyframe = kf };
}

const exact_utilities = std.StaticStringMap(StaticSpec).initComptime(.{
    // Display & Layout
    .{ "block", s1("display", "block") },
    .{ "inline-block", s1("display", "inline-block") },
    .{ "inline", s1("display", "inline") },
    .{ "flex", s1("display", "flex") },
    .{ "inline-flex", s1("display", "inline-flex") },
    .{ "table", s1("display", "table") },
    .{ "grid", s1("display", "grid") },
    .{ "inline-grid", s1("display", "inline-grid") },
    .{ "contents", s1("display", "contents") },
    .{ "hidden", s1("display", "none") },
    .{ "visible", s1("visibility", "visible") },
    .{ "invisible", s1("visibility", "hidden") },
    .{ "collapse", s1("visibility", "collapse") },
    .{ "static", s1("position", "static") },
    .{ "fixed", s1("position", "fixed") },
    .{ "absolute", s1("position", "absolute") },
    .{ "relative", s1("position", "relative") },
    .{ "sticky", s1("position", "sticky") },
    .{ "isolate", s1("isolation", "isolate") },
    .{ "box-border", s1("box-sizing", "border-box") },
    .{ "box-content", s1("box-sizing", "content-box") },
    // Overflow
    .{ "overflow-auto", s1("overflow", "auto") },
    .{ "overflow-hidden", s1("overflow", "hidden") },
    .{ "overflow-clip", s1("overflow", "clip") },
    .{ "overflow-visible", s1("overflow", "visible") },
    .{ "overflow-scroll", s1("overflow", "scroll") },
    .{ "overflow-x-auto", s1("overflow-x", "auto") },
    .{ "overflow-x-hidden", s1("overflow-x", "hidden") },
    .{ "overflow-y-auto", s1("overflow-y", "auto") },
    .{ "overflow-x-scroll", s1("overflow-x", "scroll") },
    .{ "overflow-y-hidden", s1("overflow-y", "hidden") },
    .{ "overflow-y-scroll", s1("overflow-y", "scroll") },
    // Flex / Grid
    .{ "flex-row", s1("flex-direction", "row") },
    .{ "flex-row-reverse", s1("flex-direction", "row-reverse") },
    .{ "flex-col", s1("flex-direction", "column") },
    .{ "flex-col-reverse", s1("flex-direction", "column-reverse") },
    .{ "flex-wrap", s1("flex-wrap", "wrap") },
    .{ "flex-wrap-reverse", s1("flex-wrap", "wrap-reverse") },
    .{ "flex-nowrap", s1("flex-wrap", "nowrap") },
    .{ "flex-1", s1("flex", "1 1 0%") },
    .{ "flex-auto", s1("flex", "1 1 auto") },
    .{ "flex-initial", s1("flex", "0 1 auto") },
    .{ "flex-none", s1("flex", "none") },
    .{ "grow", s1("flex-grow", "1") },
    .{ "flex-grow", s1("flex-grow", "1") },
    .{ "grow-0", s1("flex-grow", "0") },
    .{ "flex-grow-0", s1("flex-grow", "0") },
    .{ "shrink", s1("flex-shrink", "1") },
    .{ "flex-shrink", s1("flex-shrink", "1") },
    .{ "shrink-0", s1("flex-shrink", "0") },
    .{ "flex-shrink-0", s1("flex-shrink", "0") },
    .{ "order-first", s1("order", "-9999") },
    .{ "order-last", s1("order", "9999") },
    .{ "order-none", s1("order", "0") },
    .{ "justify-start", s1("justify-content", "flex-start") },
    .{ "justify-end", s1("justify-content", "flex-end") },
    .{ "justify-center", s1("justify-content", "center") },
    .{ "justify-between", s1("justify-content", "space-between") },
    .{ "justify-around", s1("justify-content", "space-around") },
    .{ "justify-evenly", s1("justify-content", "space-evenly") },
    .{ "items-start", s1("align-items", "flex-start") },
    .{ "items-end", s1("align-items", "flex-end") },
    .{ "items-center", s1("align-items", "center") },
    .{ "items-baseline", s1("align-items", "baseline") },
    .{ "items-stretch", s1("align-items", "stretch") },
    .{ "self-auto", s1("align-self", "auto") },
    .{ "self-start", s1("align-self", "flex-start") },
    .{ "self-end", s1("align-self", "flex-end") },
    .{ "self-center", s1("align-self", "center") },
    .{ "self-stretch", s1("align-self", "stretch") },
    .{ "place-items-center", s1("place-items", "center") },
    .{ "place-content-center", s1("place-content", "center") },
    .{ "grid-flow-row", s1("grid-auto-flow", "row") },
    .{ "grid-flow-col", s1("grid-auto-flow", "column") },
    // Typography
    .{ "font-sans", s1("font-family", "ui-sans-serif, system-ui, -apple-system, sans-serif") },
    .{ "font-serif", s1("font-family", "ui-serif, Georgia, Cambria, serif") },
    .{ "font-mono", s1("font-family", "ui-monospace, SFMono-Regular, Menlo, monospace") },
    .{ "font-thin", s1("font-weight", "100") },
    .{ "font-extralight", s1("font-weight", "200") },
    .{ "font-light", s1("font-weight", "300") },
    .{ "font-normal", s1("font-weight", "400") },
    .{ "font-medium", s1("font-weight", "500") },
    .{ "font-semibold", s1("font-weight", "600") },
    .{ "font-bold", s1("font-weight", "700") },
    .{ "font-extrabold", s1("font-weight", "800") },
    .{ "font-black", s1("font-weight", "900") },
    .{ "italic", s1("font-style", "italic") },
    .{ "not-italic", s1("font-style", "normal") },
    .{ "antialiased", sm(&.{ .{ .prop = "-webkit-font-smoothing", .val = "antialiased" }, .{ .prop = "-moz-osx-font-smoothing", .val = "grayscale" } }) },
    .{ "text-xs", sm(&.{ .{ .prop = "font-size", .val = "0.75rem" }, .{ .prop = "line-height", .val = "1rem" } }) },
    .{ "text-sm", sm(&.{ .{ .prop = "font-size", .val = "0.875rem" }, .{ .prop = "line-height", .val = "1.25rem" } }) },
    .{ "text-base", sm(&.{ .{ .prop = "font-size", .val = "1rem" }, .{ .prop = "line-height", .val = "1.5rem" } }) },
    .{ "text-lg", sm(&.{ .{ .prop = "font-size", .val = "1.125rem" }, .{ .prop = "line-height", .val = "1.75rem" } }) },
    .{ "text-xl", sm(&.{ .{ .prop = "font-size", .val = "1.25rem" }, .{ .prop = "line-height", .val = "1.75rem" } }) },
    .{ "text-2xl", sm(&.{ .{ .prop = "font-size", .val = "1.5rem" }, .{ .prop = "line-height", .val = "2rem" } }) },
    .{ "text-3xl", sm(&.{ .{ .prop = "font-size", .val = "1.875rem" }, .{ .prop = "line-height", .val = "2.25rem" } }) },
    .{ "text-4xl", sm(&.{ .{ .prop = "font-size", .val = "2.25rem" }, .{ .prop = "line-height", .val = "2.5rem" } }) },
    .{ "text-5xl", sm(&.{ .{ .prop = "font-size", .val = "3rem" }, .{ .prop = "line-height", .val = "1" } }) },
    .{ "text-6xl", sm(&.{ .{ .prop = "font-size", .val = "3.75rem" }, .{ .prop = "line-height", .val = "1" } }) },
    .{ "text-left", s1("text-align", "left") },
    .{ "text-center", s1("text-align", "center") },
    .{ "text-right", s1("text-align", "right") },
    .{ "text-justify", s1("text-align", "justify") },
    .{ "text-start", s1("text-align", "start") },
    .{ "text-end", s1("text-align", "end") },
    .{ "underline", s1("text-decoration-line", "underline") },
    .{ "overline", s1("text-decoration-line", "overline") },
    .{ "line-through", s1("text-decoration-line", "line-through") },
    .{ "no-underline", s1("text-decoration-line", "none") },
    .{ "uppercase", s1("text-transform", "uppercase") },
    .{ "lowercase", s1("text-transform", "lowercase") },
    .{ "capitalize", s1("text-transform", "capitalize") },
    .{ "normal-case", s1("text-transform", "none") },
    .{ "truncate", sm(&.{ .{ .prop = "overflow", .val = "hidden" }, .{ .prop = "text-overflow", .val = "ellipsis" }, .{ .prop = "white-space", .val = "nowrap" } }) },
    .{ "whitespace-nowrap", s1("white-space", "nowrap") },
    .{ "whitespace-pre", s1("white-space", "pre") },
    .{ "whitespace-pre-line", s1("white-space", "pre-line") },
    .{ "whitespace-pre-wrap", s1("white-space", "pre-wrap") },
    .{ "whitespace-normal", s1("white-space", "normal") },
    .{ "text-wrap", s1("text-wrap", "wrap") },
    .{ "text-nowrap", s1("text-wrap", "nowrap") },
    .{ "text-balance", s1("text-wrap", "balance") },
    .{ "text-ellipsis", s1("text-overflow", "ellipsis") },
    .{ "text-clip", s1("text-overflow", "clip") },
    .{ "line-clamp-1", sm(&.{ .{ .prop = "overflow", .val = "hidden" }, .{ .prop = "display", .val = "-webkit-box" }, .{ .prop = "-webkit-box-orient", .val = "vertical" }, .{ .prop = "-webkit-line-clamp", .val = "1" } }) },
    .{ "line-clamp-2", sm(&.{ .{ .prop = "overflow", .val = "hidden" }, .{ .prop = "display", .val = "-webkit-box" }, .{ .prop = "-webkit-box-orient", .val = "vertical" }, .{ .prop = "-webkit-line-clamp", .val = "2" } }) },
    .{ "line-clamp-3", sm(&.{ .{ .prop = "overflow", .val = "hidden" }, .{ .prop = "display", .val = "-webkit-box" }, .{ .prop = "-webkit-box-orient", .val = "vertical" }, .{ .prop = "-webkit-line-clamp", .val = "3" } }) },
    .{ "line-clamp-none", sm(&.{ .{ .prop = "overflow", .val = "visible" }, .{ .prop = "display", .val = "block" }, .{ .prop = "-webkit-line-clamp", .val = "none" } }) },
    .{ "break-words", s1("overflow-wrap", "break-word") },
    .{ "break-all", s1("word-break", "break-all") },
    .{ "tracking-tighter", s1("letter-spacing", "-0.05em") },
    .{ "tracking-tight", s1("letter-spacing", "-0.025em") },
    .{ "tracking-normal", s1("letter-spacing", "0em") },
    .{ "tracking-wide", s1("letter-spacing", "0.025em") },
    .{ "tracking-wider", s1("letter-spacing", "0.05em") },
    .{ "tracking-widest", s1("letter-spacing", "0.1em") },
    .{ "leading-none", s1("line-height", "1") },
    .{ "leading-tight", s1("line-height", "1.25") },
    .{ "leading-snug", s1("line-height", "1.375") },
    .{ "leading-normal", s1("line-height", "1.5") },
    .{ "leading-relaxed", s1("line-height", "1.625") },
    .{ "leading-loose", s1("line-height", "2") },
    // Borders & Radius
    .{ "rounded", s1("border-radius", "0.25rem") },
    .{ "rounded-none", s1("border-radius", "0px") },
    .{ "rounded-sm", s1("border-radius", "0.125rem") },
    .{ "rounded-md", s1("border-radius", "0.375rem") },
    .{ "rounded-lg", s1("border-radius", "0.5rem") },
    .{ "rounded-xl", s1("border-radius", "0.75rem") },
    .{ "rounded-2xl", s1("border-radius", "1rem") },
    .{ "rounded-3xl", s1("border-radius", "1.5rem") },
    .{ "rounded-full", s1("border-radius", "9999px") },
    .{ "border", s1("border-width", "1px") },
    .{ "border-0", s1("border-width", "0px") },
    .{ "border-2", s1("border-width", "2px") },
    .{ "border-4", s1("border-width", "4px") },
    .{ "border-8", s1("border-width", "8px") },
    .{ "border-t", s1("border-top-width", "1px") },
    .{ "border-r", s1("border-right-width", "1px") },
    .{ "border-b", s1("border-bottom-width", "1px") },
    .{ "border-l", s1("border-left-width", "1px") },
    .{ "border-x", sm(&.{ .{ .prop = "border-left-width", .val = "1px" }, .{ .prop = "border-right-width", .val = "1px" } }) },
    .{ "border-y", sm(&.{ .{ .prop = "border-top-width", .val = "1px" }, .{ .prop = "border-bottom-width", .val = "1px" } }) },
    .{ "border-solid", s1("border-style", "solid") },
    .{ "border-dashed", s1("border-style", "dashed") },
    .{ "border-dotted", s1("border-style", "dotted") },
    .{ "border-none", s1("border-style", "none") },
    .{ "outline-none", sm(&.{ .{ .prop = "outline", .val = "2px solid transparent" }, .{ .prop = "outline-offset", .val = "2px" } }) },
    .{ "outline", s1("outline-style", "solid") },
    .{ "ring", s1("box-shadow", "0 0 0 3px var(--tw-ring-color, rgb(59 130 246 / 0.5))") },
    .{ "ring-0", s1("box-shadow", "0 0 0 0px var(--tw-ring-color, rgb(59 130 246 / 0.5))") },
    .{ "ring-1", s1("box-shadow", "0 0 0 1px var(--tw-ring-color, rgb(59 130 246 / 0.5))") },
    .{ "ring-2", s1("box-shadow", "0 0 0 2px var(--tw-ring-color, rgb(59 130 246 / 0.5))") },
    .{ "ring-4", s1("box-shadow", "0 0 0 4px var(--tw-ring-color, rgb(59 130 246 / 0.5))") },
    // Effects & Filters
    .{ "shadow-sm", s1("box-shadow", "0 1px 2px 0 rgb(0 0 0 / 0.05)") },
    .{ "shadow", s1("box-shadow", "0 1px 3px 0 rgb(0 0 0 / 0.1), 0 1px 2px -1px rgb(0 0 0 / 0.1)") },
    .{ "shadow-md", s1("box-shadow", "0 4px 6px -1px rgb(0 0 0 / 0.1), 0 2px 4px -2px rgb(0 0 0 / 0.1)") },
    .{ "shadow-lg", s1("box-shadow", "0 10px 15px -3px rgb(0 0 0 / 0.1), 0 4px 6px -4px rgb(0 0 0 / 0.1)") },
    .{ "shadow-xl", s1("box-shadow", "0 20px 25px -5px rgb(0 0 0 / 0.1), 0 8px 10px -6px rgb(0 0 0 / 0.1)") },
    .{ "shadow-2xl", s1("box-shadow", "0 25px 50px -12px rgb(0 0 0 / 0.25)") },
    .{ "shadow-inner", s1("box-shadow", "inset 0 2px 4px 0 rgb(0 0 0 / 0.05)") },
    .{ "shadow-none", s1("box-shadow", "0 0 #0000") },
    .{ "backdrop-blur-none", s1("backdrop-filter", "blur(0)") },
    .{ "backdrop-blur-sm", s1("backdrop-filter", "blur(4px)") },
    .{ "backdrop-blur", s1("backdrop-filter", "blur(8px)") },
    .{ "backdrop-blur-md", s1("backdrop-filter", "blur(12px)") },
    .{ "backdrop-blur-lg", s1("backdrop-filter", "blur(16px)") },
    .{ "backdrop-blur-xl", s1("backdrop-filter", "blur(24px)") },
    .{ "backdrop-blur-2xl", s1("backdrop-filter", "blur(40px)") },
    .{ "blur-sm", s1("filter", "blur(4px)") },
    .{ "blur", s1("filter", "blur(8px)") },
    .{ "blur-lg", s1("filter", "blur(16px)") },
    // Gradients
    .{ "bg-clip-text", sm(&.{ .{ .prop = "-webkit-background-clip", .val = "text" }, .{ .prop = "background-clip", .val = "text" } }) },
    .{ "bg-gradient-to-r", s1("background-image", "linear-gradient(to right, var(--tw-gradient-stops))") },
    .{ "bg-gradient-to-l", s1("background-image", "linear-gradient(to left, var(--tw-gradient-stops))") },
    .{ "bg-gradient-to-t", s1("background-image", "linear-gradient(to top, var(--tw-gradient-stops))") },
    .{ "bg-gradient-to-b", s1("background-image", "linear-gradient(to bottom, var(--tw-gradient-stops))") },
    .{ "bg-gradient-to-tr", s1("background-image", "linear-gradient(to top right, var(--tw-gradient-stops))") },
    .{ "bg-gradient-to-tl", s1("background-image", "linear-gradient(to top left, var(--tw-gradient-stops))") },
    .{ "bg-gradient-to-br", s1("background-image", "linear-gradient(to bottom right, var(--tw-gradient-stops))") },
    .{ "bg-gradient-to-bl", s1("background-image", "linear-gradient(to bottom left, var(--tw-gradient-stops))") },
    // Transitions & Animations
    .{ "transition", sm(&.{
        .{ .prop = "transition-property", .val = "color, background-color, border-color, text-decoration-color, fill, stroke, opacity, box-shadow, transform, filter, backdrop-filter" },
        .{ .prop = "transition-timing-function", .val = "cubic-bezier(0.4, 0, 0.2, 1)" },
        .{ .prop = "transition-duration", .val = "150ms" },
    }) },
    .{ "transition-all", sm(&.{
        .{ .prop = "transition-property", .val = "all" },
        .{ .prop = "transition-timing-function", .val = "cubic-bezier(0.4, 0, 0.2, 1)" },
        .{ .prop = "transition-duration", .val = "150ms" },
    }) },
    .{ "transition-colors", sm(&.{
        .{ .prop = "transition-property", .val = "color, background-color, border-color, text-decoration-color, fill, stroke" },
        .{ .prop = "transition-timing-function", .val = "cubic-bezier(0.4, 0, 0.2, 1)" },
        .{ .prop = "transition-duration", .val = "150ms" },
    }) },
    .{ "transition-opacity", sm(&.{
        .{ .prop = "transition-property", .val = "opacity" },
        .{ .prop = "transition-duration", .val = "150ms" },
    }) },
    .{ "transition-transform", sm(&.{
        .{ .prop = "transition-property", .val = "transform" },
        .{ .prop = "transition-duration", .val = "150ms" },
    }) },
    .{ "transition-none", s1("transition-property", "none") },
    .{ "ease-linear", s1("transition-timing-function", "linear") },
    .{ "ease-in", s1("transition-timing-function", "cubic-bezier(0.4, 0, 1, 1)") },
    .{ "ease-out", s1("transition-timing-function", "cubic-bezier(0, 0, 0.2, 1)") },
    .{ "ease-in-out", s1("transition-timing-function", "cubic-bezier(0.4, 0, 0.2, 1)") },
    .{ "animate-none", s1("animation", "none") },
    .{ "animate-spin", sk("animation", "spin 1s linear infinite", "spin") },
    .{ "animate-ping", sk("animation", "ping 1s cubic-bezier(0, 0, 0.2, 1) infinite", "ping") },
    .{ "animate-pulse", sk("animation", "pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite", "pulse") },
    .{ "animate-bounce", sk("animation", "bounce 1s infinite", "bounce") },
    // Interactivity & Aspect & Object
    .{ "cursor-pointer", s1("cursor", "pointer") },
    .{ "cursor-default", s1("cursor", "default") },
    .{ "cursor-not-allowed", s1("cursor", "not-allowed") },
    .{ "cursor-wait", s1("cursor", "wait") },
    .{ "select-none", s1("user-select", "none") },
    .{ "select-text", s1("user-select", "text") },
    .{ "select-all", s1("user-select", "all") },
    .{ "pointer-events-none", s1("pointer-events", "none") },
    .{ "pointer-events-auto", s1("pointer-events", "auto") },
    .{ "appearance-none", s1("appearance", "none") },
    .{ "sr-only", sm(&.{
        .{ .prop = "position", .val = "absolute" },
        .{ .prop = "width", .val = "1px" },
        .{ .prop = "height", .val = "1px" },
        .{ .prop = "padding", .val = "0" },
        .{ .prop = "margin", .val = "-1px" },
        .{ .prop = "overflow", .val = "hidden" },
        .{ .prop = "clip", .val = "rect(0, 0, 0, 0)" },
        .{ .prop = "white-space", .val = "nowrap" },
        .{ .prop = "border-width", .val = "0" },
    }) },
    .{ "aspect-auto", s1("aspect-ratio", "auto") },
    .{ "aspect-square", s1("aspect-ratio", "1 / 1") },
    .{ "aspect-video", s1("aspect-ratio", "16 / 9") },
    .{ "object-contain", s1("object-fit", "contain") },
    .{ "object-cover", s1("object-fit", "cover") },
    .{ "object-fill", s1("object-fit", "fill") },
});

const BreakpointSpec = struct {
    weight: u8,
    query: []const u8,
};

fn bpSpec(comptime w: u8, comptime q: []const u8) BreakpointSpec {
    return .{ .weight = w, .query = q };
}

const breakpoint_map = std.StaticStringMap(BreakpointSpec).initComptime(.{
    .{ "sm", bpSpec(1, "@media (min-width: 640px)") },
    .{ "md", bpSpec(2, "@media (min-width: 768px)") },
    .{ "lg", bpSpec(3, "@media (min-width: 1024px)") },
    .{ "xl", bpSpec(4, "@media (min-width: 1280px)") },
    .{ "2xl", bpSpec(5, "@media (min-width: 1536px)") },
    .{ "max-sm", bpSpec(6, "@media not all and (min-width: 640px)") },
    .{ "max-md", bpSpec(7, "@media not all and (min-width: 768px)") },
    .{ "max-lg", bpSpec(8, "@media not all and (min-width: 1024px)") },
    .{ "max-xl", bpSpec(9, "@media not all and (min-width: 1280px)") },
    .{ "max-2xl", bpSpec(10, "@media not all and (min-width: 1536px)") },
});

const pseudo_suffix_map = std.StaticStringMap([]const u8).initComptime(.{
    .{ "hover", ":hover" },
    .{ "focus", ":focus" },
    .{ "focus-visible", ":focus-visible" },
    .{ "focus-within", ":focus-within" },
    .{ "active", ":active" },
    .{ "visited", ":visited" },
    .{ "disabled", ":disabled" },
    .{ "enabled", ":enabled" },
    .{ "checked", ":checked" },
    .{ "required", ":required" },
    .{ "invalid", ":invalid" },
    .{ "valid", ":valid" },
    .{ "placeholder-shown", ":placeholder-shown" },
    .{ "empty", ":empty" },
    .{ "first", ":first-child" },
    .{ "last", ":last-child" },
    .{ "only", ":only-child" },
    .{ "odd", ":nth-child(odd)" },
    .{ "even", ":nth-child(even)" },
    .{ "open", "[open]" },
    .{ "placeholder", "::placeholder" },
    .{ "selection", "::selection" },
    .{ "file", "::file-selector-button" },
    .{ "marker", "::marker" },
});

pub fn parseArbitraryVal(alloc: std.mem.Allocator, s: []const u8) !?[]const u8 {
    if (s.len >= 2 and s[0] == '[' and s[s.len - 1] == ']') {
        const inner = s[1 .. s.len - 1];
        if (std.mem.findScalar(u8, inner, '_') == null) return inner;
        const buf = try alloc.dupe(u8, inner);
        for (buf) |*b| {
            if (b.* == '_') b.* = ' ';
        }
        return buf;
    }
    return null;
}

pub fn parseAlpha(alloc: std.mem.Allocator, s: []const u8) !?[]const u8 {
    if (try parseArbitraryVal(alloc, s)) |arb| return arb;
    const num = std.fmt.parseInt(u32, s, 10) catch return null;
    if (num > 100) return null;
    if (num == 100) return "1";
    if (num == 0) return "0";
    if (num % 10 == 0) {
        return try std.fmt.allocPrint(alloc, "0.{d}", .{num / 10});
    }
    return try std.fmt.allocPrint(alloc, "0.{d:0>2}", .{num});
}

pub fn resolveColor(alloc: std.mem.Allocator, token: []const u8) !?[]const u8 {
    var base = token;
    var alpha_opt: ?[]const u8 = null;
    if (std.mem.findScalar(u8, token, '/')) |slash| {
        base = token[0..slash];
        alpha_opt = (try parseAlpha(alloc, token[slash + 1 ..])) orelse return null;
    }

    if (try parseArbitraryVal(alloc, base)) |arb| {
        if (alpha_opt) |a| {
            if (arb.len == 7 and arb[0] == '#') {
                const r = std.fmt.parseInt(u8, arb[1..3], 16) catch return arb;
                const g = std.fmt.parseInt(u8, arb[3..5], 16) catch return arb;
                const b = std.fmt.parseInt(u8, arb[5..7], 16) catch return arb;
                return try std.fmt.allocPrint(alloc, "rgb({d} {d} {d} / {s})", .{ r, g, b, a });
            }
            return try std.fmt.allocPrint(alloc, "color-mix(in srgb, {s} calc({s} * 100%), transparent)", .{ arb, a });
        }
        return arb;
    }

    if (std.mem.eql(u8, base, "transparent")) return "transparent";
    if (std.mem.eql(u8, base, "current")) return "currentColor";
    if (std.mem.eql(u8, base, "inherit")) return "inherit";
    if (std.mem.eql(u8, base, "black")) {
        if (alpha_opt) |a| return try std.fmt.allocPrint(alloc, "rgb(0 0 0 / {s})", .{a});
        return "#000000";
    }
    if (std.mem.eql(u8, base, "white")) {
        if (alpha_opt) |a| return try std.fmt.allocPrint(alloc, "rgb(255 255 255 / {s})", .{a});
        return "#ffffff";
    }

    const entry = palette_map.get(base) orelse return null;
    if (alpha_opt) |a| {
        return try std.fmt.allocPrint(alloc, "rgb({d} {d} {d} / {s})", .{ entry.rgb[0], entry.rgb[1], entry.rgb[2], a });
    }
    return entry.css;
}

pub fn resolveSpacing(alloc: std.mem.Allocator, token: []const u8) !?[]const u8 {
    if (try parseArbitraryVal(alloc, token)) |arb| return arb;
    return spacing_map.get(token);
}

fn resolveFraction(alloc: std.mem.Allocator, token: []const u8) !?[]const u8 {
    const slash = std.mem.findScalar(u8, token, '/') orelse return null;
    const num = std.fmt.parseFloat(f64, token[0..slash]) catch return null;
    const den = std.fmt.parseFloat(f64, token[slash + 1 ..]) catch return null;
    if (den == 0.0 or num <= 0.0 or num > den) return null;
    const pct = (num / den) * 100.0;
    const rounded = @round(pct);
    if (@abs(pct - rounded) < 1e-6) {
        return try std.fmt.allocPrint(alloc, "{d}%", .{@as(i64, @intFromFloat(rounded))});
    }
    return try std.fmt.allocPrint(alloc, "{d:.6}%", .{pct});
}

pub fn resolveSize(alloc: std.mem.Allocator, token: []const u8) !?[]const u8 {
    if (try resolveSpacing(alloc, token)) |s| return s;
    if (try resolveFraction(alloc, token)) |f| return f;
    return size_keyword_map.get(token);
}

pub fn resolveRadius(size: []const u8) ?[]const u8 {
    return radius_map.get(size);
}

pub const ResolvedUtility = struct {
    decls: []const Decl,
    child_combinator: ?[]const u8 = null,
    needs_keyframe: ?[]const u8 = null,

    pub fn one(alloc: std.mem.Allocator, prop: []const u8, val: []const u8) !ResolvedUtility {
        const s = try alloc.dupe(Decl, &.{.{ .prop = prop, .val = val }});
        return .{ .decls = s };
    }

    pub fn two(alloc: std.mem.Allocator, p1: []const u8, v1: []const u8, p2: []const u8, v2: []const u8) !ResolvedUtility {
        const s = try alloc.dupe(Decl, &.{ .{ .prop = p1, .val = v1 }, .{ .prop = p2, .val = v2 } });
        return .{ .decls = s };
    }
};

fn applyNeg(alloc: std.mem.Allocator, neg: bool, v: []const u8) ![]const u8 {
    if (neg and !std.mem.eql(u8, v, "0px") and !std.mem.eql(u8, v, "auto")) {
        return try std.fmt.allocPrint(alloc, "-{s}", .{v});
    }
    return v;
}

pub fn resolveUtility(alloc: std.mem.Allocator, raw_utility: []const u8) !?ResolvedUtility {
    if (try parseArbitraryVal(alloc, raw_utility)) |arb| {
        if (std.mem.findScalar(u8, arb, ':')) |colon| {
            const prop = std.mem.trim(u8, arb[0..colon], " \t\r\n");
            const val = std.mem.trim(u8, arb[colon + 1 ..], " \t\r\n");
            if (prop.len > 0 and val.len > 0) {
                return try ResolvedUtility.one(alloc, prop, val);
            }
        }
        return null;
    }

    const neg = std.mem.startsWith(u8, raw_utility, "-");
    const u = if (neg) raw_utility[1..] else raw_utility;

    if (!neg) {
        if (exact_utilities.get(u)) |spec| {
            return .{
                .decls = spec.decls,
                .needs_keyframe = spec.needs_keyframe,
            };
        }
    }

    // Padding
    if (std.mem.startsWith(u8, u, "p-")) {
        if (try resolveSpacing(alloc, u[2..])) |v| return try ResolvedUtility.one(alloc, "padding", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "px-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.two(alloc, "padding-left", v, "padding-right", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "py-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.two(alloc, "padding-top", v, "padding-bottom", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "pt-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "padding-top", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "pr-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "padding-right", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "pb-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "padding-bottom", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "ps-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "padding-inline-start", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "pe-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "padding-inline-end", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "pl-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "padding-left", v);
        return null;
    }

    // Margin
    if (std.mem.startsWith(u8, u, "m-")) {
        if (try resolveSpacing(alloc, u[2..])) |v| return try ResolvedUtility.one(alloc, "margin", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "mx-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| {
            const nv = try applyNeg(alloc, neg, v);
            return try ResolvedUtility.two(alloc, "margin-left", nv, "margin-right", nv);
        }
        return null;
    }
    if (std.mem.startsWith(u8, u, "my-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| {
            const nv = try applyNeg(alloc, neg, v);
            return try ResolvedUtility.two(alloc, "margin-top", nv, "margin-bottom", nv);
        }
        return null;
    }
    if (std.mem.startsWith(u8, u, "mt-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "margin-top", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "mr-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "margin-right", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "mb-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "margin-bottom", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "ms-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "margin-inline-start", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "me-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "margin-inline-end", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "ml-")) {
        if (try resolveSpacing(alloc, u[3..])) |v| return try ResolvedUtility.one(alloc, "margin-left", try applyNeg(alloc, neg, v));
        return null;
    }

    // Gap & Space
    if (std.mem.startsWith(u8, u, "gap-x-")) {
        if (try resolveSpacing(alloc, u[6..])) |v| return try ResolvedUtility.one(alloc, "column-gap", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "gap-y-")) {
        if (try resolveSpacing(alloc, u[6..])) |v| return try ResolvedUtility.one(alloc, "row-gap", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "gap-")) {
        if (try resolveSpacing(alloc, u[4..])) |v| return try ResolvedUtility.one(alloc, "gap", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "space-x-")) {
        if (try resolveSpacing(alloc, u[8..])) |v| {
            var res = try ResolvedUtility.one(alloc, "margin-left", try applyNeg(alloc, neg, v));
            res.child_combinator = " > :not([hidden]) ~ :not([hidden])";
            return res;
        }
        return null;
    }
    if (std.mem.startsWith(u8, u, "space-y-")) {
        if (try resolveSpacing(alloc, u[8..])) |v| {
            var res = try ResolvedUtility.one(alloc, "margin-top", try applyNeg(alloc, neg, v));
            res.child_combinator = " > :not([hidden]) ~ :not([hidden])";
            return res;
        }
        return null;
    }

    // Sizing
    if (std.mem.startsWith(u8, u, "w-")) {
        const rest = u[2..];
        if (std.mem.eql(u8, rest, "screen")) return try ResolvedUtility.one(alloc, "width", "100vw");
        if (try resolveSize(alloc, rest)) |v| return try ResolvedUtility.one(alloc, "width", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "h-")) {
        const rest = u[2..];
        if (std.mem.eql(u8, rest, "screen")) return try ResolvedUtility.one(alloc, "height", "100vh");
        if (try resolveSize(alloc, rest)) |v| return try ResolvedUtility.one(alloc, "height", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "size-")) {
        if (try resolveSize(alloc, u[5..])) |v| return try ResolvedUtility.two(alloc, "width", v, "height", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "min-w-")) {
        if (try resolveSize(alloc, u[6..])) |v| return try ResolvedUtility.one(alloc, "min-width", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "min-h-")) {
        const rest = u[6..];
        if (std.mem.eql(u8, rest, "screen")) return try ResolvedUtility.one(alloc, "min-height", "100vh");
        if (try resolveSize(alloc, rest)) |v| return try ResolvedUtility.one(alloc, "min-height", v);
        return null;
    }
    if (std.mem.startsWith(u8, u, "max-w-")) {
        const rest = u[6..];
        const v = max_w_map.get(rest) orelse (try resolveSize(alloc, rest)) orelse return null;
        return try ResolvedUtility.one(alloc, "max-width", v);
    }
    if (std.mem.startsWith(u8, u, "max-h-")) {
        const rest = u[6..];
        if (std.mem.eql(u8, rest, "screen")) return try ResolvedUtility.one(alloc, "max-height", "100vh");
        if (std.mem.eql(u8, rest, "none")) return try ResolvedUtility.one(alloc, "max-height", "none");
        if (try resolveSize(alloc, rest)) |v| return try ResolvedUtility.one(alloc, "max-height", v);
        return null;
    }

    // Positioning & z-index
    if (std.mem.startsWith(u8, u, "inset-x-")) {
        if (try resolveSize(alloc, u[8..])) |v| {
            const nv = try applyNeg(alloc, neg, v);
            return try ResolvedUtility.two(alloc, "left", nv, "right", nv);
        }
        return null;
    }
    if (std.mem.startsWith(u8, u, "inset-y-")) {
        if (try resolveSize(alloc, u[8..])) |v| {
            const nv = try applyNeg(alloc, neg, v);
            return try ResolvedUtility.two(alloc, "top", nv, "bottom", nv);
        }
        return null;
    }
    if (std.mem.startsWith(u8, u, "inset-")) {
        if (try resolveSize(alloc, u[6..])) |v| return try ResolvedUtility.one(alloc, "inset", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "top-")) {
        if (try resolveSize(alloc, u[4..])) |v| return try ResolvedUtility.one(alloc, "top", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "right-")) {
        if (try resolveSize(alloc, u[6..])) |v| return try ResolvedUtility.one(alloc, "right", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "bottom-")) {
        if (try resolveSize(alloc, u[7..])) |v| return try ResolvedUtility.one(alloc, "bottom", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "left-")) {
        if (try resolveSize(alloc, u[5..])) |v| return try ResolvedUtility.one(alloc, "left", try applyNeg(alloc, neg, v));
        return null;
    }
    if (std.mem.startsWith(u8, u, "z-")) {
        const rest = u[2..];
        if (std.mem.eql(u8, rest, "auto")) return try ResolvedUtility.one(alloc, "z-index", "auto");
        if (try parseArbitraryVal(alloc, rest)) |arb| return try ResolvedUtility.one(alloc, "z-index", arb);
        if (std.fmt.parseInt(i32, rest, 10)) |n| {
            const val = if (neg) try std.fmt.allocPrint(alloc, "{d}", .{-n}) else try std.fmt.allocPrint(alloc, "{d}", .{n});
            return try ResolvedUtility.one(alloc, "z-index", val);
        } else |_| {}
    }

    // Grid
    if (std.mem.startsWith(u8, u, "grid-cols-")) {
        const rest = u[10..];
        if (std.mem.eql(u8, rest, "none")) return try ResolvedUtility.one(alloc, "grid-template-columns", "none");
        if (try parseArbitraryVal(alloc, rest)) |arb| return try ResolvedUtility.one(alloc, "grid-template-columns", arb);
        if (std.fmt.parseInt(u32, rest, 10)) |n| {
            if (n > 0 and n <= 12) {
                return try ResolvedUtility.one(alloc, "grid-template-columns", try std.fmt.allocPrint(alloc, "repeat({d}, minmax(0, 1fr))", .{n}));
            }
        } else |_| {}
    }
    if (std.mem.startsWith(u8, u, "grid-rows-")) {
        const rest = u[10..];
        if (std.mem.eql(u8, rest, "none")) return try ResolvedUtility.one(alloc, "grid-template-rows", "none");
        if (try parseArbitraryVal(alloc, rest)) |arb| return try ResolvedUtility.one(alloc, "grid-template-rows", arb);
        if (std.fmt.parseInt(u32, rest, 10)) |n| {
            if (n > 0 and n <= 12) {
                return try ResolvedUtility.one(alloc, "grid-template-rows", try std.fmt.allocPrint(alloc, "repeat({d}, minmax(0, 1fr))", .{n}));
            }
        } else |_| {}
    }
    if (std.mem.startsWith(u8, u, "col-span-")) {
        const rest = u[9..];
        if (std.mem.eql(u8, rest, "full")) return try ResolvedUtility.one(alloc, "grid-column", "1 / -1");
        if (std.fmt.parseInt(u32, rest, 10)) |n| {
            return try ResolvedUtility.one(alloc, "grid-column", try std.fmt.allocPrint(alloc, "span {d} / span {d}", .{ n, n }));
        } else |_| {}
    }
    if (std.mem.startsWith(u8, u, "row-span-")) {
        const rest = u[9..];
        if (std.mem.eql(u8, rest, "full")) return try ResolvedUtility.one(alloc, "grid-row", "1 / -1");
        if (std.fmt.parseInt(u32, rest, 10)) |n| {
            return try ResolvedUtility.one(alloc, "grid-row", try std.fmt.allocPrint(alloc, "span {d} / span {d}", .{ n, n }));
        } else |_| {}
    }

    // Colors & borders
    if (std.mem.startsWith(u8, u, "bg-")) {
        if (try resolveColor(alloc, u[3..])) |c| return try ResolvedUtility.one(alloc, "background-color", c);
        return null;
    }
    if (std.mem.startsWith(u8, u, "text-")) {
        const rest = u[5..];
        if (try parseArbitraryVal(alloc, rest)) |arb| {
            if (std.mem.endsWith(u8, arb, "px") or std.mem.endsWith(u8, arb, "rem") or std.mem.endsWith(u8, arb, "em")) {
                return try ResolvedUtility.one(alloc, "font-size", arb);
            }
        }
        if (try resolveColor(alloc, rest)) |c| return try ResolvedUtility.one(alloc, "color", c);
        return null;
    }
    inline for (.{
        .{ "border-t-", "top" },
        .{ "border-r-", "right" },
        .{ "border-b-", "bottom" },
        .{ "border-l-", "left" },
    }) |pair| {
        if (std.mem.startsWith(u8, u, pair[0])) {
            const rest = u[pair[0].len..];
            const w: ?[]const u8 = if (std.mem.eql(u8, rest, "0"))
                "0px"
            else if (std.mem.eql(u8, rest, "2"))
                "2px"
            else if (std.mem.eql(u8, rest, "4"))
                "4px"
            else if (std.mem.eql(u8, rest, "8"))
                "8px"
            else
                try parseArbitraryVal(alloc, rest);
            if (w) |width| {
                return try ResolvedUtility.one(alloc, "border-" ++ pair[1] ++ "-width", width);
            }
            if (try resolveColor(alloc, rest)) |color| {
                return try ResolvedUtility.one(alloc, "border-" ++ pair[1] ++ "-color", color);
            }
        }
    }
    if (std.mem.startsWith(u8, u, "border-")) {
        const rest = u[7..];
        if (try resolveColor(alloc, rest)) |c| return try ResolvedUtility.one(alloc, "border-color", c);
        if (try parseArbitraryVal(alloc, rest)) |arb| return try ResolvedUtility.one(alloc, "border-width", arb);
    }
    if (std.mem.startsWith(u8, u, "ring-")) {
        if (try resolveColor(alloc, u[5..])) |c| return try ResolvedUtility.one(alloc, "--tw-ring-color", c);
    }
    if (std.mem.startsWith(u8, u, "from-")) {
        if (try resolveColor(alloc, u[5..])) |c| {
            return try ResolvedUtility.two(alloc, "--tw-gradient-from", c, "--tw-gradient-stops", "var(--tw-gradient-from), var(--tw-gradient-to, rgb(255 255 255 / 0))");
        }
        return null;
    }
    if (std.mem.startsWith(u8, u, "via-")) {
        if (try resolveColor(alloc, u[4..])) |c| {
            return try ResolvedUtility.one(alloc, "--tw-gradient-stops", try std.fmt.allocPrint(alloc, "var(--tw-gradient-from), {s}, var(--tw-gradient-to, rgb(255 255 255 / 0))", .{c}));
        }
        return null;
    }
    if (std.mem.startsWith(u8, u, "to-")) {
        if (try resolveColor(alloc, u[3..])) |c| return try ResolvedUtility.one(alloc, "--tw-gradient-to", c);
        return null;
    }
    if (std.mem.startsWith(u8, u, "fill-")) {
        if (try resolveColor(alloc, u[5..])) |c| return try ResolvedUtility.one(alloc, "fill", c);
        return null;
    }
    if (std.mem.startsWith(u8, u, "stroke-")) {
        const rest = u[7..];
        if (try resolveColor(alloc, rest)) |c| return try ResolvedUtility.one(alloc, "stroke", c);
        if (std.fmt.parseInt(u32, rest, 10)) |_| return try ResolvedUtility.one(alloc, "stroke-width", rest) else |_| {}
    }

    inline for (.{
        .{ "rounded-t-", "border-top-left-radius", "border-top-right-radius" },
        .{ "rounded-b-", "border-bottom-left-radius", "border-bottom-right-radius" },
        .{ "rounded-l-", "border-top-left-radius", "border-bottom-left-radius" },
        .{ "rounded-r-", "border-top-right-radius", "border-bottom-right-radius" },
    }) |pair| {
        if (std.mem.startsWith(u8, u, pair[0])) {
            const rest = u[pair[0].len..];
            const v = resolveRadius(rest) orelse (try parseArbitraryVal(alloc, rest)) orelse return null;
            return try ResolvedUtility.two(alloc, pair[1], v, pair[2], v);
        }
    }
    if (std.mem.startsWith(u8, u, "rounded-")) {
        const rest = u[8..];
        if (try parseArbitraryVal(alloc, rest)) |arb| return try ResolvedUtility.one(alloc, "border-radius", arb);
        if (resolveRadius(rest)) |v| return try ResolvedUtility.one(alloc, "border-radius", v);
    }
    if (std.mem.startsWith(u8, u, "content-")) {
        const rest = u[8..];
        if (std.mem.eql(u8, rest, "none")) return try ResolvedUtility.one(alloc, "content", "none");
        if (try parseArbitraryVal(alloc, rest)) |arb| return try ResolvedUtility.one(alloc, "content", arb);
    }
    if (std.mem.startsWith(u8, u, "opacity-")) {
        if (try parseAlpha(alloc, u[8..])) |a| return try ResolvedUtility.one(alloc, "opacity", a);
        return null;
    }
    if (std.mem.startsWith(u8, u, "duration-")) {
        const rest = u[9..];
        if (try parseArbitraryVal(alloc, rest)) |arb| return try ResolvedUtility.one(alloc, "transition-duration", arb);
        if (std.fmt.parseInt(u32, rest, 10)) |ms| {
            return try ResolvedUtility.one(alloc, "transition-duration", try std.fmt.allocPrint(alloc, "{d}ms", .{ms}));
        } else |_| {}
    }
    if (std.mem.startsWith(u8, u, "delay-")) {
        const rest = u[6..];
        if (std.fmt.parseInt(u32, rest, 10)) |ms| {
            return try ResolvedUtility.one(alloc, "transition-delay", try std.fmt.allocPrint(alloc, "{d}ms", .{ms}));
        } else |_| {}
    }

    // Transforms
    if (std.mem.startsWith(u8, u, "scale-")) {
        if (std.fmt.parseFloat(f64, u[6..])) |n| {
            return try ResolvedUtility.one(alloc, "transform", try std.fmt.allocPrint(alloc, "scale({d})", .{n / 100.0}));
        } else |_| {}
    }
    if (std.mem.startsWith(u8, u, "rotate-")) {
        if (std.fmt.parseInt(i32, u[7..], 10)) |deg| {
            const d = if (neg) -deg else deg;
            return try ResolvedUtility.one(alloc, "transform", try std.fmt.allocPrint(alloc, "rotate({d}deg)", .{d}));
        } else |_| {}
    }
    if (std.mem.startsWith(u8, u, "translate-x-")) {
        if (try resolveSize(alloc, u[12..])) |v| {
            return try ResolvedUtility.one(alloc, "transform", try std.fmt.allocPrint(alloc, "translateX({s})", .{try applyNeg(alloc, neg, v)}));
        }
        return null;
    }
    if (std.mem.startsWith(u8, u, "translate-y-")) {
        if (try resolveSize(alloc, u[12..])) |v| {
            return try ResolvedUtility.one(alloc, "transform", try std.fmt.allocPrint(alloc, "translateY({s})", .{try applyNeg(alloc, neg, v)}));
        }
        return null;
    }

    if (std.mem.eql(u8, u, "divide-x")) {
        var res = try ResolvedUtility.one(alloc, "border-left-width", "1px");
        res.child_combinator = " > :not([hidden]) ~ :not([hidden])";
        return res;
    }
    if (std.mem.eql(u8, u, "divide-y")) {
        var res = try ResolvedUtility.one(alloc, "border-top-width", "1px");
        res.child_combinator = " > :not([hidden]) ~ :not([hidden])";
        return res;
    }
    if (std.mem.startsWith(u8, u, "divide-")) {
        if (try resolveColor(alloc, u[7..])) |c| {
            var res = try ResolvedUtility.one(alloc, "border-color", c);
            res.child_combinator = " > :not([hidden]) ~ :not([hidden])";
            return res;
        }
    }

    return null;
}

pub fn splitVariantsOutsideBrackets(alloc: std.mem.Allocator, class_token: []const u8) ![]const []const u8 {
    var parts: std.ArrayList([]const u8) = .empty;
    var bracket_depth: usize = 0;
    var start: usize = 0;
    for (class_token, 0..) |c, idx| {
        if (c == '[') {
            bracket_depth += 1;
        } else if (c == ']') {
            if (bracket_depth > 0) bracket_depth -= 1;
        } else if (c == ':' and bracket_depth == 0) {
            try parts.append(alloc, class_token[start..idx]);
            start = idx + 1;
        }
    }
    try parts.append(alloc, class_token[start..]);
    return parts.items;
}

pub fn escapeCssIdent(alloc: std.mem.Allocator, raw: []const u8) ![]const u8 {
    var out: std.ArrayList(u8) = .empty;
    try out.ensureTotalCapacity(alloc, raw.len + 4);
    for (raw) |c| {
        switch (c) {
            ':', '/', '[', ']', '.', '#', '(', ')', '%', '!', ',', '*', '&', '>', '\'', '"', '+' => {
                try out.append(alloc, '\\');
                try out.append(alloc, c);
            },
            else => try out.append(alloc, c),
        }
    }
    return out.items;
}

pub fn breakpointWeightAndQuery(bp: []const u8) ?BreakpointSpec {
    return breakpoint_map.get(bp);
}

pub const BuiltRule = struct {
    weight: u8,
    media_queries: []const []const u8,
    rule: []const u8,
    needs_keyframe: ?[]const u8,
};

pub fn buildRuleWithVariants(
    alloc: std.mem.Allocator,
    selector_base: []const u8,
    variants: []const []const u8,
    important: bool,
    resolved: ResolvedUtility,
    dark_mode: []const u8,
) !?BuiltRule {
    var media_queries: std.ArrayList([]const u8) = .empty;
    var weight: u8 = 0;
    var prefix_sel: std.ArrayList(u8) = .empty;
    var suffix_pseudo: std.ArrayList(u8) = .empty;
    var need_before_after_content = false;

    for (variants) |variant| {
        if (breakpointWeightAndQuery(variant)) |bp| {
            weight = @max(weight, bp.weight);
            try media_queries.append(alloc, bp.query);
        } else if (std.mem.eql(u8, variant, "dark")) {
            if (std.mem.eql(u8, dark_mode, "class")) {
                try prefix_sel.appendSlice(alloc, ".dark ");
            } else {
                try media_queries.append(alloc, "@media (prefers-color-scheme: dark)");
            }
        } else if (try parseArbitraryVal(alloc, variant)) |arb_var| {
            if (std.mem.startsWith(u8, arb_var, "&")) {
                try suffix_pseudo.appendSlice(alloc, arb_var[1..]);
            } else {
                return null;
            }
        } else if (pseudo_suffix_map.get(variant)) |ps| {
            try suffix_pseudo.appendSlice(alloc, ps);
        } else if (std.mem.eql(u8, variant, "group-hover")) {
            try prefix_sel.appendSlice(alloc, ".group:hover ");
        } else if (std.mem.eql(u8, variant, "group-focus")) {
            try prefix_sel.appendSlice(alloc, ".group:focus ");
        } else if (std.mem.eql(u8, variant, "group-active")) {
            try prefix_sel.appendSlice(alloc, ".group:active ");
        } else if (std.mem.eql(u8, variant, "peer-checked")) {
            try prefix_sel.appendSlice(alloc, ".peer:checked ~ ");
        } else if (std.mem.eql(u8, variant, "peer-focus")) {
            try prefix_sel.appendSlice(alloc, ".peer:focus ~ ");
        } else if (std.mem.eql(u8, variant, "before")) {
            try suffix_pseudo.appendSlice(alloc, "::before");
            need_before_after_content = true;
        } else if (std.mem.eql(u8, variant, "after")) {
            try suffix_pseudo.appendSlice(alloc, "::after");
            need_before_after_content = true;
        } else {
            return null;
        }
    }

    var rule_buf: std.ArrayList(u8) = .empty;
    try rule_buf.appendSlice(alloc, prefix_sel.items);
    try rule_buf.appendSlice(alloc, selector_base);
    try rule_buf.appendSlice(alloc, suffix_pseudo.items);
    if (resolved.child_combinator) |cc| {
        try rule_buf.appendSlice(alloc, cc);
    }
    try rule_buf.appendSlice(alloc, " { ");

    var has_content = false;
    for (resolved.decls) |d| {
        if (std.mem.eql(u8, d.prop, "content")) {
            has_content = true;
            break;
        }
    }
    const imp = if (important) " !important" else "";
    var first = true;
    if (need_before_after_content and !has_content) {
        try rule_buf.appendSlice(alloc, "content: \"\"");
        try rule_buf.appendSlice(alloc, imp);
        try rule_buf.append(alloc, ';');
        first = false;
    }
    for (resolved.decls) |d| {
        if (!first) try rule_buf.append(alloc, ' ');
        first = false;
        try rule_buf.appendSlice(alloc, d.prop);
        try rule_buf.appendSlice(alloc, ": ");
        try rule_buf.appendSlice(alloc, d.val);
        try rule_buf.appendSlice(alloc, imp);
        try rule_buf.append(alloc, ';');
    }
    try rule_buf.appendSlice(alloc, " }");

    return .{
        .weight = weight,
        .media_queries = media_queries.items,
        .rule = rule_buf.items,
        .needs_keyframe = resolved.needs_keyframe,
    };
}

fn pushTokens(
    alloc: std.mem.Allocator,
    chunk: []const u8,
    out: *std.ArrayList([]const u8),
    seen: *std.StringHashMap(void),
) !void {
    var it = std.mem.tokenizeAny(u8, chunk, " \t\n\r");
    while (it.next()) |tok| {
        if (!seen.contains(tok)) {
            try seen.put(tok, {});
            try out.append(alloc, tok);
        }
    }
}

pub fn extractQuotedTokensFromExpr(
    alloc: std.mem.Allocator,
    expr: []const u8,
    out: *std.ArrayList([]const u8),
    seen: *std.StringHashMap(void),
) !void {
    var i: usize = 0;
    while (i < expr.len) {
        const c = expr[i];
        if (c == '`') {
            i += 1;
            var static_chunk: std.ArrayList(u8) = .empty;
            while (i < expr.len) {
                const sc = expr[i];
                if (sc == '\\' and i + 1 < expr.len) {
                    i += 1;
                    try static_chunk.append(alloc, expr[i]);
                    i += 1;
                    continue;
                }
                if (sc == '$' and i + 1 < expr.len and expr[i + 1] == '{') {
                    try pushTokens(alloc, static_chunk.items, out, seen);
                    static_chunk.clearRetainingCapacity();
                    i += 2;
                    const inner_start = i;
                    var inner_end = i;
                    var depth: usize = 1;
                    var in_q: ?u8 = null;
                    var esc = false;
                    while (i < expr.len) {
                        const ic = expr[i];
                        if (in_q) |iq| {
                            if (esc) {
                                esc = false;
                            } else if (ic == '\\') {
                                esc = true;
                            } else if (ic == iq) {
                                in_q = null;
                            }
                        } else if (ic == '"' or ic == '\'' or ic == '`') {
                            in_q = ic;
                        } else if (ic == '{') {
                            depth += 1;
                        } else if (ic == '}') {
                            depth -= 1;
                            if (depth == 0) {
                                inner_end = i;
                                i += 1;
                                break;
                            }
                        }
                        i += 1;
                        inner_end = i;
                    }
                    try extractQuotedTokensFromExpr(alloc, expr[inner_start..inner_end], out, seen);
                    continue;
                }
                if (sc == '`') {
                    i += 1;
                    break;
                }
                try static_chunk.append(alloc, sc);
                i += 1;
            }
            try pushTokens(alloc, static_chunk.items, out, seen);
        } else if (c == '"' or c == '\'') {
            const q = c;
            i += 1;
            var s: std.ArrayList(u8) = .empty;
            while (i < expr.len) {
                const sc = expr[i];
                if (sc == '\\' and i + 1 < expr.len) {
                    i += 1;
                    try s.append(alloc, expr[i]);
                    i += 1;
                    continue;
                }
                if (sc == q) {
                    i += 1;
                    break;
                }
                try s.append(alloc, sc);
                i += 1;
            }
            try pushTokens(alloc, s.items, out, seen);
        } else {
            i += 1;
        }
    }
}

pub fn keyframeCss(name: []const u8) []const u8 {
    if (std.mem.eql(u8, name, "spin")) return "@keyframes spin { to { transform: rotate(360deg); } }";
    if (std.mem.eql(u8, name, "ping")) return "@keyframes ping { 75%, 100% { transform: scale(2); opacity: 0; } }";
    if (std.mem.eql(u8, name, "pulse")) return "@keyframes pulse { 50% { opacity: .5; } }";
    if (std.mem.eql(u8, name, "bounce")) return "@keyframes bounce { 0%, 100% { transform: translateY(-25%); animation-timing-function: cubic-bezier(0.8,0,1,1); } 50% { transform: none; animation-timing-function: cubic-bezier(0,0,0.2,1); } }";
    return "";
}

fn compileSingleUtilityRule(
    alloc: std.mem.Allocator,
    full_class: []const u8,
    config: *const cfg_types.TailwindConfig,
) !?BuiltRule {
    const parts = try splitVariantsOutsideBrackets(alloc, full_class);
    if (parts.len == 0) return null;
    const raw_util = parts[parts.len - 1];
    var important = false;
    var clean_util = raw_util;
    if (std.mem.startsWith(u8, raw_util, "!")) {
        important = true;
        clean_util = raw_util[1..];
    } else if (parts.len == 1 and std.mem.startsWith(u8, parts[0], "!")) {
        important = true;
        clean_util = parts[0][1..];
    }
    const resolved = (try resolveUtility(alloc, clean_util)) orelse return null;
    const escaped = try escapeCssIdent(alloc, full_class);
    const sel_base = try std.fmt.allocPrint(alloc, ".{s}", .{escaped});
    return try buildRuleWithVariants(alloc, sel_base, parts[0 .. parts.len - 1], important, resolved, config.dark_mode);
}

fn walkNodesClasses(
    alloc: std.mem.Allocator,
    nodes: []const ast.Node,
    out: *std.ArrayList([]const u8),
    seen: *std.StringHashMap(void),
) !void {
    for (nodes) |node| {
        for (node.attributes) |attr| {
            if (std.mem.eql(u8, attr.name, "class")) {
                if (attr.value.len >= 2 and attr.value[0] == '{' and attr.value[attr.value.len - 1] == '}') {
                    try extractQuotedTokensFromExpr(alloc, attr.value, out, seen);
                } else {
                    try pushTokens(alloc, attr.value, out, seen);
                }
            }
        }
        if (node.node_type == .dynamic_text and std.mem.find(u8, node.content, "class") != null) {
            try extractQuotedTokensFromExpr(alloc, node.content, out, seen);
        }
        try walkNodesClasses(alloc, node.children, out, seen);
        try walkNodesClasses(alloc, node.consequent, out, seen);
        try walkNodesClasses(alloc, node.alternate, out, seen);
    }
}

pub fn collectCandidateClasses(alloc: std.mem.Allocator, comp: *const ast.Component) ![]const []const u8 {
    var out: std.ArrayList([]const u8) = .empty;
    var seen = std.StringHashMap(void).init(alloc);
    try walkNodesClasses(alloc, comp.root_nodes, &out, &seen);
    return out.items;
}

pub const Bucket = struct {
    layer: u8,
    weight: u8,
    mqs: []const []const u8,
    rules: std.ArrayList([]const u8),
};

pub fn bucketLess(_: void, a: Bucket, b: Bucket) bool {
    if (a.layer != b.layer) return a.layer < b.layer;
    if (a.weight != b.weight) return a.weight < b.weight;
    const min_len = @min(a.mqs.len, b.mqs.len);
    for (0..min_len) |i| {
        const ord = std.mem.order(u8, a.mqs[i], b.mqs[i]);
        if (ord != .eq) return ord == .lt;
    }
    return a.mqs.len < b.mqs.len;
}

pub fn mqsKey(alloc: std.mem.Allocator, layer: u8, weight: u8, mqs: []const []const u8) ![]const u8 {
    var k: std.ArrayList(u8) = .empty;
    try k.append(alloc, layer);
    try k.append(alloc, weight);
    for (mqs) |m| {
        try k.append(alloc, 0);
        try k.appendSlice(alloc, m);
    }
    return k.items;
}

pub fn expandApplyDirectives(
    alloc: std.mem.Allocator,
    raw_css: []const u8,
    keyframes: *std.StringHashMap(void),
) !struct { css: []const u8, had_tw: bool } {
    var out: std.ArrayList(u8) = .empty;
    var had_tw = false;

    var lines = std.mem.splitScalar(u8, raw_css, '\n');
    while (lines.next()) |raw_line| {
        const line = std.mem.trimEnd(u8, raw_line, "\r");
        const trimmed = std.mem.trim(u8, line, " \t");
        if (std.mem.eql(u8, trimmed, "@tailwind base;") or
            std.mem.eql(u8, trimmed, "@tailwind components;") or
            std.mem.eql(u8, trimmed, "@tailwind utilities;") or
            std.mem.eql(u8, trimmed, "@import \"tailwindcss\";") or
            std.mem.eql(u8, trimmed, "@import 'tailwindcss';"))
        {
            had_tw = true;
            continue;
        }
        if (std.mem.startsWith(u8, trimmed, "@apply ")) {
            had_tw = true;
            const tokens_str = std.mem.trim(u8, std.mem.trimEnd(u8, trimmed["@apply ".len..], "; \t"), " \t");
            var ws_end: usize = 0;
            while (ws_end < line.len and (line[ws_end] == ' ' or line[ws_end] == '\t')) ws_end += 1;
            const indent = line[0..ws_end];
            var it = std.mem.tokenizeAny(u8, tokens_str, " \t");
            while (it.next()) |tok| {
                if (try resolveUtility(alloc, tok)) |resolved| {
                    if (resolved.needs_keyframe) |kf| try keyframes.put(kf, {});
                    for (resolved.decls) |d| {
                        try out.appendSlice(alloc, indent);
                        try out.appendSlice(alloc, d.prop);
                        try out.appendSlice(alloc, ": ");
                        try out.appendSlice(alloc, d.val);
                        try out.appendSlice(alloc, ";\n");
                    }
                }
            }
            continue;
        }
        try out.appendSlice(alloc, line);
        try out.append(alloc, '\n');
    }
    return .{ .css = std.mem.trim(u8, out.items, " \t\r\n"), .had_tw = had_tw };
}

pub fn compileTailwind(
    alloc: std.mem.Allocator,
    io: ?Io,
    comp: *const ast.Component,
    config: *const cfg_types.TailwindConfig,
    project_dir_path: ?[]const u8,
) !TailwindOutput {
    var keyframes = std.StringHashMap(void).init(alloc);
    const expanded = try expandApplyDirectives(alloc, comp.styles, &keyframes);

    if (!config.enabled or std.mem.eql(u8, config.mode, "off")) {
        return .{
            .processed_custom_style = expanded.css,
            .tailwind_base = "",
            .tailwind_utilities = "",
            .utility_count = 0,
        };
    }

    if (std.mem.eql(u8, config.mode, "cli")) {
        if (project_dir_path) |dir_p| {
            if (io) |io_val| {
                const cli_css = try runExternalTailwindCli(alloc, io_val, dir_p, expanded.css);
                return .{
                    .processed_custom_style = expanded.css,
                    .tailwind_base = "",
                    .tailwind_utilities = cli_css,
                    .utility_count = 1,
                };
            }
        }
    }

    const candidates = try collectCandidateClasses(alloc, comp);
    var buckets: std.ArrayList(Bucket) = .empty;
    var bucket_idx_map = std.StringHashMap(usize).init(alloc);
    var utility_count: usize = 0;

    for (candidates) |cls| {
        if (try compileSingleUtilityRule(alloc, cls, config)) |built| {
            utility_count += 1;
            if (built.needs_keyframe) |kf| try keyframes.put(kf, {});
            const key = try mqsKey(alloc, 0, built.weight, built.media_queries);
            if (bucket_idx_map.get(key)) |idx| {
                try buckets.items[idx].rules.append(alloc, built.rule);
            } else {
                const new_idx = buckets.items.len;
                var rules: std.ArrayList([]const u8) = .empty;
                try rules.append(alloc, built.rule);
                try buckets.append(alloc, .{
                    .layer = 0,
                    .weight = built.weight,
                    .mqs = built.media_queries,
                    .rules = rules,
                });
                try bucket_idx_map.put(key, new_idx);
            }
        }
    }

    const should_emit_base = config.preflight and (utility_count > 0 or expanded.had_tw or config.explicit);
    const base_css = if (should_emit_base) preflight_css else "";

    std.mem.sort(Bucket, buckets.items, {}, bucketLess);

    var util_css: std.ArrayList(u8) = .empty;
    if (keyframes.count() > 0) {
        var kfs: std.ArrayList([]const u8) = .empty;
        var kit = keyframes.keyIterator();
        while (kit.next()) |k| try kfs.append(alloc, k.*);
        std.mem.sort([]const u8, kfs.items, {}, struct {
            fn lt(_: void, a: []const u8, b: []const u8) bool {
                return std.mem.order(u8, a, b) == .lt;
            }
        }.lt);
        for (kfs.items) |kf| {
            const c = keyframeCss(kf);
            if (c.len > 0) {
                try util_css.appendSlice(alloc, c);
                try util_css.append(alloc, '\n');
            }
        }
    }

    for (buckets.items) |b| {
        const indent: []const u8 = if (b.mqs.len == 0) "" else "  ";
        for (b.mqs) |mq| {
            try util_css.appendSlice(alloc, mq);
            try util_css.appendSlice(alloc, " {\n");
        }
        for (b.rules.items) |rule| {
            try util_css.appendSlice(alloc, indent);
            try util_css.appendSlice(alloc, rule);
            try util_css.append(alloc, '\n');
        }
        for (b.mqs) |_| {
            try util_css.appendSlice(alloc, "}\n");
        }
    }

    return .{
        .processed_custom_style = expanded.css,
        .tailwind_base = base_css,
        .tailwind_utilities = std.mem.trimEnd(u8, util_css.items, " \t\r\n"),
        .utility_count = utility_count,
    };
}

fn runExternalTailwindCli(
    alloc: std.mem.Allocator,
    io: Io,
    dir_p: []const u8,
    custom_css: []const u8,
) ![]const u8 {
    const cwd = Io.Dir.cwd();
    const tmp_dir_rel = try Io.Dir.path.join(alloc, &.{ dir_p, ".zvelte", "tw_tmp" });
    try cwd.createDirPath(io, tmp_dir_rel);

    const in_path = try Io.Dir.path.join(alloc, &.{ tmp_dir_rel, "input.css" });
    const out_path = try Io.Dir.path.join(alloc, &.{ tmp_dir_rel, "output.css" });
    const content_path = try Io.Dir.path.join(alloc, &.{ dir_p, "app.zvelte" });
    const in_css = try std.fmt.allocPrint(alloc, "@tailwind base;\n@tailwind components;\n@tailwind utilities;\n{s}", .{custom_css});
    try cwd.writeFile(io, .{ .sub_path = in_path, .data = in_css });

    const res = try std.process.run(alloc, io, .{
        .argv = &.{ "tailwindcss", "-i", in_path, "-o", out_path, "--content", content_path, "--minify" },
    });
    switch (res.term) {
        .exited => |code| if (code != 0) return error.ExternalCliFailed,
        else => return error.ExternalCliFailed,
    }
    const generated = try cwd.readFileAlloc(io, out_path, alloc, .unlimited);
    cwd.deleteTree(io, tmp_dir_rel) catch {};
    return generated;
}

test "tailwind palette, spacing, and variants" {
    var arena = std.heap.ArenaAllocator.init(std.testing.allocator);
    defer arena.deinit();
    const alloc = arena.allocator();

    const parser = @import("../source/parser.zig");
    const comp = try parser.parseComponent(alloc,
        \\<div class="flex items-center p-4 bg-slate-900/50 hover:text-sky-400 md:grid-cols-2 -mt-4">Hi</div>
    );
    const cfg = cfg_types.TailwindConfig{ .explicit = true };
    const out = try compileTailwind(alloc, null, &comp, &cfg, null);
    try std.testing.expectEqual(@as(usize, 7), out.utility_count);
    try std.testing.expect(std.mem.find(u8, out.tailwind_utilities, "rgb(15 23 42 / 0.5)") != null);
    try std.testing.expect(std.mem.find(u8, out.tailwind_utilities, ".hover\\:text-sky-400:hover") != null);
    try std.testing.expect(std.mem.find(u8, out.tailwind_utilities, "@media (min-width: 768px)") != null);
    try std.testing.expect(std.mem.find(u8, out.tailwind_utilities, "margin-top: -1rem;") != null);
}
