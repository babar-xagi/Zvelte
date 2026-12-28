# 🛠️ Zvelte CLI reference

[Get started](GETTING_STARTED.md) · [Configuration](CONFIGURATION.md) · [Examples](../examples/summary.md)

Use `zvelte --help` for the built-in command list and `zvelte --version` to check the binary. In a checkout, substitute `./target/release/zvelte` for `zvelte` after running `cargo build --locked --release`.

For the [Zig build](../zigsrc/README.md) use `./zigsrc/zig-out/bin/zvelte` from the repository root. Both builds share the six app commands. Run `command -v zvelte` to identify the executable on your PATH.

Except for `new`, app commands accept an optional **project directory** containing `app.toml`. If omitted, the CLI uses the current directory. The framework checkout contains separate apps in `examples/`.

| Command | Example from the repository root | Effect |
| --- | --- | --- |
| `new <name>` | `zvelte new demo` | Make a new directory with `app.toml` and `app.zvelte` |
| `check [dir]` | `zvelte check examples/01-counter` | Parse the config and validate the entry and imports |
| `dev [dir]` | `zvelte dev examples/03-python-api` | Start a local server and optional worker |
| `build [dir]` | `zvelte build examples/01-counter` | Write the configured build output |
| `start [dir] [options]` | `zvelte start examples/01-counter` | Serve a completed build with the [production host](PRODUCTION.md) |
| `clean [dir]` | `zvelte clean examples/01-counter` | Delete output and caches after you review their paths |

## 📦 Create and check

`zvelte new` accepts a name of 1–128 ASCII letters, digits, hyphens or underscores. It refuses existing directories. Run it in the parent directory where the app should live.

`zvelte check` resolves component imports, checks modes, scopes and template references, and reports errors without writing a build. Test the browser and worker separately. A successful check can miss invalid JavaScript or runtime errors.

## 💻 Develop locally

`zvelte dev` builds into `.zvelte/dev/`, tries the configured port and up to nine higher ports, then prints the URL. Open it manually. Press **Ctrl+C** to stop.

If the app needs Python, the server starts the generated worker. Imported components and `app.toml` are watched when `hot_reload = true`. A successful rebuild can restart the worker and reload the page. The development server uses these endpoints.

| Endpoint | Purpose |
| --- | --- |
| `POST /api/rpc` | Call a server function and receive a JSON result |
| `POST /api/rpc/stream` | Read generator output as server-sent events |
| `GET /api/ws` | Upgrade to WebSocket for calls and streamed replies |
| `GET /__zvelte_reload` | Receive a rebuild notification through EventSource |
| `GET /__zvelte_handlers.js?v=N` | Load compiled client functions for a development build generation (Rust source after 0.7.0) |
| `GET /__zvelte_version` | Read the build version used by the polling fallback |

## 🏗️ Build output

`zvelte build` writes to `[build] output`, normally `dist/`. The files depend on the app and its settings.

| Files | Purpose |
| --- | --- |
| `index.html`, `<route>/index.html` | App shell, inline styles and optional prerendered pages |
| `app.js` or `app.<hash>.js` | Browser code including component factories and required helpers |
| `app.wasm` | Optional browser WebAssembly module |
| `*.js.map` | Optional debugging maps that can embed entire components, including server blocks |
| `worker.py` | Private Python worker using standard input and output |
| Native source and `libnative.so`, `libnative.dylib` or `native.dll` | Private inputs and libraries for native calls |

Review build warnings, especially for native libraries. A Python-backed build needs a server to handle RPC. The default build includes `zvelte start`. Keep the private `.zvelte-build` manifest alongside the output. Run `zvelte start --help` for worker, timeout, origin and method options. Python builds require an explicit `--allow` list. For non-loopback RPC, also set `--tls-cert`, `--tls-key`, `--auth-file` and `--rate-limit`. Use `--serialize` for methods sharing a single writer, as in the [SQLite app](../examples/11-orders-api/README.md).

## Cleanup

> [!CAUTION]
> `zvelte clean` recursively deletes the configured output and cache directories, plus `dist/`, `.zvelte/` and the legacy `.rustby/` directory. Use dedicated generated directories. Never point output or cache at a source directory or a shared parent.

Stop the dev server first and check the paths in `app.toml`. If the config cannot be read, the command still attempts the default directories. Verify the result on disk. The current cleanup command can ignore filesystem deletion errors.
