# 🧩 Zvelte example guide

[Project overview](../summary.md) · [Compiler and runtime](../src/summary.md) · [Verification report](../tests/summary.md)

[Install and run the CLI](../docs/GETTING_STARTED.md) before trying the examples. Start with **01** for browser state, **03** for a Python round trip or **07** for reusable components. Each example has an independent `app.toml` and `app.zvelte`. The links below open the entry components.

From the repository root, substitute any directory in the table for `01-counter`.

```bash
cargo run -- check examples/01-counter
cargo run -- dev examples/01-counter
```

Use the URL the CLI prints. If the configured port is busy, the server tries up to nine higher ports. Examples 01 and 02 run entirely in the browser. Examples 03 through 10 use a Python worker for at least one feature. Example 11 uses the production server. Follow its setup guide to create the database and local credentials.

| App | Port | What to try or inspect |
| --- | ---: | --- |
| [01 Counter](01-counter/app.zvelte) | 3001 | Increment and reset `count`. Follow its typed declaration in `<state>` through the button handlers to the displayed value. |
| [02 To-do app](02-todo-app/app.zvelte) | 3002 | Add a task with `bind:value`, then advance the completion count. The list uses `{#each}` and the banner uses `{#if}`. |
| [03 Python API](03-python-api/app.zvelte) | 3000 | Fetch the server timestamp, factorial or cube. The buttons call Python functions directly from template expressions. |
| [04 AI chatbot](04-ai-chatbot/app.zvelte) | 3004 | Switch providers and submit a prompt. The selected provider uses a simulated reply when its environment key is absent. |
| [05 Tailwind dashboard](05-tailwind-dashboard/app.zvelte) | 3005 | Toggle the theme and sync analytics. Compare the responsive utility classes with the custom `@apply` rules. |
| [06 UnoCSS showcase](06-unocss-showcase/app.zvelte) | 3006 | Compare utility attributes, grouped variants and [configured shortcuts](06-unocss-showcase/app.toml). The Python size estimate uses sample values. |
| [07 Components and slots](07-components-slots/app.zvelte) | 3007 | Change the primary counter and watch the parent total. Compare the secondary counter's independent state. |
| [08 Async UI and streaming](08-v020-showcase/app.zvelte) | 3008 | Run the async task, toggle the transition box and stream tokens. Python yields the tokens while WebAssembly computes Fibonacci and a sum. |
| [09 Router and prerendering](09-v030-router-ssr-ws/app.zvelte) | 3009 | Follow a post link, fetch metadata over WebSocket and compare the slug with `$params.slug`. [PostBadge](09-v030-router-ssr-ws/components/PostBadge.zvelte) uses props and a slot. |
| [10 WebAssembly memory](10-v040-wasm-memory/app.zvelte) | 3010 | Enter text, wrap a JSON object and compare results with Python. The WebAssembly uppercase operation transforms ASCII letters only. |
| [11 Orders API](11-orders-api/README.md) | 8443 | Create, read, update, list and delete account-scoped orders over HTTPS with a real SQLite database. |
| [12 Python alert](12-python-alert/app.zvelte) | 3012 | Click the button to run an `onclick={greet}` handler in the browser. This example requires Zvelte 0.6.0 or the corresponding Zig source build. It needs no Python worker. |

The [Python frontend task list](python-frontend/app.zvelte) uses the Rust source build. Run `cargo run --locked -- dev examples/python-frontend` to try it on port 3013. It compiles to a static app with no Python worker. [Learn the syntax](../docs/PYTHON_FRONTEND.md).

## Two useful builds to inspect

```bash
cargo run -- build examples/07-components-slots
cargo run -- build examples/09-v030-router-ssr-ws
```

**Example 07** resolves four distinct files. The root and [Panel](07-components-slots/components/Panel.zvelte) both import [Badge](07-components-slots/components/Badge.zvelte). [CounterCard](07-components-slots/components/CounterCard.zvelte) shares a CSS class name with the parent. Look for distinct `data-zv-*` attributes in `dist/index.html` and four sources in `dist/app.js.map`.

**Example 09** writes four HTML files under its own `dist/` directory. The [route list](09-v030-router-ssr-ws/app.toml) includes `/`, `/about`, `/posts/rust-core` and `/posts/websockets`. The **Programmatic Go** button navigates to `/posts/ssr-ssg`, a fifth path handled by the client router. A direct request to that path uses the dev server's fallback.

For the [chatbot demo](../docs/assets/ai-chatbot-demo.png), the optional environment variables are `GEMINI_API_KEY` and `OPENAI_API_KEY`. Leave both unset for a local simulation without provider requests.
