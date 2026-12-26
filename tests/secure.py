"""End-to-end checks of the Zvelte HTTPS server and real orders example."""
import base64
import concurrent.futures as cf
import contextlib
import http.client
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import socket
import sqlite3
import ssl
import subprocess as sp
import sys
import tempfile
import time
import unittest

BIN = Path(sys.argv.pop()).resolve()
EXAMPLE = Path(__file__).resolve().parents[1] / "examples/11-orders-api"
METHODS = "create_order,get_order,list_orders,update_order,delete_order"


@unittest.skipUnless(shutil.which("openssl"), "requires the OpenSSL command for a temporary certificate")
class SecureOrders(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        tmp = tempfile.TemporaryDirectory()
        cls.addClassCleanup(tmp.cleanup)
        cls.root = Path(tmp.name)
        for name in ["app.zvelte", "app.toml", "schema.sql", "init_db.py"]:
            shutil.copyfile(EXAMPLE/name, cls.root/name)
        cfg = cls.root/"app.toml"
        cfg.write_text(cfg.read_text().replace('"python3"', json.dumps(Path(sys.executable).as_posix())))
        sp.run([sys.executable, "init_db.py"], cwd=cls.root, check=True)
        sp.run([BIN, "build"], cwd=cls.root, check=True, stdout=sp.PIPE)
        sp.run(["openssl", "req", "-x509", "-newkey", "rsa:2048", "-nodes", "-days", "1",
                "-subj", "/CN=localhost", "-addext", "subjectAltName=IP:127.0.0.1,DNS:localhost",
                "-keyout", "key.pem", "-out", "cert.pem"], cwd=cls.root, check=True, stderr=sp.PIPE)
        cls.ssl = ssl.create_default_context(cafile=str(cls.root/"cert.pem"))
        cls.token, cls.alice = secrets.token_urlsafe(32), secrets.token_urlsafe(32)
        (cls.root/"credentials").write_text(f"demo:{cls.token}\nalice:{cls.alice}\n")
        cls.base = [BIN, "start", "--port", "0", "--allow", METHODS, "--serialize", "create_order,update_order,delete_order", "--workers", "2"]
        cls.secure = ["--tls-cert", "cert.pem", "--tls-key", "key.pem", "--auth-file", "credentials"]

    @contextlib.contextmanager
    def start(self, *limits):
        with sp.Popen([*self.base, *self.secure, *limits], cwd=self.root, stdout=sp.PIPE, text=True,
                      env={k:v for k,v in os.environ.items() if k != "ORDERS_DB"}) as proc:
            try:
                msg = proc.stdout.readline()
                self.assertIn("production listening", msg)
                self.port = int(re.search(r"https://127.0.0.1:(\d+)", msg)[1])
                self.origin = f"https://127.0.0.1:{self.port}"
                yield
            finally:
                proc.terminate()
                proc.wait(timeout=8)

    def send(self, path="/api/rpc", data=None, status=200, token=None, method="POST", **headers):
        conn = http.client.HTTPSConnection("127.0.0.1", self.port, context=self.ssl, timeout=5)
        try:
            conn.connect()
            self.assertIn(conn.sock.version(), ("TLSv1.2", "TLSv1.3"))
            if token:
                headers["Authorization"] = "Bearer " + token
            body = None
            if data is not None:
                headers["Content-Type"] = "application/json"
                body = json.dumps(data)
            conn.request(method, path, body, headers)
            res = conn.getresponse()
            response = res.read()
            self.assertEqual(res.status, status, response[:100])
            return res.headers, response
        finally:
            conn.close()

    def rpc(self, method, *params, key=None):
        _, reply = self.send(token=key or self.token, data={"method":method, "params":params})
        return json.loads(reply)["result"]

    def test_startup_fails_closed(self):
        (self.root/"empty").write_text("")
        for opts in [["--tls-cert", "cert.pem"], ["--tls-key", "key.pem"],
                     ["--tls-cert", "key.pem", "--tls-key", "key.pem"],
                     ["--auth-file", "empty"], ["--rate-limit", "0"], ["--burst", "4"],
                     ["--serialize","missing"], ["--host", "0.0.0.0"]]:
            run = sp.run([*self.base, *opts], cwd=self.root, capture_output=True, timeout=5)
            self.assertNotEqual(run.returncode, 0, opts)

    def test_browser_session_and_origin(self):
        with self.start():
            for path in ["/api/rpc", "/api/rpc/stream", "/api/ws", "/api/session"]:
                h, _ = self.send(path, status=401, method="GET" if path=="/api/ws" else "POST")
                self.assertEqual(h["WWW-Authenticate"], "Bearer")
            self.send(token="invalid", status=401)
            self.send("/readyz", method="GET")
            self.send("/credentials", method="GET", status=404)
            self.send("/key.pem", method="GET", status=404)
            self.send("/orders.sqlite", method="GET", status=404)
            self.send(token=self.token, data={"method":"get_order","principal":"demo","params":[1]}, status=400)
            h, _ = self.send("/api/session", token=self.token, status=204, Origin=self.origin)
            for part in ["__Host-zvelte=", "HttpOnly", "Secure", "SameSite=Strict", "Max-Age=3600"]:
                self.assertIn(part, h["Set-Cookie"])
            cookie = h["Set-Cookie"].split(";")[0]
            data = {"method":"get_order","params":[1]}
            self.send(data=data, Cookie=cookie, status=401)
            self.send(data=data, Cookie=cookie, Origin="https://wrong.example", status=403)
            _, body = self.send(data=data, Cookie=cookie, Origin=self.origin)
            self.assertEqual(json.loads(body)["result"]["id"], 1)
            _, stream = self.send("/api/rpc/stream",data, Cookie=cookie, Origin=self.origin)
            self.assertIn(b'"done":true', stream)
            self.send("/api/session", method="DELETE", status=204, Cookie=cookie, Origin=self.origin)
            self.send(data=data, Cookie=cookie, Origin=self.origin, status=401)

    def test_rate_and_refill(self):
        with self.start("--rate-limit", "1", "--burst", "2"):
            self.send(status=401)
            self.send(status=401, **{"X-Forwarded-For":"192.0.2.9"})
            h, _ = self.send("/api/rpc/stream", token=self.token, status=429)
            self.assertEqual(h["Retry-After"], "1")
            self.send("/healthz", method="GET")
            time.sleep(1.05)
            self.assertEqual(self.rpc("get_order", 1)["id"], 1)

    def test_wss_rate_limit(self):
        with self.start("--rate-limit", "1", "--burst", "2"):
            raw = socket.create_connection(("127.0.0.1", self.port), timeout=5)
            with self.ssl.wrap_socket(raw, server_hostname="127.0.0.1") as sock:
                key = base64.b64encode(os.urandom(16)).decode()
                sock.sendall((f"GET /api/ws HTTP/1.1\r\nHost: 127.0.0.1:{self.port}\r\n"
                              f"Origin: {self.origin}\r\nAuthorization: Bearer {self.token}\r\n"
                              f"Connection: Upgrade\r\nUpgrade: websocket\r\nSec-WebSocket-Key: {key}\r\n"
                              "Sec-WebSocket-Version: 13\r\n\r\n").encode())
                with sock.makefile("rb") as wire:
                    self.assertIn(b"101 ", wire.readline())
                    while wire.readline() not in (b"\r\n", b""):
                        pass
                    for n in range(2):
                        msg = b'{"method":"get_order","params":[1],"id":1}'
                        mask = os.urandom(4)
                        sock.sendall(bytes([129,128+len(msg)])+mask+bytes(c^mask[i%4] for i,c in enumerate(msg)))
                        op,size = wire.read(2)
                        if n:
                            self.assertEqual(op,136)
                        else:
                            self.assertEqual(op,129)
                            self.assertEqual(json.loads(wire.read(size))["result"]["id"],1)

    def test_transaction_isolation_and_concurrent_updates(self):
        with self.start():
            oid = 60000
            self.assertEqual(self.rpc("create_order",oid,1,[[1,2],[1,3]]), {"error":"conflict"})
            self.assertEqual(self.rpc("get_order",oid), {"error":"not_found"})
            self.assertEqual(self.rpc("create_order",oid,1,[[1,2],[3,1]]), {"id":oid,"version":1})
            self.assertEqual(self.rpc("get_order",oid)["cents"], 335)
            self.assertEqual(self.rpc("get_order",oid,key=self.alice), {"error":"not_found"})
            self.assertEqual(self.rpc("list_orders","open",oid+1,2,key=self.alice), [])
            self.assertEqual(self.rpc("delete_order",oid,1,key=self.alice), {"error":"conflict"})
            with cf.ThreadPoolExecutor(2) as pool:
                answers = list(pool.map(lambda status:self.rpc("update_order",oid,1,status), ("paid","cancelled")))
            self.assertCountEqual(answers,[{"id":oid,"version":2},{"error":"conflict"}])
            self.assertEqual(self.rpc("delete_order",oid,1), {"error":"conflict"})
            self.assertEqual(self.rpc("delete_order",oid,2), {"id":oid,"version":2})
            self.assertEqual(self.rpc("get_order",oid), {"error":"not_found"})
        with sqlite3.connect(self.root/"orders.sqlite") as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM items WHERE oid=?", (oid,)).fetchone()[0],0)
            self.assertEqual(db.execute("SELECT action FROM audit WHERE oid=? ORDER BY seq",(oid,)).fetchall(),
                             [("create",),("update",),("delete",)])
            self.assertEqual(db.execute("PRAGMA integrity_check").fetchone(), ("ok",))
            self.assertEqual(db.execute("PRAGMA foreign_key_check").fetchall(), [])

if __name__ == "__main__":
    unittest.main(verbosity=2)
