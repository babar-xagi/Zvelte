# 🚀 Serve a Zvelte build

The default Cargo build includes the Rust HTTP server. Use `cargo build --locked --release --no-default-features` for a compiler and development server without the production server dependencies.

## ⚡ Using the Zig server

On Linux or WSL2, follow the [Zig build instructions](../zigsrc/README.md). Use `export PATH="$PWD/zigsrc/zig-out/bin:$PATH"` at the repository root in place of the Cargo setup below. Run `zvelte build` with the same CLI you use for `zvelte start`. The example commands and the orders API use the same flags on both hosts.

The rest of this guide describes the Rust host. Zig uses OpenSSL and a bounded thread-per-connection design with fixed-length HTTP request bodies. See [Zig server limits](../zigsrc/README.md#-running-a-production-build) before choosing a deployment target.

## Run the Python API example

From the repository root on Linux or WSL, install the Rust toolchain and Python 3.10+ first.

```bash
cargo build --locked --release
export PATH="$PWD/target/release:$PATH"
zvelte build examples/03-python-api
zvelte start examples/03-python-api --port 3000 --workers 2 \
  --allow compute_factorial,get_server_info,generate_powers
```

Open [the local page](http://127.0.0.1:3000/) or send a request from a second shell.

```bash
curl -fsS http://127.0.0.1:3000/readyz
curl -fsS -H 'Content-Type: application/json' \
  -d '{"method":"compute_factorial","params":[5]}' \
  http://127.0.0.1:3000/api/rpc
```

The second command returns `{"result":"5! = 120"}`. The example is for local verification. Before exposing it publicly, bound the factorial input and review the system information it returns.

## Deployment contract

1. Build in a fresh release directory. Keep the matching `app.toml`, the entire configured output directory including the hidden `.zvelte-build` file, and any application dependencies together. Rebuild older releases before using `start`. Set `[python] executable` to the Python interpreter in your application environment. A static-only build needs no Python process or `--allow`.
2. Start the server as an unprivileged user. Serve a read-only release and change versions by starting a fresh process. The server never rebuilds or watches source files. Each Python process runs module initialization independently. Store shared or durable data outside worker memory.
3. Configure native TLS and credentials as in the [orders example](../examples/11-orders-api/README.md). Configure a public hostname with `--origin https://app.example.org`. If using a reverse proxy, validate the host and apply per-client limits there as well. A loopback origin served over HTTP supports Bearer clients. The built-in browser session endpoint requires HTTPS at Zvelte itself. Forward WebSocket upgrades and turn off proxy buffering for SSE. Treat the JSON API, streaming API and WebSocket as equivalent entry points.
4. Probe `GET /healthz` for liveness and `GET /readyz` for at least one initialized worker or a static-only release. Observe worker errors on stderr and protect those logs. Send SIGTERM to the Rust process on Unix for up to 10 seconds of HTTP drain time. WebSocket sessions close during shutdown. Set the process supervisor's termination grace period above this interval. Use OS or container limits for CPU, memory and child processes.

**Access control.** Only names listed in `--allow` can be called. Export public top-level functions defined in the worker, including generated native wrappers. Imported functions and private names are rejected at startup. Without an auth file, any caller on the loopback API can invoke the allowed functions. Browser Origin checks do not authenticate users. Assign trusted credentials and enforce authorization in each handler. Static assets and health probes are public. Never put secrets in frontend state or serve the whole build directory through a static file server.

## Options and limits

| Option | Default | Behavior |
| --- | --- | --- |
| `--host` | `127.0.0.1` | IP address to listen on |
| `--port` | `3000` | Exact TCP port, with 0 for an OS-assigned test port |
| `--workers` | Up to 4 available CPUs | 1–32 persistent Python processes. Tune for memory and workload |
| `--allow` | Empty | Comma-separated method names required for a worker build |
| `--origin` | Same scheme and host on localhost or an IP address | Exact external HTTP(S) origin to accept from browsers |
| `--tls-cert` and `--tls-key` | Off | PEM certificate chain and matching private key. Pass both paths relative to the launch directory or use absolute paths |
| `--auth-file` | Off on loopback | Private file of named Bearer keys. A missing or empty configured file stops startup |
| `--rate-limit` | Off on loopback | Per-peer API tokens replenished each second. Integer range 1–1,000,000 |
| `--burst` | Same as rate | Maximum tokens in the bucket. Requires a rate limit |
| `--serialize` | Empty | Comma-separated subset of allowed methods sharing one FIFO queue |
| `--timeout-ms` | `30000` | 10–300000 ms per RPC including queue time |

The Rust server uses Tokio, Hyper HTTP/1.1 and Axum. It preloads the generated HTML, configured prerendered pages, JavaScript and optional WASM. It negotiates cached gzip bodies and marks hashed JavaScript immutable. The cache budget is 128 MiB including compressed copies. Source maps, native libraries, workers and arbitrary files have no public file route.

| Resource | Limit and failure behavior |
| --- | --- |
| Connections | 256 permits shared by HTTP and WebSocket sessions. Excess sockets can close immediately. HTTP connections last at most 10 minutes. WebSocket reads have a 60-second idle timeout |
| Request | 10 seconds for headers, 5 seconds for an HTTP body, 256 KiB per JSON body or WebSocket message |
| Queue | Four pending calls per worker across the pool. HTTP RPC returns 503 on saturation |
| Reply | 1 MiB per worker frame and 16 MiB per streamed call. Slow readers apply backpressure |
| Worker failure | HTTP 502 for a lost worker and 504 for a timed-out call. A failed or interrupted exchange retires the worker before reuse. No automatic replay of a submitted RPC |

Use `POST /api/rpc` with JSON, `POST /api/rpc/stream` for server-sent events or `GET /api/ws` for WebSocket RPC. The WebSocket protocol requires a numeric or string `id`. Each socket processes calls in order. After a streaming response begins, check the final `done` or `error` frame. Treat disconnection before a terminal frame as an incomplete call. Use idempotency keys in your application before retrying writes.

## 🔐 Credentials, sessions and rate limits

The server refuses non-loopback RPC without a certificate, private key, credential file and rate limit. Use a CA-issued chain for your hostname. Rustls negotiates TLS 1.2 or 1.3 with HTTP/1.1 and a five-second handshake deadline. This build uses the ring provider. Rustls marks the provider deprecated because it lacks post-quantum algorithms. Certificate renewal and key rotation require a restart.

Use a private file with at most 256 lines in the form `account:token`. Keep the file outside the build tree with owner-only permissions. Names accept 1–64 ASCII letters, digits, dots, underscores or hyphens. Generate independent, high-entropy tokens such as `secrets.token_urlsafe(32)`. The loader accepts 32–128 URL-safe alphanumeric, underscore or hyphen characters. These keys grant access to all allowed methods. Rotate them as service credentials and use an identity provider when you need password login, MFA or role management.

- **API clients** send `Authorization: Bearer <token>` with each call, stream or WebSocket upgrade. In Python, `zvelte_user()` reads the authenticated account or returns `None` for anonymous calls. Read it during the request and scope database queries to that value. A client cannot supply the principal in the JSON envelope.
- **Browser clients** can exchange a token once via `POST /api/session` on HTTPS. The server sets an opaque, host-only, Secure, HttpOnly, SameSite=Strict cookie for one hour. The browser must send a matching Origin for cookie calls. Same-origin RPC helpers and WebSocket connections use the cookie automatically. To sign out, send `DELETE /api/session` with the cookie. Logout invalidates that session for subsequent calls and WebSocket messages. A restart clears all sessions. The in-process store has a 4,096-session limit.
- **Rate limits** count API requests before authentication, including session calls, the WebSocket upgrade and each subsequent RPC message. HTTP returns 429 with a one-second Retry-After. Over-limit WebSocket sessions close. A bucket belongs to the TCP peer. Forwarded headers do not change the key. Each process has its own bounded bucket map. Plan separately for NAT, proxy traffic and multiple instances.
- **SQLite writes** can share a single write permit. Use `--serialize create_order,update_order,delete_order` with those functions in `--allow`. Up to four waiters per worker can queue for the permit. The deadline includes this wait. Reads can still use any available worker. The permit covers this server process only. Keep transactions short and use database constraints for correctness across processes.

## Verification

Run `cargo test --locked --test production` to exercise HTTP, SSE, WebSocket, private files, concurrency, worker replacement, overload, keep-alive and Unix shutdown. The [local benchmark](../benchmark/zvelte-reflex-nextjs.html) covers both a small JSON sum and authenticated SQLite CRUD. The [reproduction guide](../benchmark/secure/README.md) describes the load profile and database checks. Profile your own queries, authentication, proxy, long-running traffic and failure recovery before choosing capacity.
