# 🧩 Example 07: Multi-File Components, Props, Slots, Scoped CSS & Source Maps

Demonstrates **Zvelte v0.1.0** component composition, Svelte 3/4/5 prop syntax, two-way `bind:` props, default/named `<slot>`s with fallbacks, automatic component-scoped `[data-zv-*]` CSS, and ECMA-426 v3 source maps (`dist/app.js.map`) with zero Node.js dependencies.

## ✨ Features Demonstrated

- **Multi-File `.zvelte` Imports:** `app.zvelte` imports `./components/Panel.zvelte`, `./components/CounterCard.zvelte`, and `./components/Badge.zvelte` (with nested `Panel -> Badge` transitive resolution).
- **Props & Two-Way Bindings:**
  - Svelte 5 `$props()` destructuring (`let { text = "v0.1.0", tone = "sky" } = $props();`) in `Badge.zvelte`
  - Svelte 3/4 `export let` props in `Panel.zvelte` and `CounterCard.zvelte`
  - Two-way reactive synchronization `<CounterCard bind:count={totalCount} />`
- **Slots & Fallbacks:** Default `<slot>`, named `<slot name="header">`, and `<slot name="footer">Default footer slot fallback</slot>`.
- **Component-Scoped CSS:** Independent `.card-box` classes in parent (`app.zvelte`) and child (`CounterCard.zvelte`) compile to disjoint `[data-zv-xxxxxx]` scopes, plus `:global(...)` opt-out and `@media` recursion.
- **ECMA-426 v3 Source Maps:** `dist/app.js.map` + `//# sourceMappingURL=app.js.map` mapping generated JS back to all multi-file `.zvelte` sources, plus `/app.js.map` served by `zvelte dev`.
- **Python Backend RPC:** Root Python `def summarize_workspace(total, mode)` invoked directly alongside modular child components.

## 🚀 Run

```bash
zvelte check examples/07-components-slots
zvelte build examples/07-components-slots
zvelte dev examples/07-components-slots
```
