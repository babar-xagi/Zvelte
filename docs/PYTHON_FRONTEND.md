# 🐍 Python in the browser UI

This feature ships in the Zvelte 0.7.0 wheel and Rust CLI. The [Zig source build](../zigsrc/README.md) also supports this subset. The historical 0.6.0 wheel supports simple alerts.

From the repository root, run the Python [task list](../examples/python-frontend/app.zvelte) with the Rust CLI.

```bash
cargo run --locked -- dev examples/python-frontend
# Or with the Zig release binary
./zigsrc/zig-out/bin/zvelte dev examples/python-frontend
```

## A counter without a server worker

Put this in `app.zvelte`. Rust uses RustPython for syntax. Zig parses common expressions and simple handlers directly. It uses the CPython AST API on the build host for more complex syntax. Both emit browser JavaScript. The counter runs without a Python worker or RPC call.

```html
<script lang="py">
    count = 0
    double = derived(count * 2)

    def increment():
        count += 1

    def reset():
        count = 0
</script>

<button onclick={increment}>Clicked {count} times</button>
<button onclick={reset}>Reset</button>
<p>Double is {double}</p>
```

Top-level literal assignments create reactive state. Assigning to those names inside a handler updates the UI without a `global` declaration. Parameters shadow state. Other variables assigned inside functions are local. Use `derived(expression)` for read-only values and keep those expressions free of side effects. Declare dependencies before their derived values.

A bare handler with a required first parameter receives the browser event. Use `onclick={increment()}` for an explicit call or `onclick={add(5)}` to provide arguments. Templates support Python expressions such as `{len(items)}`, `{'Done' if done else 'Open'}` and `{#if not busy}`. Use `bind:value` for inputs and `onsubmit|preventDefault` for forms.

## Where scripts run

| Script | Rust and Zig source builds |
| --- | --- |
| `<script lang="py">` | Browser in components with markup, except for server imports described below |
| `<script lang="py" context="client">` | Browser, with compilation errors for unsupported Python |
| `<script lang="python" context="client">` | Same explicit browser mode |
| `<script context="server">` or `<script lang="py" context="server">` | CPython worker |
| `<script lang="python">` | Legacy server mode with automatic recognition of simple browser alert handlers |

**Migration from 0.6.0** — Review existing short `lang="py"` blocks before building a public app. Mark backend code explicitly with `context="server"`. The short form now sends eligible functions and literals to the browser. Script-only modules without markup and blocks with backend imports retain server inference. Simple alert handlers retain their earlier browser behavior. Use an explicit context to avoid inference.

Keep secrets in environment variables. Server top-level literal assignments can become public reactive state through the existing state extractor. Source maps can contain the whole component. Disable them for public builds and deploy only public assets.

## A Python handler calling Python on the server

```html
<script lang="py">
    count = 2
    result = None
    busy = False

    async def calculate():
        busy = True
        try:
            result = await square(count)
        except Exception:
            result = "Could not calculate"
        finally:
            busy = False
</script>

<script context="server">
    def square(n):
        return int(n) ** 2
</script>

<button onclick={count += 1}>Count {count}</button>
<button onclick={calculate}>Calculate</button>
{#if busy}<p>Loading…</p>{/if}
<p>{result}</p>
```

Only `square` crosses the network. Run `zvelte dev` for local development. When serving a build with the production host, explicitly allow the RPC method with `zvelte start --allow square`. See the [production guide](PRODUCTION.md) for server configuration.

## Components and browser features

For a child component, declare `Badge = component("./Badge.zvelte")` in the parent's Python block and render `<Badge value={count}/>`. In the child's Python block use `value = prop(0)` and place `<strong>{value}</strong>` below it.

| Area | Examples supported |
| --- | --- |
| State | Numbers, strings, booleans, `None`, lists, dictionaries and optional annotations |
| Control flow | Functions, defaults, positional arguments, returns, `if/elif/else`, `for`, `while`, `break`, `continue`, `try/except Exception/finally` |
| Expressions | Basic f-strings, comparisons, membership, boolean operations, slices without a step, lambdas, single-loop list comprehensions |
| Collections | `append`, `extend`, `insert`, `remove`, `pop`, `reverse`, `sort`, `get`, `items`, `keys`, `values`, `len`, `range`, `sum`, `sorted`, `map`, `filter` |
| Browser | `alert`, `confirm`, `prompt`, `document`, `localStorage`, timers, `async def`, `await fetch(...)`, `await response.json()` |
| Lifecycle | `@on_mount`, `@on_destroy`, `@effect`. A function returned by a mount hook runs on cleanup. |
| Imports | `import math` for corresponding browser Math methods, `import json` for `loads` and `dumps`, and named helpers from `zvelte` |

Use `@on_mount` for browser-dependent initialization. Use `derived(...)` for computed state. Async handlers refresh after completion. Call `update()` explicitly for an intermediate render between awaits or inside an external callback.

## Limits

This is a Python frontend language subset. It does not run arbitrary CPython modules, classes, generators with `yield`, arbitrary decorators, file I/O or native extensions in the browser. Use the server for those. Use literal initial state, positional calls and simple f-strings without format specifications. Generator expressions are materialized eagerly. Browser numbers use JavaScript precision. Tuples become arrays, dictionaries become plain objects and object equality uses identity. Numeric conversions, rounding, missing keys, negative indices on writes and exceptions can differ from CPython. Browser methods and DOM attributes use the browser's own names. Complex expressions and arbitrary function calls can require hydration before their values appear.

## Editing a running app

**PyPI 0.7.0** · Run the counter above with `zvelte dev`. Increment it twice, then change `Clicked` to `Pressed`. In a browser with EventSource the number stays at two. Editing a rule in an existing style block can preserve it too. Script edits reload the page.

**Current Rust and Zig source** · From the repository root, run `cargo run --locked -- dev /path/to/your/app`. Click twice, change `count += 1` to `count += 3` and save. The next click should take the counter from 2 to 5. This is hot module replacement (HMR). Existing nodes, focus and component state survive compatible function body edits. An unchanged Python backend can keep its running worker.

Use one compiled Python client script per component. Keep function signatures, state declarations, the template and generated helpers stable. A server edit, lifecycle hook, routing, SSR, prerendering or a change to the component structure can require a full reload. Save form data before making those edits.

The cache belongs to the running dev server. It checks each imported file against its saved source and parses only changed components. With `[build] source_maps = false` and built-in CSS processing, an edit confined to existing text nodes can skip bundle generation. Keep maps enabled if you need them for debugging. They embed source text, so the compiler must refresh them after edits.

## Verification and optimizations

Both compilers resolve function bindings once. The DOM event dispatcher flushes synchronous changes once per event. An ordinary counter emits direct state assignments and no Python runtime helpers. Counted loops over `range(n)` avoid creating a list. Counting a filtered list of original elements avoids allocating an intermediate result. Keyed lists reuse DOM nodes when their order changes.

For a binding like `{count + 1}`, the runtime checks `count` once per scope, even when many siblings use it. For `{count + offset}`, it checks both inputs and runs the binding once if either changed.

Both source builds can also track `user.info.points`, `rows[0]["score"]`, simple conditional expressions and scalar inputs to `derived(user.info.points * factor)`. Changing a different field can skip the calculation. In-place changes to a watched leaf still update the page. The runtime checks those inputs during updates. Unknown calls, dynamic indexes and mutable objects can require more work.

With source maps off, the compiler can generate a single loop for four or more adjacent elements such as `<i>{count + 1}</i>`, `<i>{count + 2}</i>` and so on. Each element keeps its own DOM node. Attributes, events or a different expression can prevent grouping.

```bash
cargo test --locked -- --test-threads=1
cargo build --release --locked
cd benchmark
npm ci
npx playwright install chromium
node checks/python-frontend.mjs
node checks/hot.mjs
node checks/dependencies.mjs
node checks/incremental.mjs
```

The browser check covers static pages, input binding, keyed rows, SSR, minification, props, async handlers, timer callbacks and a live Python worker call.

In a local WSL Chromium run, the [counter fixture](../benchmark/checks/python-frontend.mjs) completed 1,000 programmatic clicks, kept its original text node and made zero requests during the clicks. With minification enabled and SSR and source maps disabled, that fixture's `app.js` was 3,012 bytes (1,132 bytes gzip). This check measures the output size and validates behavior. It does not measure interactions per second or compare performance with another framework.
