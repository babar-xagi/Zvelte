# 🛠️ Zvelte CLI Reference Manual

> Command-line interface documentation for `zvelte` (and its `zvelte-rs` alias).

---

## 💻 Synopsis

```bash
zvelte <command> [path]
```

---

## 📑 Command Summary

| Command | Arguments | Description |
|---|---|---|
| `zvelte new` | `<project-name>` | Creates a new Python-first Zvelte project with strictly `app.toml` and `app.zvelte`. |
| `zvelte check` | `[path]` | Parses `app.toml` + entry/imported `.zvelte` graph and runs semantic validation without generating outputs. |
| `zvelte build` | `[path]` | Compiles production assets (`index.html`, `app.js`, `app.js.map`, `worker.py`) into `[build] output` (default: `dist/`). |
| `zvelte dev` | `[path]` | Starts the Rust HTTP dev server with port fallback, multi-file hot reload watching, and CPython RPC supervisor. |
| `zvelte clean` | `[path]` | Removes configured build output, cache (`.zvelte/`), and legacy `.rustby/` while preserving source files. |
| `zvelte --version` | None | Prints `zvelte version 0.1.0`. |
| `zvelte --help` | None | Displays usage help. |

---

## 📌 Detailed Command Specifications

### `zvelte new <project-name>`
Scaffolds a workspace conforming strictly to the **Two-File Contract**:
- Allows only ASCII alphanumeric characters, `-`, and `_` (1–128 chars; rejects `/`, `\`, `.`, `..`).
- Refuses to overwrite an existing directory.
- Emits strictly `app.toml` (`mode = "python"`) and `app.zvelte`.

### `zvelte check [path]`
- Parses `[path]/app.toml` and recursively resolves the component import graph from `[project] entry` (catching missing files or circular imports).
- Validates mode compatibility (`python`, `rust`, `hybrid`), `<state>` types and uniqueness, `export let` / `$props()` declarations, `$:` derived declarations, component tags/imports, `bind:*` targets, `{#each}` collections/index scopes, and identifiers inside event/`{#if}`/`{#each}`/`{expr}` expressions.

### `zvelte build [path]`
Writes production artifacts to `[build] output` (default `dist/`), honoring `[build] minify = true` and `[build] source_maps = true`:
- `index.html`: HTML5 shell with injected `<style>` CSS (preflights + component-scoped `[data-zv-*]` `<style>` blocks + unified Tailwind / UnoCSS utility & attributify rules; no dev reload script). CLI output prints exact byte size and compiled Tailwind/UnoCSS rule counts.
- `app.js`: Multi-component reactive DOM runtime, child component factories, slot builders, `POST /api/rpc` client proxies, and trailing `//# sourceMappingURL=app.js.map` when source maps are enabled.
- `app.js.map`: ECMA-426 Base64 VLQ Source Map v3 JSON mapping generated `app.js` back to all resolved `.zvelte` source files (emitted when `[build] source_maps = true`).
- `worker.py`: Standalone CPython stdio JSON-RPC worker (emitted when Python server or native Rust scripts exist across any component in the graph).
- `libnative.so` / `libnative.dylib` / `native.dll`: Compiled shared library (emitted only when `<script lang="rust">` is used in `hybrid`/`rust` mode).

### `zvelte dev [path]`
- Compiles the project into `.zvelte/dev/` (including `/app.js.map`).
- Launches supervised CPython worker (`[python] executable`, fallback `python3` / `python`) if `worker.py` is generated.
- Binds `host:port` (automatically probing `port..port+9` if busy).
- Watches `app.toml`, entry `.zvelte`, and all imported child `.zvelte` files when `hot_reload = true`, recompiling `.zvelte/dev/`, restarting the Python worker, and triggering browser reload via `/__zvelte_version`.

### `zvelte clean [path]`
- Deletes configured `[build] output` (`dist/`), `[build] cache` (`.zvelte/`), and `.rustby/` safely without modifying `app.toml` or `app.zvelte`.
