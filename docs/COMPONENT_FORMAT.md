# 📄 The `.zvelte` Component Format Specification

> Reference for authoring Python-first reactive single-file components in **Zvelte**.

---

## 📐 Component Anatomy

A `.zvelte` file unifies Python server code, reactive state, HTML template markup (including `<!-- ... -->` comments), and CSS in one file:

```html
<!-- app.zvelte -->
<script lang="python">
name = "Babar"
count = 0

def greeting(user):
    return f"Hello {user} from Python server!"
</script>

<main>
    <h1>Hello {name}</h1>
    <p>{greeting(name)}</p>
    <button click={count++}>Count: {count}</button>
</main>

<style>
main {
    font-family: system-ui, sans-serif;
    text-align: center;
}
</style>
```

---

## 🐍 1. Script Blocks & Execution Contexts

Attributes on `<script>` are optional and default sensibly:

| Script Tag | Language | Execution Context | Description |
|---|---|---|---|
| `<script lang="py">` or `<script lang="python">` | Python | Inferred | Alert-only handlers compile to browser JavaScript. Other blocks run in the CPython worker (`worker.py`). |
| `<script lang="py" context="client">` | Python subset | Client | Check that every function uses the supported browser alert syntax. |
| `<script>` | JavaScript | Client | Browser-side client script. |
| `<script context="server">` | Python | Server | Shorthand defaulting to Python server. |
| `<script lang="rust">` *(optional)* | Rust | Native (`cdylib`) | Optional native C-ABI module (`pub extern "C" fn`) compiled via `rustc` and linked into Python via `ctypes` (`mode = "hybrid"` or `"rust"`). |
| `<script lang="rust" context="wasm">` | Rust | WebAssembly (`wasm32`) | Compiles `pub extern "C" fn` functions (numeric, linear-memory `&str`/`String`/`Json`, and WASI Preview 1 `wasi_log`/`wasi_clock_ms`) to executable `app.wasm` (`v0.4.0+`) wrapped with `TextEncoder`/`TextDecoder`/`JSON` & WASI browser bindings. |

### Browser alerts

The [click example](../examples/12-python-alert/app.zvelte) runs entirely in the browser. Use a bare handler name for a zero-argument function or pass a string explicitly.

```html
<script lang="py">
    def greet(name):
        alert("Hello, " + name + "!")
</script>

<button onclick={greet('Babar')}>Say hello</button>
```

The Rust and Zig compilers recognize a block of `def` functions with zero or one parameter and one or more indented `alert(...)` calls per function. Use single- or double-quoted strings, the parameter, or a combination joined by `+`. A trailing semicolon is optional. The browser receives JavaScript and needs no Python runtime or network call for the alert.

Inference applies to the **whole script block**. Keep imports, API functions and other Python logic in a separate `<script context="server">` block. Mixing them into the alert block sends that entire block to Python, where browser `alert` is unavailable. Set `context="client"` with `lang="py"` to get a compile error for unsupported code. Set `context="server"` to force server execution even for a function that calls a server-defined `alert`.

### Safe Automatic State Extraction
Top-level literal assignments in `<script lang="python">` (e.g., `name = "Babar"`, `count = 0`, `flag = True`, `items = ["a", "b"]`) automatically become client reactive state.

The extractor skips nonliteral expressions such as `os.getenv("API_KEY")`. Keep credentials in environment variables. Never hardcode secrets as top-level literals. Source maps can include the original server script, so keep them private or disable them for public builds.

### Python RPC, SSE Streaming & Bidirectional WebSocket RPC (`v0.3.0+`)
Top-level `def fn(...)` / `async def fn(...)` declarations in Python server scripts automatically expose four browser helpers:
- `await fn(...args)` — HTTP JSON-RPC (`POST /api/rpc`)
- `await fn_stream(...args, onChunk)` — Server-Sent Events generator streaming (`POST /api/rpc/stream`)
- `await fn_ws(...args)` — Multiplexed RFC 6455 WebSocket RPC (`ws://.../api/ws`, auto-falls back to HTTP)
- `await fn_ws_stream(...args, onChunk)` — Live Python generator push streaming over WebSocket (auto-falls back to SSE)

Python `async def` coroutines run via `asyncio.run(...)`, sync/async Python generators (`yield`) stream chunk-by-chunk, and `.then(...)` chains remain supported.

### WebAssembly Linear-Memory String/JSON Marshaling & WASI (`v0.4.0+`)
Inside `<script lang="rust" context="wasm">`, functions can accept and return `&str`, `String`, and `Json` directly alongside numeric types (`i32`, `i64`, `f32`, `f64`). Zvelte's zero-dependency WebAssembly compiler exports `memory`, `__zvelte_alloc`, `__zvelte_reset_heap`, `__zvelte_memcpy`, Section 11 static string data, and optional `wasi_snapshot_preview1` imports (`wasi_log`, `wasi_log_str`, `wasi_clock_ms`):
```html
<script lang="rust" context="wasm">
#[no_mangle]
pub extern "C" fn to_uppercase_wasm(s: &str) -> String {
    let out: i32 = mem_alloc(s.len());
    let mut i: i32 = 0;
    while i < s.len() {
        let mut ch: i32 = s.byte_at(i);
        if ch >= b'a' && ch <= b'z' { ch = ch - 32; }
        mem_store_u8(out + i, ch);
        i += 1;
    }
    str_pack(out, s.len())
}
</script>
```
Supported built-in WASM intrinsics: `mem_alloc`, `mem_reset_heap`, `mem_load_u8`, `mem_store_u8`, `mem_load_i32`, `mem_store_i32`, `mem_load_f64`, `mem_store_f64`, `mem_copy`, `mem_copy_str`, `mem_size`, `mem_grow`, `str_pack`, `str_ptr`, `str_len`, `str_lit_ptr`, `str_lit_len`, `s.len()`, `s.as_ptr()`, `s.byte_at(i)`, `wasi_log`, `wasi_log_str`, and `wasi_clock_ms`.

---

## ⚡ 2. Typed `<state>` Block

For explicit typing or array/dict declarations, you can also declare state in `<state>`:

```html
<state>
count: i32 = 0
is_active: bool = true
user_name: string = "Guest"
todos: []string = ["Learn Python", "Build with Zvelte"]
</state>
```

**Supported Types:** `i32`, `i64`, `u32`, `u64`, `f32`, `f64`, `bool`, `string`, `any`, `list`, `dict`, `object`, `array`, and slice annotations like `[]string`, `[]i32`.

### Reactive Computed Values (`$:`), Effects & Lifecycle Hooks (`onMount`, `onDestroy`)
Inside client `<script>` blocks, declare Svelte-style reactive derived values, `$:` side-effect blocks, `$effect(...)`, and component lifecycle callbacks:

```html
<script>
import { onMount, onDestroy } from 'zvelte';

let count = 1;
$: doubled = count * 2;
$: {
    console.log("count changed:", count);
}
function inc() { count += 1; }

onMount(() => {
    console.log("mounted!");
    return () => console.log("cleanup on unmount");
});
onDestroy(() => console.log("destroyed"));
</script>

<button on:click={inc}>Double of {count} is {doubled}</button>
```

---

## 🌳 3. Template Markup, Directives & Comments

### HTML Comments
Standard HTML comments `<!-- ... -->` are skipped cleanly at root level, inside elements, and inside control blocks.

### Dynamic Text & Attributes (`{expression}`)
```html
<h1>{app_title}</h1>
<div class={active_class}>Count: {count}</div>
```

### Event Handlers (`click={...}`, `on:event|modifier={...}`, `onevent={...}`)
Supported events include `click`, `input`, `change`, `submit`, `keydown`, `keyup`, `focus`, `blur`, `mouseenter`, and `mouseleave`, with optional modifiers `|preventDefault`, `|stopPropagation`, and `|once`:
```html
<button on:click={inc}>Increment</button>
<button onclick={() => selected_model = "gemini"}>Gemini</button>
<form on:submit|preventDefault={submit_form()}><button type="submit">Go</button></form>
```

### Conditional Rendering (`{#if}` / `{:else if}` / `{:else}` / `{/if}`)
```html
{#if count > 10}
    <p class="highlight">Very high count!</p>
{:else if count > 5}
    <p>Medium count.</p>
{:else}
    <p>Low count.</p>
{/if}
```

### List Rendering (`{#each}` / `{/each}`)
```html
{#each todos as todo}
    <div class="task">{todo}</div>
{/each}

<!-- With optional index and key syntax -->
{#each todos as todo, idx (todo.id)}
    <div class="task">{idx + 1}. {todo.title}</div>
{/each}
```

Use a unique, stable key such as `todo.id` when an input, action or child component should stay with a record. A changed position updates `idx`. An object with the same key can supply new values without replacing its row. Duplicate keys are invalid. Without a key, DOM state stays with the position.

The [first-app walkthrough](GETTING_STARTED.md) includes a runnable example. Type into an input and reverse the list to see the difference.

### Two-Way Form Bindings (`bind:value` / `bind:checked`)
```html
<input type="text" bind:value={user_name} />
<input type="checkbox" bind:checked={is_done} />
```

### Async Control (`{#await}`) & Sanitized HTML (`{@html}`) (`v0.2.0+`)
```html
{#await fetch_profile(userId)}
    <p>Loading profile...</p>
{:then profile}
    <p>Welcome, {profile}!</p>
{:catch err}
    <p class="text-rose-400">Error: {err}</p>
{/await}

<!-- Or shorthand: -->
{#await fetch_profile(userId) then profile}
    <div>{@html sanitizedBio}</div>
{/await}
```
> 🛡️ **XSS Hardening (`v0.2.0+`):** `{@html expr}` runs `__sanitizeHtml(...)` automatically (removing `<script>`, `<iframe>`, `<object>`, `<embed>`, inline `on*=` attributes, and unsafe URLs), and URL attributes (`href`, `src`, `action`, `formaction`) filter `javascript:`, `vbscript:`, and `data:text/html` to `#blocked`.

### Element Actions (`use:*`) & Transitions (`transition:*` / `in:*` / `out:*`) (`v0.2.0+`)
```html
<div use:tooltip={tipText} transition:fade={{ duration: 200 }}>Hover me</div>
<p in:fly={{ y: 12 }} out:scale>Animated element</p>
```
Built-in transitions include `fade`, `fly`, `scale`, and `slide` (using Web Animations `el.animate(...)` with automatic CSS fallback). Actions support `{ update(next), destroy() }` lifecycles.

### Client-Side Routing (`<Router>`, `<Route>`, `<Link>`, `navigate()`, `$route`, `$params`) (`v0.3.0+`)
Zero-overhead client routing is automatically emitted whenever `<Router>`, `<Route>`, `<Link>`, `navigate(...)`, `$route`, or `$params` is referenced (or `[routing]` is configured):
```html
<nav>
  <Link to="/">Home</Link>
  <Link to="/posts/rust-core">Rust Core</Link>
  <button on:click={() => navigate("/about")}>About</button>
</nav>

<Router>
  <Route path="/"><h1>Home</h1></Route>
  <Route path="/about"><h1>About</h1></Route>
  <Route path="/posts/[slug]">
    <h1>Article: {$params.slug}</h1>
    <p>Current path: {$route.path}</p>
  </Route>
  <Route path="/docs/[...rest]"><p>Docs: {$params.rest}</p></Route>
  <Route path="*"><h1>404 Not Found</h1></Route>
</Router>
```
- Supports static segments, dynamic `[slug]` / `:slug` params (URL percent-decoded), `[...rest]` catch-all segments, and `*` fallback routes.
- `<Router>` renders exclusively the first matching `<Route>` and caches matched route keys so unrelated reactive state updates never thrash route DOM or input focus.
- With `[build] ssr = true` or a nonempty `[routing] prerender` list, the compiler generates initial HTML at build time. Hydration reuses compatible nodes. The evaluator supports a subset of browser expressions and renders the pending branch of `{#await}`.

---

## 🧩 4. Multi-File Components, Props & Slots (`v0.1.0+`)

Organize larger applications into reusable `.zvelte` components with transitive imports, cycle detection, and merged CSS/Python/Rust compilation:

### Importing Child Components
```html
<script>
import Panel from './components/Panel.zvelte';
import CounterCard from './components/CounterCard.zvelte';
let total = 3;
</script>

<Panel title="Metrics">
  <CounterCard bind:count={total} step={2} />
</Panel>
```

### Component Props (`export let` & Svelte 5 `$props()`)
Child components accept one-way reactive props (`title={expr}`), static attributes, or two-way bound props (`bind:count={parentVar}`):
```html
<script>
// Svelte 3/4 style
export let count = 0;
export let label;

// Svelte 5 style
let { text = "Ready", tone = "sky" } = $props();
</script>
```

### Default & Named Slots (`<slot />`)
Compose parent markup inside child layouts cleanly with optional fallback content:
```html
<!-- Panel.zvelte -->
<header><slot name="header"><span>Default Header</span></slot></header>
<main><slot><p>Empty fallback body</p></slot></main>

<!-- app.zvelte -->
<Panel>
  <span slot="header">Custom Header</span>
  <p>Rendered inside default slot.</p>
</Panel>
```

---

## 🎨 5. Styles, Scoped CSS, Tailwind CSS & UnoCSS

Every component's custom `<style>` rules are **automatically scoped** via deterministic `[data-zv-<6hex>]` attributes (`v0.1.0+`), while `:root`, `html`, `body`, `*`, `@keyframes`, and explicit `:global(...)` wrappers remain global (recusively scoping inside `@media` and `@supports`). Utility layers remain shared and deduplicated across the entire component graph.

In addition, **Zvelte includes built-in zero-dependency Tailwind CSS (`v0.0.7+`) and UnoCSS (`v0.0.8+`) engines**:

- **Utility Classes Directly in HTML:** Write `class="flex items-center justify-between p-6 bg-slate-900 text-sky-400 rounded-xl shadow-lg"` with zero `npm` or `node_modules`.
- **Full Variants & Breakpoints:** Stack modifiers freely — `dark:md:hover:bg-indigo-600/90`, `focus:ring-2`, `group-hover:opacity-100`, `peer-checked:bg-emerald-500`, `before:content-['*']`, `!p-4` / `p-6!`, plus UnoCSS `lt-sm`..`lt-2xl`, `hocus:`, `children:`, `all:`, and `not-*`.
- **UnoCSS Attributify Mode:** Write boolean utilities (`<header flex items-center pb-6 bg-slate-900/80>`) and grouped attribute selectors (`bg="slate-950/60 hover:slate-900"`, `p="x-6 y-8"`, `border="~ slate-800 rounded-xl"`, `hover="bg-sky-500 text-white"`). Standard HTML (`type`, `size` on inputs, `placeholder`, `data-*`, `aria-*`, SVG presentation attrs) are preserved automatically.
- **UnoCSS Variant Groups (`variant:(a b)`):** Nested variant groups like `dark:(bg-slate-900/90 hover:(border-sky-500/60 scale-105))` are expanded in both CSS rules AND runtime JS DOM bindings (`setAttribute`), while arbitrary CSS parentheses (`bg-[rgb(1,2,3)]`, `w-[calc(100%-2rem)]`) stay intact.
- **UnoCSS Preset Shorthands & `un-` Prefix:** `flex-center`, `flex-between`, `flex-col-center`, `grid-center`, `c-*`, `op-*`, `fw-*`, `rd*`, `pa-*`, `b*`, `pos-*`, `of-*`, `ma`/`mxa`/`mya`, and optional `un-flex` / `un-text-emerald-400`.
- **Shortcuts (`[unocss.shortcuts]`):** Reusable shortcuts defined in `app.toml` expand cleanly before utility layers so explicit classes always override.
- **Arbitrary Values & Colors:** `w-[320px]`, `bg-[#1e293b]/80`, `z-[100]`, `[mask-type:alpha]`.
- **Dynamic Reactive Classes:** Classes inside ternary expressions (`class={open ? "hover:(bg-emerald-500 scale-105)" : "hidden"}`) and backtick templates (`` class={`p-4 ${dark ? 'bg-slate-950' : 'bg-white'}`} ``) are automatically extracted and compiled.
- **CSS `@apply`, `--at-apply:`, `@screen` & `theme()` inside `<style>`:**
  ```html
  <style>
  @unocss preflights;
  :root { --accent: theme('colors.sky.400'); }
  .pill-badge {
      --at-apply: inline-flex items-center px-3 py-1 rd-full text-xs fw-semibold bg-sky-500/10 c-sky-400;
  }
  @screen md {
      .hero-grid { grid-template-columns: 1.4fr 1fr; }
  }
  </style>
  ```
- **Zero Overhead When Unused:** If a component uses only custom CSS classes and does not explicitly configure `[tailwind]` or `[unocss]` in `app.toml`, no Preflight or extra utility CSS is injected.
