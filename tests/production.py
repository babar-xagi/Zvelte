"""Exercise real HTTP, SSE, WebSocket and worker lifecycles without pip dependencies."""
import base64
import concurrent.futures
import contextlib
import gzip
import http.client
import json
import os
from pathlib import Path
import re
import socket
import subprocess
import sys
import tempfile
import time
import unittest

BIN = str(Path(sys.argv.pop()).resolve())
APP = """<script lang="python">
import os
import time
from math import sqrt
print("startup log")
def total(values):
    print("request log")
    return sum(values)
def sequence():
    yield "first"
    yield "second"
def fail():
    raise ValueError("private-message")
def crash():
    os._exit(1)
def slow():
    time.sleep(5)
def pid():
    time.sleep(0.04)
    return os.getpid()
def hold():
    with open("entered", "w"):
        pass
    time.sleep(.25)
    return 1
def write_gate():
    with open("writer.running", "x"):
        pass
    try:
        deadline = time.monotonic() + 4
        while not os.path.exists("writer.release"):
            if time.monotonic() >= deadline:
                raise RuntimeError("test guard timed out")
            time.sleep(.01)
        return True
    finally:
        os.remove("writer.running")
def private():
    return "private-message"
</script>
<h1>Production</h1>
"""
ALLOW = "total,sequence,fail,crash,slow,pid"


class Server(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name)
        (self.root / "app.toml").write_text(
            '[project]\nname="Production"\n[build]\noutput="out"\nasset_hashing=true\n'
            '[routing]\nprerender=["/about"]\n[python]\nexecutable="'
            + Path(sys.executable).as_posix() + '"\n'
        )
        self.build(APP)

    def build(self, text):
        (self.root / "app.zvelte").write_text(text)
        subprocess.run([BIN, "build"], cwd=self.root, check=True, stdout=subprocess.PIPE)

    @contextlib.contextmanager
    def start(self, *args):
        with subprocess.Popen([BIN, "start", "--port", "0", *args], cwd=self.root,
                              stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True) as proc:
            try:
                first = proc.stdout.readline()
                self.assertIn("production listening", first)
                self.port = int(re.search(r"127.0.0.1:(\d+)", first)[1])
                yield proc
            finally:
                proc.terminate()
                try:
                    proc.wait(timeout=4)
                except subprocess.TimeoutExpired:
                    proc.kill()
                    raise
                if os.name == "posix":
                    self.assertEqual(proc.returncode, 0)

    def request(self, path, body=None, headers=None, status=200):
        conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=4)
        try:
            conn.request("GET" if body is None else "POST", path, body, headers or {})
            res = conn.getresponse()
            data = res.read()
            self.assertEqual(res.status, status, data[:200])
            return res.headers, data
        finally:
            conn.close()

    def rpc(self, method, params=None, status=200):
        data = json.dumps(dict(method=method, params=params or []), indent=2)
        return json.loads(self.request("/api/rpc", data, {"Content-Type": "application/json"}, status)[1])

    def test_build_only_and_assets(self):
        # Drop the entire source tree and leave the old worker on disk.
        self.build("<h1>Static</h1>")
        (self.root / "app.zvelte").unlink()
        with self.start():
            html = self.request("/")[1]
            self.assertIn(b"Static", html)
            self.request("/about/")
            bundle = re.search(rb'app\.[0-9a-f]+\.js', html)[0].decode()
            h, gz = self.request("/" + bundle, headers={"Accept-Encoding": "gzip"})
            self.assertEqual(h["Content-Encoding"], "gzip")
            self.assertIn("immutable", h["Cache-Control"])
            self.assertEqual(gzip.decompress(gz), self.request("/" + bundle, headers={"Accept-Encoding":"gzip;q=0"})[1])
            for path in ["worker.py", bundle + ".map", ".zvelte-build", "app.toml",
                         "libnative.so", "__zvelte_reload", "api/unknown"]:
                self.request("/" + path, status=404)
            self.rpc("total", [[1]], 404)

    def test_explicit_exports(self):
        for args in [[], ["--allow", "sqrt"], ["--allow", "handle_rpc"], ["--workers", "0"]]:
            result = subprocess.run([BIN, "start", "--port", "0", *args], cwd=self.root,
                                    capture_output=True, timeout=12)
            self.assertNotEqual(result.returncode, 0)

    def test_http_stream_and_concurrency(self):
        with self.start("--workers", "2", "--allow", ALLOW):
            self.request("/healthz")
            self.request("/readyz")
            self.assertEqual(self.rpc("total", {"values": [2**80, 3]})["result"], 2**80 + 3)
            self.assertEqual(self.rpc("fail", status=500), {"error": "RPC failed"})
            self.rpc("private", status=404)
            h = {"Content-Type": "application/json"}
            self.request("/api/rpc", "{}", status=415)
            self.request("/api/rpc", "{", h, 400)
            self.request("/api/rpc", "x"*270000, h, 413)
            self.request("/api/rpc", "{}", {**h, "Origin": "https://wrong.example"}, 403)
            self.request("/api/rpc", status=405)
            data = self.request("/api/rpc/stream", '{"method":"sequence"}', h)[1]
            self.assertEqual([json.loads(line[5:]) for line in data.splitlines() if line.startswith(b"data:")],
                             [{"chunk": "first"}, {"chunk": "second"}, {"done": True}])
            with concurrent.futures.ThreadPoolExecutor(4) as pool:
                pids = list(pool.map(lambda _: self.rpc("pid")["result"], range(6)))
                self.assertEqual(len(set(pids)), 2)
                answers = list(pool.map(lambda x: self.rpc("total", [[x, 1]])["result"], range(48)))
                self.assertEqual(answers, list(range(1, 49)))

    def test_recovery(self):
        with self.start("--workers", "1", "--allow", ALLOW, "--timeout-ms", "250"):
            for method, status in [("slow", 504), ("crash", 502)]:
                self.rpc(method, status=status)
                deadline = time.monotonic() + 5
                while True:
                    try:
                        answer = self.rpc("total", [[3, 4]])
                        self.assertEqual(answer["result"], 7)
                        break
                    except AssertionError:
                        if time.monotonic() > deadline:
                            raise
                        time.sleep(.05)

    def test_overload_and_keepalive(self):
        with self.start("--allow", "hold,total", "--workers", "1"):
            with concurrent.futures.ThreadPoolExecutor(12) as pool:
                def post(_):
                    conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=6)
                    try:
                        conn.request("POST", "/api/rpc", '{"method":"hold"}', {"Content-Type":"application/json"})
                        res = conn.getresponse()
                        res.read()
                        return res.status
                    finally:
                        conn.close()
                statuses = list(pool.map(post, range(12)))
                self.assertEqual(set(statuses), {200, 503})
            conn = http.client.HTTPConnection("127.0.0.1", self.port, timeout=4)
            try:
                for i in range(4):
                    conn.request("GET", "/healthz")
                    self.assertEqual(conn.getresponse().read(), b"ok\n")
                    if not i:
                        first = conn.sock
                    self.assertIsNotNone(first)
                    self.assertIs(first, conn.sock)
            finally:
                conn.close()

    @unittest.skipUnless(os.name == "posix", "POSIX SIGTERM")
    def test_shutdown_drains_active_rpc(self):
        with self.start("--workers", "1", "--allow", "hold") as proc:
            with concurrent.futures.ThreadPoolExecutor(1) as pool:
                future = pool.submit(self.rpc, "hold")
                deadline = time.monotonic() + 3
                while not (self.root / "entered").exists():
                    self.assertLess(time.monotonic(), deadline)
                    time.sleep(.01)
                proc.terminate()
                self.assertEqual(future.result(), {"result": 1})

    def test_serial_writes_leave_workers_for_reads(self):
        with self.start("--workers", "2", "--allow", "write_gate,total", "--serialize", "write_gate"):
            with concurrent.futures.ThreadPoolExecutor(3) as pool:
                first = pool.submit(self.rpc, "write_gate")
                try:
                    deadline = time.monotonic() + 3
                    while not (self.root / "writer.running").exists():
                        self.assertLess(time.monotonic(), deadline)
                        time.sleep(.01)
                    second = pool.submit(self.rpc, "write_gate")
                    read = pool.submit(self.rpc, "total", [[2, 5]])
                    self.assertEqual(read.result(timeout=2), {"result":7})
                finally:
                    (self.root / "writer.release").touch()
                self.assertEqual(first.result(), {"result":True})
                self.assertEqual(second.result(), {"result":True})

    def test_websocket(self):
        with self.start("--workers", "1", "--allow", ALLOW):
            with socket.create_connection(("127.0.0.1", self.port), timeout=4) as sock:
                key = base64.b64encode(os.urandom(16)).decode()
                sock.sendall((f"GET /api/ws HTTP/1.1\r\nHost: 127.0.0.1:{self.port}\r\n"
                              f"Origin: http://127.0.0.1:{self.port}\r\nUpgrade: websocket\r\n"
                              f"Connection: Upgrade\r\nSec-WebSocket-Key: {key}\r\n"
                              "Sec-WebSocket-Version: 13\r\n\r\n").encode())
                with sock.makefile("rb") as wire:
                    self.assertIn(b"101 ", wire.readline())
                    while wire.readline() not in (b"\r\n", b""):
                        pass
                    for msg, replies in [
                        ({"method":"sequence", "stream":True}, [{"chunk":"first"}, {"chunk":"second"}, {"done":True}]),
                        ({"method":"total", "params":[[10, 2]]}, [{"result":12}]),
                    ]:
                        payload = json.dumps({"id":7, **msg}).encode()
                        mask = os.urandom(4)
                        sock.sendall(bytes([129, 128+len(payload)]) + mask +
                                     bytes(c ^ mask[i % 4] for i, c in enumerate(payload)))
                        for expected in replies:
                            op, size = wire.read(2)
                            self.assertEqual(op, 129)
                            self.assertEqual(json.loads(wire.read(size)), {"id":7, **expected})


if __name__ == "__main__":
    unittest.main(verbosity=2)
