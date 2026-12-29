// Zig 0.14.1. Nuwa resolves boards, partitions and input files into plan.json.
// macOS uses zig cc/LLD with the target runtime. ARM GCC is an optional backend.
const std = @import("std");
const Build = std.Build;
const Run = Build.Step.Run;
const Str = []const u8;
const Group = struct {
    archive: Str,
    sources: []const Str,
    flags: []const Str,
};
const Plan = struct {
    sdk: Str,
    project: Str,
    tools: Str,
    zig_cc: bool,
    adapter: Str,
    base: Str,
    product: Str,
    name: Str,
    version: Str,
    defs: []const Str,
    cflags: []const Str,
    groups: []const Group,
    libraries: []const Str,
    default_ini: Str,
    io_ini: Str,
    default_config: ?Str,
    pin_config: ?Str,
    python: ?Str,
};

fn file(path: Str) Build.LazyPath {
    return .{ .cwd_relative = path };
}

const Graph = struct {
    b: *Build,
    p: Plan,
    fn out(g: Graph, name: Str) Str {
        return g.b.getInstallPath(.prefix, name);
    }
    fn baseFile(g: Graph, name: Str) Str {
        return g.b.pathJoin(&.{ g.p.sdk, "components/basePkg", g.p.base, name });
    }
    fn artifact(g: Graph, ext: Str) Str {
        return g.out(g.b.fmt("{s}.{s}", .{ g.p.name, ext }));
    }
    fn tool(g: Graph, name: Str) Str {
        return g.b.fmt("{s}/bin/arm-none-eabi-{s}{s}", .{ g.p.tools, name, @import("builtin").target.exeFileExt() });
    }
    fn compiler(g: Graph, depfile: bool) *Run {
        if (g.p.zig_cc) {
            const cc = g.b.addSystemCommand(&.{ g.b.graph.zig_exe, "cc", "-target", "thumb-freestanding-eabi", "-mcpu=cortex_m3" });
            // The SDK typedefs and newlib use long for the 32-bit integer types.
            cc.addArgs(&.{
                "-ffreestanding",                                     "-fshort-enums",                   "-fno-sanitize=all",                      "-fno-stack-protector",
                "-fno-unwind-tables",                                 "-fno-asynchronous-unwind-tables", "-fno-pic",                               "-U__INT32_TYPE__",
                "-D__INT32_TYPE__=long",                              "-U__UINT32_TYPE__",               "-D__UINT32_TYPE__=unsigned long",        "-U__INT_LEAST32_TYPE__",
                "-D__INT_LEAST32_TYPE__=long",                        "-U__UINT_LEAST32_TYPE__",         "-D__UINT_LEAST32_TYPE__=unsigned long",  "-isystem",
                g.b.pathJoin(&.{ g.p.tools, "include/newlib-nano" }), "-isystem",                        g.b.pathJoin(&.{ g.p.tools, "include" }),
            });
            cc.addArgs(g.p.defs);
            return cc;
        }
        const cmd = if (depfile and @import("builtin").os.tag == .windows)
            g.b.addSystemCommand(&.{ g.p.adapter, "__cc", g.tool("gcc") })
        else
            g.b.addSystemCommand(&.{g.tool("gcc")});
        cmd.addArgs(&.{ "-mcpu=cortex-m3", "-mthumb" });
        cmd.addArgs(g.p.defs);
        return cmd;
    }
    fn config(g: Graph, name: Str, ini: Str, cached: ?Str, dest: Str) *Build.Step {
        if (cached) |src| return &g.b.addInstallFile(file(src), dest).step;
        const cmd = if (g.p.python) |python|
            g.b.addSystemCommand(&.{ python, g.b.fmt("{s}/tools/precfg/{s}.py", .{ g.p.sdk, name }) })
        else
            g.b.addSystemCommand(&.{g.b.fmt("{s}/tools/precfg/{s}.exe", .{ g.p.sdk, name })});
        cmd.addArgs(&.{ "-i", ini, "-o", g.out(dest) });
        cmd.setName(name);
        return &cmd.step;
    }

    fn compile(g: Graph, source: Str, flags: []const Str, prep: *Build.Step) Build.LazyPath {
        const cc = g.compiler(true);
        const stem = std.fs.path.stem(source);
        cc.setCwd(file(g.p.project)); // Relative paths in assembler .incbin directives.
        cc.setName(g.b.fmt("CC {s}", .{std.fs.path.basename(source)}));
        cc.addArgs(&.{ "-std=gnu99", "-Os", "-ffunction-sections", "-fdata-sections", "-Wall", "-Wno-main", g.b.fmt("-D__CURRENT_FILE_NAME__={s}", .{stem}) });
        if (g.p.zig_cc) {
            // This SDK driver calls memcmp without including its declaration.
            if (std.mem.endsWith(u8, source, "/bl6178/fw_update.c")) cc.addArgs(&.{ "-include", "string.h" });
        } else {
            cc.addArgs(&.{ "-nostartfiles", "-mapcs-frame", "-specs=nano.specs", "-fno-isolate-erroneous-paths-dereference", "-freorder-blocks-algorithm=stc" });
        }
        cc.addArgs(g.p.cflags);
        cc.addArgs(flags);
        cc.addArgs(&.{ "-MMD", "-MT", "object", "-MF" });
        _ = cc.addDepFileOutputArg("headers.d");
        cc.addArg("-c");
        cc.addFileArg(file(source));
        cc.addArg("-o");
        cc.step.dependOn(prep);
        return cc.addOutputFileArg(g.b.fmt("{s}.o", .{stem}));
    }

    fn group(g: Graph, lib: Group, prep: *Build.Step, link: *Run) void {
        if (lib.archive.len == 0) {
            for (lib.sources) |src| link.addFileArg(g.compile(src, lib.flags, prep));
            return;
        }
        // An LVGL archive exceeds the Windows command line limit. Put the
        // exact current object list in a response file, including on Unix.
        const ar = if (g.p.zig_cc) g.b.addSystemCommand(&.{ g.b.graph.zig_exe, "ar", "rcs" }) else g.b.addSystemCommand(&.{ g.tool("gcc-ar"), "rcs" });
        ar.setName(g.b.fmt("AR {s}", .{lib.archive}));
        const result = ar.addOutputFileArg(lib.archive);
        var list = std.ArrayList(u8).init(g.b.allocator);
        for (lib.sources, 0..) |source, index| {
            const obj = g.compile(source, lib.flags, prep);
            const rel = g.b.fmt("obj/{s}/{d}/{s}.o", .{ lib.archive, index, std.fs.path.stem(source) });
            const copy = g.b.addInstallFile(obj, rel);
            ar.step.dependOn(&copy.step);
            ar.addFileInput(obj);
            const path = g.b.dupe(g.out(rel));
            std.mem.replaceScalar(u8, path, '\\', '/');
            list.writer().print("\"{s}\"\n", .{path}) catch @panic("out of memory");
        }
        const rsp = g.b.addWriteFiles().add("objects.rsp", list.items);
        ar.addPrefixedFileArg("@", rsp);
        link.addFileArg(result);
    }

    fn pack(g: Graph, app: bool) *Run {
        const cmd = g.b.addSystemCommand(&.{ g.p.adapter, "pack", "-M" });
        cmd.setName(if (app) "Nuwa application package" else "Nuwa base package");
        cmd.addArgs(&.{
            "-input", g.baseFile("ap_bootloader.bin"), "-addrname", "BL_PKGIMG_LNA", "-flashsize", "BOOTLOADER_PKGIMG_LIMIT_SIZE",
            "-input", g.baseFile("ap_lierda_app.bin"), "-addrname", "AP_PKGIMG_LNA", "-flashsize", "AP_PKGIMG_LIMIT_SIZE",
            "-input", g.baseFile("cp-demo-flash.bin"), "-addrname", "CP_PKGIMG_LNA", "-flashsize", "CP_PKGIMG_LIMIT_SIZE",
        });
        if (app) cmd.addArgs(&.{ "-input", g.artifact("bin"), "-addrname", "PKGFLXAPP_APP0_LNA", "-flashsize", "PKGFLXAPP_APP0_SIZE" });
        const dest = if (app) g.b.fmt("{s}_{s}.binpkg", .{ g.p.name, g.p.version }) else g.b.fmt("{s}_base.binpkg", .{g.p.base});
        cmd.addArgs(&.{
            "-pkgmode", "1",                                                          "-banoldtool", "1",         "-productname", g.p.product,
            "-def",     if (app) g.out("mem_map.txt") else g.baseFile("mem_map.txt"), "-outfile",    g.out(dest),
        });
        return cmd;
    }
};

pub fn build(b: *Build) !void {
    const data = try b.build_root.handle.readFileAlloc(b.allocator, "plan.json", 16 * 1024 * 1024);
    const p = try std.json.parseFromSliceLeaky(Plan, b.allocator, data, .{});
    const g: Graph = .{ .b = b, .p = p };
    const prep = b.step("config", "Generate pin and default configuration");
    prep.dependOn(g.config("defaultCfg", p.default_ini, p.default_config, "components/precfg/src/defaultini.h"));
    prep.dependOn(g.config("ioResource", p.io_ini, p.pin_config, "components/precfg/src/pin.c"));

    const map = g.compiler(false);
    map.setName("Memory map");
    map.addArgs(&.{ "-x", "c", "-E", "-dM", "-P", b.pathJoin(&.{ p.sdk, "components/kernel/include/mem_map.h" }), "-o", g.out("mem_map.txt") });
    const script = g.compiler(false);
    script.setName("Linker script");
    script.addArgs(p.cflags);
    script.addArgs(&.{ "-x", "assembler-with-cpp", "-E", "-P", if (p.zig_cc) b.pathFromRoot("app-zig.ld") else b.pathJoin(&.{ p.sdk, "components/kernel/app.ld" }), "-o", g.artifact("lds") });
    const link = if (p.zig_cc) b.addSystemCommand(&.{ b.graph.zig_exe, "ld.lld" }) else b.addSystemCommand(&.{g.tool("gcc")});
    link.setName("LINK");
    link.step.dependOn(&script.step);
    link.addArgs(&.{ "-T", g.artifact("lds"), "-o", g.artifact("elf"), "-u", "_scanf_float", "-u", "_printf_float" });
    if (p.zig_cc) {
        link.addArgs(&.{ "-e", "main", "--print-memory-usage", "--gc-sections", "--allow-multiple-definition", "--start-group" });
    } else {
        link.addArgs(&.{ "-Wl,--print-memory-usage", "-Wl,--gc-sections", "-Wl,--allow-multiple-definition", "-Wl,--start-group" });
    }
    for (p.groups) |lib| g.group(lib, prep, link);
    link.addArgs(p.libraries);
    if (p.zig_cc) {
        for ([_]Str{ "libgcc.a", "libc_nano.a", "libm.a" }) |name| link.addFileArg(file(b.pathJoin(&.{ p.tools, "lib", name })));
        link.addArgs(&.{ "--end-group", b.fmt("-Map={s}", .{g.artifact("map")}), "--no-undefined" });
    } else {
        // Preserve the SDK GCC link recipe including its default CRT.
        link.addArgs(&.{
            b.fmt("-Wl,{s}/lib/gcc/arm-none-eabi/10.2.1/thumb/v7-m/nofp/libgcc.a", .{p.tools}),
            b.fmt("-Wl,{s}/arm-none-eabi/lib/thumb/v7-m/nofp/libc_nano.a", .{p.tools}),
            b.fmt("-Wl,{s}/arm-none-eabi/lib/thumb/v7-m/nofp/libm.a", .{p.tools}),
        });
        link.addArgs(&.{ "-lm", "-lc", "-Wl,--end-group", b.fmt("-Wl,-Map={s}", .{g.artifact("map")}), "-Wl,--no-undefined" });
    }
    const bin = if (p.zig_cc) b.addSystemCommand(&.{ b.graph.zig_exe, "objcopy" }) else b.addSystemCommand(&.{g.tool("objcopy")});
    bin.addArgs(&.{ "-O", "binary", g.artifact("elf"), g.artifact("bin") });
    bin.step.dependOn(&link.step);
    if (!p.zig_cc) {
        const size = b.addSystemCommand(&.{ g.tool("size"), g.artifact("elf") });
        size.step.dependOn(&link.step);
        b.getInstallStep().dependOn(&size.step);
    }
    const base = g.pack(false);
    const app = g.pack(true);
    app.step.dependOn(&map.step);
    app.step.dependOn(&bin.step);
    app.step.dependOn(&base.step);
    b.getInstallStep().dependOn(&app.step);
    b.getInstallStep().dependOn(&b.addInstallFile(file(g.baseFile("comdb.txt")), "comdb.txt").step);
}
