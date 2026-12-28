# ⚙️ `app.toml` Configuration Reference

[User guide](GETTING_STARTED.md) · [CLI](CLI_REFERENCE.md) · [Working examples](../examples/summary.md)

Edit the existing section in `app.toml` when changing a setting. The starter project selects Python mode. If the mode is omitted, the parser defaults to hybrid.

> [!WARNING]
> Use dedicated build and cache directories. `zvelte clean` deletes them recursively. Source maps default to enabled and may include server code. Disable them for public output and review any files left by earlier builds.

---

## 📄 Example Configuration (`mode = "python"`)

```toml
[project]
name = "my-app"
version = "0.1.0"
entry = "app.zvelte"

[app]
target = "web"
mode = "python"              # Options: "python", "rust", "hybrid"
renderer = "js"              # Options: "js", "wasm", "auto"
strict = true

[python]
enabled = true
executable = "python3"       # Command or path for CPython supervisor
version = "3.10+"

[tailwind]
enabled = true
preflight = true
dark_mode = "media"          # Options: "media", "class"
mode = "auto"                # Options: "auto", "builtin", "cli", "off"

[unocss]
enabled = true
preflight = true
attributify = true           # Enables boolean & grouped HTML attributify selectors
variant_group = true         # Expands variant:(a b) in CSS and runtime JS DOM
dark_mode = "class"          # Options: "media", "class"
preset = "uno"               # Options: "uno", "wind3", "wind4", "mini"
mode = "auto"                # Options: "auto", "builtin", "cli", "off"

[unocss.shortcuts]
uno-btn = "px-4 py-2 rounded-lg font-semibold hover:(opacity-90 scale-105)"

[routing]
enabled = true
mode = "history"             # Options: "history", "hash"
base = ""                    # Optional base path prefix (e.g. "/app")
prerender = []               # Add routes such as ["/", "/about"] to generate pages

[dev]
host = "127.0.0.1"
port = 3000
hot_reload = true            # Watches app.toml and entry component for changes
open_browser = false

[build]
output = "dist"              # Alias: out_dir
cache = ".zvelte"
optimization = "release"
ssr = false                  # Set true to pre-render static HTML into dist/index.html
minify = false               # Token-level JS/CSS/HTML compression + DCE + internal mangling
source_maps = true
asset_hashing = false        # Set true to emit content-hashed app.<8hex>.js + .map
```

---

## 🔍 Section Breakdown

### 1. `[project]`
| Key | Type | Default | Description |
|---|---|---|---|
| `name` | string | `"zvelte-app"` | Application name (also sets HTML `<title>`). |
| `version` | string | `"0.1.0"` | Semantic version string. |
| `entry` | string | `"app.zvelte"` | Entry single-file component path. |

### 2. `[app]`
| Key | Type | Default | Description |
|---|---|---|---|
| `target` | string | `"web"` | Target platform. |
| `mode` | string | `"hybrid"` | Permitted script languages: `"python"` (Python + JS), `"rust"` (Rust + JS), or `"hybrid"` (all). |
| `renderer` | string | `"js"` | Client renderer (`"js"`, `"wasm"` for `<script context="wasm">` / `app.wasm`, or `"auto"`). |
| `strict` | bool | `true` | Parsed setting. Disabling it does not switch off semantic checks. |

- **`mode = "python"`**: Rejects `<script lang="rust">` blocks (`RustBlockNotAllowedInPythonMode`).
- **`mode = "rust"`**: Rejects `<script lang="python">` blocks (`PythonBlockNotAllowedInRustMode`).
- **`mode = "hybrid"`**: Allows both Python and optional native Rust blocks.

### 3. `[python]` & `[toolchain]`
| Section / Key | Type | Default | Description |
|---|---|---|---|
| `[python] enabled` | bool | `true` | Enables Python configuration. |
| `[python] executable` | string | `"python"` on Windows, `"python3"` elsewhere | Python interpreter for `dev` and `start`. Activate the app environment first. For existing Windows projects, see [Windows setup](WINDOWS_SETUP.md). |
| `[python] execution` | string | `"server"` | Always host-side CPython worker. |
| `[python] version` | string | `"3.10+"` | Optional version hint (updates `toolchain.python`). |
| `[python] rust_acceleration` | bool | `true` | Links optional compiled native shared libraries into Python via `ctypes`. |
| `[toolchain] python` / `rust` | string | `"3.10+"` / `"1.80+"` | Informational version requirements. |

### 4. `[rust]` *(Optional)*
| Key | Type | Default | Description |
|---|---|---|---|
| `enabled` | bool | `true` | Enables optional native Rust module compilation. |
| `executable` | string | `"rustc"` | Native compiler executable (`$RUSTC`, `PATH`, or `~/.cargo/bin/rustc`). |
| `native_modules` | bool | `true` | Enables `rustc --crate-type cdylib` compilation. |

### 5. `[tailwind]` / `[style]`
| Key | Type | Default | Description |
|---|---|---|---|
| `enabled` | bool | `true` | Enables built-in Tailwind CSS compilation (`tailwind = true` alias in `[style]`). |
| `preflight` | bool | `true` | Emits `@layer base` Tailwind reset when Tailwind classes/directives or `[tailwind]` are present. |
| `dark_mode` | string | `"media"` | `"media"` (`@media (prefers-color-scheme: dark)`) or `"class"` (`.dark ...`). |
| `mode` | string | `"auto"` | `"auto"` / `"builtin"` (built-in Rust engine), `"cli"` (runs external `tailwindcss`), or `"off"`. |

### 6. `[unocss]` & `[unocss.shortcuts]`
| Key | Type | Default | Description |
|---|---|---|---|
| `enabled` | bool | `true` | Enables built-in UnoCSS compilation (`unocss = true` alias in `[style]`). |
| `preflight` | bool | `true` | Emits `@layer base` CSS reset when UnoCSS utilities/directives or `[unocss]` are active. |
| `attributify` | bool | `true` | Enables valueless `[attr]` and grouped `[attr~="val"]` CSS attribute selectors. |
| `variant_group` | bool | `true` | Expands `variant:(...)` groups inside CSS rules and runtime JS `setAttribute` DOM emissions. |
| `dark_mode` | string | `"media"` | `"media"` (`@media (prefers-color-scheme: dark)`) or `"class"` (`.dark ...`). |
| `preset` | string | `"uno"` | Preset flavor: `"uno"`, `"wind3"`, `"wind4"`, or `"mini"`. |
| `mode` | string | `"auto"` | `"auto"` / `"builtin"` (built-in Rust engine), `"cli"` (external `unocss` CLI), or `"off"`. |
| `[unocss.shortcuts]` | key=value map | empty | Custom composable shortcut definitions (e.g., `btn = "px-4 py-2 rounded-lg"`). Alias: `[shortcuts]`. |

### 7. `[routing]` / `[router]` & `[ssr]` (`v0.3.0+`)
| Section / Key | Type | Default | Description |
|---|---|---|---|
| `[routing] enabled` | bool | `true` | Enables router configuration when routing components or `[routing]` are used. |
| `[routing] mode` | string | `"history"` | Navigation transport: `"history"` (`history.pushState` + `popstate`) or `"hash"` (`#/path` + `hashchange`). |
| `[routing] base` | string | `""` | Optional base URL path prefix stripped/prepended on History navigation. |
| `[routing] prerender` | string[] | `[]` | List of routes to pre-render as multi-page SSG HTML (`dist/<route>/index.html`). Alias: `routes` (also accepted inside `[ssr]`). |
| `[ssr] enabled` | bool | `false` | Convenience alias for `[build] ssr = true`. |

### 8. `[dev]`
| Key | Type | Default | Description |
|---|---|---|---|
| `host` | string | `"127.0.0.1"` | Bind IP address. |
| `port` | integer | `3000` | Initial TCP port (`zvelte dev` automatically tries `port..port+9` if busy). |
| `hot_reload` | bool | `true` | Watch configuration, entry and imported components. EventSource delivers compatible text and CSS edits. The Rust source after 0.7.0 also supports [Python function edits](PYTHON_FRONTEND.md#editing-a-running-app). Unsupported changes can reload the page. |
| `open_browser` | bool | `false` | Stored setting. Open the printed URL manually. |

### 9. `[build]`
| Key | Type | Default | Description |
|---|---|---|---|
| `output` / `out_dir` | string | `"dist"` | Directory where `zvelte build` writes production artifacts (`zvelte clean` removes this directory). |
| `cache` | string | `".zvelte"` | Cache directory removed on `zvelte clean`. |
| `optimization` | string | `"release"` | Build optimization label. |
| `ssr` | bool | `false` | Enables build-time SSR HTML pre-rendering inside `<div id="app" data-zvelte-ssr="true">` and attaches handlers to matching nodes on startup. A nonempty prerender list also enables initial rendering. |
| `minify` | bool | `false` | Runs token-level CSS/HTML/JS compression, Dead-Code Elimination (DCE) on unused runtime helpers, and safe compiler-internal identifier mangling with optional Source Map v3 generation (`v0.3.0+`). |
| `source_maps` | bool | `true` | Emits ECMA-426 Base64 VLQ Source Map v3 (`app.js.map`) + `//# sourceMappingURL=...` for multi-file debugging (`v0.1.0+`). |
| `asset_hashing` | bool | `false` | Emits cache-busted content-hashed `app.<8hex>.js` + `.js.map` and rewrites `<script src>` automatically (`v0.2.0+`). |

> [!NOTE]
> `#` comments inside TOML files work at line starts and unquoted value ends while preserving literal `#` characters inside single- or double-quoted strings (e.g. `name = "Brand #1"`). Legacy `[zig]` / `zig_acceleration` keys are also accepted for backward compatibility.
