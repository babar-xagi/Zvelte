# 🔐 Orders API with SQLite

The Rust or Zig host authenticates the request, checks the rate limit and sends the verified account name to a Python worker. Each worker owns one SQLite connection. The host queues write methods in order before choosing a worker. Read-only calls can use the other workers. The ledger uses foreign keys, atomic writes, WAL, full synchronization and optimistic version checks. Order IDs belong to an account. The product and customer catalogs are shared demo data.

## Start locally

From the repository root in Bash on Linux or WSL, use a current Rust toolchain, Python 3.10+ with SQLite 3.38+ and OpenSSL. Run the setup once in a clean example directory. For the [Zig server](../../zigsrc/README.md), replace the first two commands with `(cd zigsrc && zig build -Doptimize=ReleaseFast -Dstrip=true)` and `export PATH="$PWD/zigsrc/zig-out/bin:$PATH"`. The worker, schema, client and RPC methods are shared.

```bash
cargo build --locked --release
export PATH="$PWD/target/release:$PATH"
cd examples/11-orders-api
umask 077
mkdir .local
python3 init_db.py
python3 - <<'PY'
import secrets
with open(".local/credentials", "x") as f:
    print("demo:" + secrets.token_urlsafe(32), file=f)
    print("alice:" + secrets.token_urlsafe(32), file=f)
PY
openssl req -x509 -newkey rsa:2048 -nodes -days 7 -subj "/CN=localhost" \
  -addext "subjectAltName=IP:127.0.0.1,DNS:localhost" \
  -keyout .local/key.pem -out .local/cert.pem
zvelte build
zvelte start --port 8443 --workers 4 \
  --tls-cert .local/cert.pem --tls-key .local/key.pem \
  --auth-file .local/credentials --rate-limit 20 --burst 40 \
  --serialize create_order,update_order,delete_order \
  --allow create_order,get_order,list_orders,update_order,delete_order
```

Use `zvelte start` with the same options on subsequent launches. Keep the keys outside the build output. The self-signed certificate is for this local test. Use your service certificate and its full chain for a public hostname. See the [deployment guide](../../docs/PRODUCTION.md).

From another terminal at the repository root, run the client.

```bash
python3 examples/11-orders-api/demo_client.py
```

It checks the server certificate, creates a new order, reads the 335-cent total, marks it paid, lists recent orders, deletes its own order and confirms that the row is gone. The audit records remain. The example page only describes the API. Use the client or your own authenticated HTTP requests to work with data.

## API contract

Send JSON to `POST https://127.0.0.1:8443/api/rpc` with `Content-Type: application/json` and `Authorization: Bearer <token>`. The request body for one example is shown below.

```json
{"method":"create_order","params":[50001,7,[[1,2],[3,1]]]}
```

| RPC method | Positional parameters | Result |
| --- | --- | --- |
| `create_order` | Order ID, customer ID, 1–20 unique SKU/quantity pairs | ID and version 1. Prices are copied from the product catalog |
| `get_order` | Order ID | Customer name, status, version and sum in cents |
| `list_orders` | Status, exclusive upper ID bound, page size 1–50 | Account-filtered rows in descending ID order. Start at 2147483648 and use the last ID for the next page |
| `update_order` | Order ID, expected version, `paid` or `cancelled` | New version. Only open orders can transition |
| `delete_order` | Order ID, expected version | Deleted ID and version. Line items are removed by a foreign key cascade |

For success, read the `result` field. Domain failures return an error inside that field, such as `{"result":{"error":"conflict"}}` with HTTP 200. Handle `invalid`, `not_found` and `conflict` before using a result. Missing credentials return HTTP 401 and an exhausted bucket returns HTTP 429. The API never accepts an owner from the client. Use a new order ID for each create operation.

The initializer creates 10,000 orders and 30,000 items for `demo`, 1,000 customers and 100 products. Set `ORDERS_DB` to an absolute file path to use a different writable location and pass the same path to `init_db.py`. The initializer refuses to replace an existing file. Back up the database with SQLite's backup tools before migrations. A single SQLite file serializes writers. Multiple hosts would need a different storage and coordination design.
