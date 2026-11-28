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
| `<script lang="python">` | Python | Server | CPython worker process (`worker.py`). Ideal for APIs, AI models, math, and server state. |
| `<script>` | JavaScript | Client | Browser-side client script. |
| `<script context="server">` | Python | Server | Shorthand defaulting to Python server. |
| `<script lang="rust">` *(optional)* | Rust | Native (`cdylib`) | Optional native C-ABI module (`pub extern "C" fn`) compiled via `rustc` and linked into Python via `ctypes` (`mode = "hybrid"` or `"rust"`). |

### Safe Automatic State Extraction
Top-level literal assignments in `<script lang="python">` (e.g., `name = "Babar"`, `count = 0`, `flag = True`, `items = ["a", "b"]`) automatically become client reactive state.

Runtime server expressions (e.g., `GEMINI_KEY = os.getenv("GEMINI_API_KEY", "")` or `db = connect(...)`) are intentionally **skipped** from client state extraction so server secrets and Python APIs never leak into browser `app.js`.

### Python RPC Bridge (`POST /api/rpc`)
Top-level `def fn(...)` / `async def fn(...)` declarations in `<script lang="python">` automatically expose matching `async function fn(...args)` proxies in browser JavaScript. Python `async def` coroutines run automatically via `asyncio.run(...)` inside `worker.py`, event assignments like `click={summary = get_info()}` automatically `await` direct RPC results before updating DOM state, and `.then(...)` chains remain fully supported.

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

### Reactive Computed Values (`$:`)
Inside client `<script>` blocks, declare Svelte-style reactive derived values and stateful helpers:

```html
<script>
let count = 1;
$: doubled = count * 2;
function inc() { count += 1; }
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

### Two-Way Form Bindings (`bind:value` / `bind:checked`)
```html
<input type="text" bind:value={user_name} />
<input type="checkbox" bind:checked={is_done} />
```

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
