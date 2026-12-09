# ⚡ Example 10: Zvelte `v0.4.0` (WebAssembly Linear-Memory Strings, JSON & WASI Preview 1)

Full showcase of **Zvelte `v0.4.0`** shared linear-memory WebAssembly string/JSON marshaling and WASI host bindings compiled with zero external Rust crates.

## ✨ Features Demonstrated

- **Shared Linear Memory & Bump Allocator (`__zvelte_alloc` / `__zvelte_reset_heap` / `__zvelte_memcpy`):** Automatically exported in `app.wasm` (Section 5 Memory + Section 6 mutable `__heap_ptr` Global + Section 11 Static Data Segment).
- **UTF-8 String Passing (`s: &str -> i32` & `s: &str -> String`):** `count_vowels(s)` reads bytes from WASM linear memory via `s.byte_at(i)` and `b'a'` literals; `to_uppercase_wasm(s)` allocates output bytes via `mem_alloc`, writes via `mem_store_u8`, and returns a fat-pointer `i64` via `str_pack(out, len)` decoded automatically by `TextDecoder`.
- **JSON Round-Trip Marshaling (`payload: Json -> Json`):** `wrap_json_wasm(payload)` receives a `JSON.stringify`-encoded payload in linear memory, wraps it with static Section 11 data via `mem_copy_str` + `mem_copy`, and returns parsed JSON to JS.
- **WASI Preview 1 (`wasi_snapshot_preview1.fd_write`):** `wasi_log(out, total)` writes directly to the browser WASI stdout shim (`window.__zvelte_wasi_stdout` + `console.log`).
- **Python Server Parity:** Cross-checks WASM browser results against CPython `worker.py` over RPC.

## 🚀 Run

```bash
zvelte check examples/10-v040-wasm-memory
zvelte build examples/10-v040-wasm-memory
zvelte dev examples/10-v040-wasm-memory
```
