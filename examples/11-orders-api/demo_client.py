"""Exercise one order over verified HTTPS. Run beside the local setup in README.md."""
import http.client
import json
from pathlib import Path
import secrets
import ssl

root = Path(__file__).resolve().parent / ".local"
ctx = ssl.create_default_context(cafile=str(root / "cert.pem"))
conn = http.client.HTTPSConnection("127.0.0.1", 8443, context=ctx, timeout=10)
name, token = (root / "credentials").read_text().splitlines()[0].split(":")

def call(method, *params):
    body = json.dumps({"method":method, "params":params})
    conn.request("POST", "/api/rpc", body,
                 {"Content-Type":"application/json", "Authorization":"Bearer " + token})
    response = conn.getresponse()
    payload = json.loads(response.read())
    if response.status != 200 or "result" not in payload:
        raise RuntimeError(f"{method}: HTTP {response.status}")
    result = payload["result"]
    print(method, result)
    return result

try:
    oid = 100000 + secrets.randbelow(1000000000)
    created = call("create_order", oid, 7, [[1, 2], [3, 1]])
    # Never update a pre-existing order if a random ID collides.
    if created != {"id":oid, "version":1}:
        raise RuntimeError("Could not create a new order")
    assert call("get_order", oid)["cents"] == 335
    updated = call("update_order", oid, created["version"], "paid")
    call("list_orders", "paid", oid+1, 3)
    call("delete_order", oid, updated["version"])
    assert call("get_order", oid) == {"error":"not_found"}
finally:
    conn.close()
