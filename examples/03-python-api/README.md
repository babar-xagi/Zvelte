# 🐍 Python Server Integration Example (Zvelte)

This example demonstrates how **Zvelte** empowers Python developers to build reactive web apps without writing backend boilerplate:

1. **`<script lang="python">`:** Server-side CPython worker executing functions (including `async def` coroutines) over line-buffered JSON-RPC.
2. **Fine-Grained DOM Updates:** Client state updates and awaited server function calls without Virtual DOM overhead.
3. **Zig-Powered Speed:** The compiler, bundler, and dev server are written in Zig (`0.17.1`) for sub-3ms builds (`2.671 ms` median).

## 🚀 Running the App

```bash
zvelte check examples/03-python-api
zvelte build examples/03-python-api
zvelte dev examples/03-python-api
```
