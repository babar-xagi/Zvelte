# 🗺️ Zvelte progress and roadmap

[Home](README.md) · [Release history](CHANGELOG.md) · [Test coverage](tests/summary.md) · [Four-way results](benchmark/four/RESULTS.md)

**Current milestone** · The Rust CLI, Zig CLI and Python package are at `0.8.0`. Both implementations include keyed updates, hydration and a server for the authenticated SQLite example.

## 📍 How much is complete?

The local development workflow covers **6 documented app commands**. The latest Ubuntu WSL2 run passed **65 of 65 Cargo tests including both production integration suites** and exercised **12 of 12 example apps** in Chromium. The Zig port passed **26 unit tests** and the same **13 server checks** used by Rust. All four apps in the [browser comparison](benchmark/four/RESULTS.md) reused **1,000 of 1,000** keyed rows on reversal.

Those counts describe specific checks. There is no agreed denominator for all work to reach 1.0. Production hosting is available for testing under application-specific load.

## ✅ Available today

| Area | Working behavior | Evidence |
| --- | --- | --- |
| Rust compiler and CLI | Scaffold, validate, build, serve locally and clean a project. Imports resolve recursively with cycle detection. | [Commands](docs/CLI_REFERENCE.md) |
| Zig compiler and CLI | Python UI compiler, nested dependencies, incremental builds, function HMR, Linux HTTPS host, Python worker pool and browser runtime | [Zig guide](zigsrc/README.md) |
| Components and styling | State, props, slots, bindings, scoped CSS and built-in utility engines | [Component example](examples/07-components-slots/app.zvelte) |
| Browser updates | Reuse rows by key or position, keep matching branches, release removed rows and skip unchanged simple text writes | [Browser regression tests](benchmark/checks/runtime.mjs) |
| Routing and hydration | Build static route pages and attach handlers to matching DOM | [Router example](examples/09-v030-router-ssr-ws/app.zvelte) |
| Production server | HTTPS, Bearer authentication, browser sessions, per-peer rate limits and queued writes | [Deployment guide](docs/PRODUCTION.md) · [SQLite orders example](examples/11-orders-api/README.md) |
| Python integration | HTTP RPC, generator streaming, WebSocket calls and a supervised local worker | [Python API](examples/03-python-api/app.zvelte) · [Streaming](examples/08-v020-showcase/app.zvelte) |
| Optional Rust compute | Native shared libraries, a WebAssembly subset, string and JSON transfer, and selected WASI functions | [WASM example](examples/10-v040-wasm-memory/app.zvelte) |
| Distribution | Release build scripts, platform wheel builder and Python launcher | [Packaging script](scripts/build_wheel.py) · [Release workflow](.github/workflows/release.yml) |

## 🧪 Current limits and follow-up

- **Zig coverage** · Verify additional platforms and larger deployments. The Linux host uses a thread per connection and supports fixed-length HTTP request bodies. Compiler behavior on every input has yet to be compared.
- **Reactivity** · Both source builds track nested scalar fields, constant indexes and some derived expressions. Dynamic indexes, mutable objects and arbitrary calls still need conservative checks. See the [dependency tests](benchmark/checks/dependencies.mjs).
- **List cost** · The [six-app report](benchmark/REPORT.md) measures append, reversal, clearing and retained heap. Test larger rows with actions, nested components and editable controls.
- **Hydration** · Prerendering handles a subset of expressions. Structural mismatches can replace nodes. Chromium was tested. Firefox, Safari and mobile coverage remain open.
- **Development reload** · Both source builds keep state through compatible Python function edits as well as text and CSS changes. Structural edits, lifecycle hooks, other script languages and SSR still need broader support.
- **Diagnostics** · The checker catches missing template references but can accept invalid embedded JavaScript. Accessibility and unused CSS probes also need broader coverage.
- **Deployment** · The dev server shares one Python worker. Protect server files and review source maps before publishing any assets.

## 🎯 Planned 1.0 milestones

| Milestone | Status | What remains |
| --- | --- | --- |
| Production hosting | 🟡 Implemented locally | Both [10-minute HTTPS runs](benchmark/four/RESULTS.md) passed. Validate day-long traffic, multiple hosts, proxy configuration and recovery on each target platform |
| Editor tooling | ⬜ Open | Language server and VS Code support for highlighting, diagnostics and completion |

These are roadmap items. No release date is committed. For today's setup, follow the [user guide](docs/GETTING_STARTED.md).

## 📜 Milestones so far

| Version | Main additions |
| --- | --- |
| 0.0.x | CLI, templates, bindings, Python RPC, native modules, reload and utility styles |
| 0.1.0 | Multiple components, props, slots, scoped CSS and source maps |
| 0.2.x | Async UI, streaming, directives, WebAssembly and the return to the Rust compiler |
| 0.3.0 | Router, static route generation, WebSocket RPC and minification |
| 0.4.0 | WASM memory, string and JSON support, selected WASI functions, native strings and wheel packaging |
| 0.5.0 | Rust and Zig servers, keyed DOM updates, hydration, authenticated orders API and four-way measurements |
| 0.6.0 | Browser alert handlers in Python syntax and Windows virtual environment support for new Rust CLI projects |
| 0.7.0 | Rust Python UI compiler, scalar dependencies, incremental parsing, text and CSS hot updates |
| 0.8.0 | Python UI in Zig, nested dependency tracking, grouped updates and compatible Python function HMR |
