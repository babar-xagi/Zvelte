# ⚡ Example 09: Zvelte `v0.3.0` (Client Router, SSR/SSG Multi-Page Build, WebSocket RPC & Minification)

Full-stack showcase of every **Zvelte `v0.3.0`** feature running with zero external Rust crates.

## ✨ Features Demonstrated

- **Client-Side Router (`<Router>`, `<Route path="...">`, `<Link to="...">`, `navigate()`):**
  - Exclusive `<Router>` switch with static routes (`/`, `/about`), dynamic segment parameters (`/posts/[slug]` → `{$params.slug}`), reactive `{$route.path}`, and wildcard `<Route path="*">` 404 fallback.
  - History API mode (`[routing] mode = "history"`) with automatic SPA fallback in `zvelte dev`.
- **Build-Time SSR & Multi-Page SSG Pre-Rendering (`[build] ssr = true`):**
  - Pre-renders all 4 configured routes (`["/", "/about", "/posts/rust-core", "/posts/websockets"]`) into SEO-ready HTML files (`dist/index.html`, `dist/about/index.html`, `dist/posts/rust-core/index.html`, `dist/posts/websockets/index.html`) including child component `<PostBadge>` props, slots, and `[data-zv-*]` scoped CSS.
  - Seamless client hydration on `DOMContentLoaded`.
- **Full Bidirectional WebSocket RPC (`ws://.../api/ws`):**
  - Pure-Rust RFC 6455 WebSocket upgrade server multiplexing JSON-RPC (`get_post_meta_ws(...)`) and live Python generator streaming (`stream_ws_updates_ws_stream(...)`) with automatic HTTP/SSE fallback.
- **Full AST/Token-Level JS & CSS Minification (`[build] minify = true`):**
  - Strips CSS comments and collapses whitespace while preserving `calc(100% - 0.5rem)`.
  - Performs Dead-Code Elimination (DCE) on unused runtime helpers, safely mangles compiler-internal DOM identifiers, and preserves 1:1 ECMA-426 v3 source map line alignment (`app.<8hex>.js.map`).

## 🚀 Run

```bash
zvelte check examples/09-v030-router-ssr-ws
zvelte build examples/09-v030-router-ssr-ws
zvelte dev examples/09-v030-router-ssr-ws
```
