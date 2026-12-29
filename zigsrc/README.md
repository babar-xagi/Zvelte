# ⚡ Zvelte in Zig

Build the Zvelte compiler and server in Zig. The CLI compiles `.zvelte` components into HTML, CSS, browser JavaScript and optional WASM, and exposes allowlisted Python functions as RPC endpoints. This port started at commit `26ff07a` and now shares the 0.8.0 release version with the Rust CLI. Its production server, compiler and browser runtime are built from this directory. The [Rust implementation](../src) is independent.

[Rust and Zig results](../benchmark/four/RESULTS.md) · [Production example](../examples/11-orders-api/README.md) · [Test coverage](../tests/summary.md)

## Build and run

Use Linux (Ubuntu or WSL2), Zig 0.17.1, a C toolchain, glibc, pkg-config, OpenSSL and CPython development headers. On Ubuntu the packages are `pkg-config libssl-dev python3-dev`. Check that `pkg-config --modversion python3-embed` works. This checkout was tested with CPython 3.14. From this directory run

```bash
zig build test --summary all
zig build -Doptimize=ReleaseFast -Dstrip=true
./zig-out/bin/zvelte --version
./zig-out/bin/zvelte new demo
./zig-out/bin/zvelte check demo
./zig-out/bin/zvelte build demo
./zig-out/bin/zvelte dev demo
```

The output is `zig-out/bin/zvelte`. Production assets go to the project's configured output directory. The development server uses `.zvelte/dev`. Stop it with Ctrl+C. The `clean` command removes generated output and caches, so configure dedicated output directories. Use debug builds for compiler development with safety checks enabled.

The compiler runs without a Rust Zvelte binary or Node. The Python worker needs Python, native Rust user code needs rustc, and external CSS CLI mode needs its selected tools. A scalar Rust WASM block can use an available rustc wasm32 target. The built-in emitter handles the Zvelte memory DSL. The repository's existing Python wheel builder accepts the Zig binary through `--binary`.

## 🐍 Python UI in Zig

From `zigsrc` run the Python task list.

```bash
./zig-out/bin/zvelte dev ../examples/python-frontend
```

Use [the same component syntax as Rust](../docs/PYTHON_FRONTEND.md). A short `<script lang="py">` in a UI component compiles to JavaScript. Mark backend logic with `context="server"`. Review existing components before upgrading, since inferred client code and initial values become public.

The [native parser](src/source/python_fast.zig) handles simple state, props, imports through `component()`, straight-line functions, lists, calls, arithmetic and inline assignments. It borrows the source text and uses bounded temporary storage. Complex scripts such as loops, comprehensions and async handlers use the [CPython syntax adapter](src/source/pyast.c). A partial parse or exhausted temporary buffer also falls back. Both paths use the same [Zig validation and JavaScript generation](src/source/python.zig). Neither executes user code during parsing.

See [build time and peak memory](../benchmark/bun/zig-builds.html) and [sample ranges](../benchmark/bun/ZIG_BUILDS.md). The native parser avoids interpreter startup for five of the six example apps. The task list still uses CPython.

The binary links the system Python library, so keep the matching shared library and standard library available on the build host. Static browser output runs without Python. This change is local to the Zig build. The PyPI wheel still contains Rust.

The [dependency scanner](src/compiler/dependencies.zig) tracks scalar fields, nested paths, constant indexes and recognized combinations. Unknown calls and dynamic indexes take the conservative path. With maps disabled, matching arithmetic elements share an update loop. The development server caches parsed files and uses [incremental compilation](src/compiler/incremental.zig) for compatible text and Python function changes. A change to the state declarations, server functions, lifecycle or template structure can cause a reload. SSR and prerendered routes use full reloads.

[Optimized Zig vs Bun + Svelte](../benchmark/bun/zig-vs-svelte/index.html) · [Timing ranges](../benchmark/bun/zig-vs-svelte/REPORT.md)

[Compare both compilers with Bun + Svelte](../benchmark/bun/REPORT.md) · [Interactive report](../benchmark/bun/index.html)

## 🔐 Running a production build

```bash
./zig-out/bin/zvelte start --help
./zig-out/bin/zvelte start demo --host 127.0.0.1 --port 3000 --allow greeting,calculate_square
```

Use `build` first. Static files are read from the build manifest. Check `/healthz` and `/readyz` for process and worker status. For database calls follow the [orders example](../examples/11-orders-api/README.md) with the Zig binary in place of the Rust CLI. Use the same method allowlist and serialize the write methods. Keep database files and keys outside public assets. On a non-loopback interface, RPC requires TLS, authentication and a rate limit.

The Linux server uses POSIX sockets and OpenSSL through [a C adapter](src/server/platform.c). It accepts up to 256 connections, with a thread per connection. The Python pool supports 1–32 workers, a bounded queue, timeouts, replacement of failed workers and serialized calls. The server supports HTTP/1.1 with fixed-length request bodies, SSE and masked, unfragmented WebSocket text frames up to 256 KiB. It does not implement HTTP/2 or chunked request uploads. See [the server code](src/server/main.zig) for flags and limits. Validate deployment settings and load on your target host.

## Code map

| Area | Implementation |
| --- | --- |
| CLI and configuration | [Commands](src/cli/args.zig), [scaffolding](src/cli/scaffold.zig), [TOML](src/config/toml_parser.zig) |
| Front end | [AST](src/source/ast.zig), [parser](src/source/parser.zig), [validation](src/semantic/analyzer.zig) |
| Graph and output | [Imports, scopes, source maps](src/compiler/components.zig), [build pipeline](src/compiler/codegen.zig), [client runtime and templates](src/compiler/js_codegen.zig) |
| CSS | [Tailwind utilities](src/compiler/tailwind.zig), [UnoCSS](src/compiler/unocss.zig), [minification](src/compiler/minify.zig) |
| Routing | [Browser router](src/compiler/router.js), [static renderer](src/compiler/ssr.zig), [expression evaluator](src/compiler/expr.zig) |
| Production | [HTTP and RPC](src/server/main.zig), [authentication and rate limiting](src/server/access.zig), [worker pool](src/server/pool.zig), [assets](src/server/assets.zig) |
| Development | [Watcher and HTTP](src/devserver/server.zig), [WebSockets](src/devserver/websocket.zig), [client RPC](src/compiler/rpc.js) |
| Interop | [Native ABI](src/compiler/native_compiler.zig), [WASM compiler](src/compiler/wasm_compiler.zig), [JS bridge](src/compiler/wasm.js.fmt) |

JS runtime fragments are embedded at compile time. They run in the browser. The compiler does its parsing, semantic checks, static rendering, bytecode generation, minification and file emission in Zig.

## Implementation choices

- Reuse keyed DOM rows and their focus, skip unchanged attributes and preserve form input during hydration. The [runtime](src/compiler/runtime) is embedded in the binary.
- Parse the build config once. Pass it through validation and generation.
- Write frequent JavaScript fragments from a stack buffer and transfer the root buffer into the bundle. Skip line mapping when maps are disabled.
- Reset temporary arenas across sibling factories and prerendered pages. The in-process benchmark reuses arena capacity between calls.
- Buffer worker output and use one lock per worker exchange to prevent interleaved replies. Each WebSocket runs in an I/O task.
- Use WASM bulk memory copy, a growing aligned heap, and conditional WASI imports. The bridge converts string and JSON inputs into pointer and length pairs.

## Verification and boundaries

```bash
python3 tests/integration.py
python3 ../tests/production.py "$PWD/zig-out/bin/zvelte"
python3 ../tests/secure.py "$PWD/zig-out/bin/zvelte"
(cd ../benchmark && export ZVELTE_BIN=../zigsrc/zig-out/bin/zvelte && node checks/runtime.mjs && node examples.mjs)
```

This release check uses temporary copies of the twelve numbered examples and fixtures from [the Rust tests](../tests/comprehensive_tests.rs). It needs Node with WebSocket support, Python 3, rustc and the repository wheel script. It checks scaffolding, compilation, JavaScript syntax, map metadata, generated workers, SSR content, C strings, WASM execution and memory growth, a live server, streaming, fallback and component reload. Chromium checks require the [benchmark dependencies](../benchmark/README.md). See the [four-way report](../benchmark/zvelte-reflex-nextjs.html) and [reproduction guide](../benchmark/four/README.md).

After installing the [browser harness](../benchmark/README.md), run the shared tests from the repository root.

```bash
cd benchmark
export ZVELTE_BIN="$PWD/../zigsrc/zig-out/bin/zvelte"
node checks/python-frontend.mjs
node checks/dependencies.mjs
node checks/runtime.mjs
node checks/incremental.mjs
node checks/hot.mjs
node examples.mjs
```

Source maps can include the original component text, including backend blocks. Keep maps private when deploying a mixed app.

The port has its own tests. Passing these checks does not establish equivalence on every input. The two compilers emit different JS and source maps. The static evaluator handles a JS subset and cannot run arbitrary application functions. Raw HTML prerendering uses a conservative formatting and attribute allowlist, which can change rich markup. Only use trusted inputs. The minifier is specialized for generated JS, and the WASM emitter supports a subset of Rust syntax. The development WebSocket implementation accepts masked, unfragmented text frames up to 16 MiB. A Python worker serializes calls, including streams. Use the dev server locally. Linux WSL2 was tested, other platforms remain unverified.
