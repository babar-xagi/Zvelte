"""Reflex application with its built-in Starlette API transformer."""
import hmac
import os
import time
from pathlib import Path
import reflex as rx
from starlette.applications import Starlette
from starlette.responses import JSONResponse
from starlette.routing import Route
import store

KEYS = [s.split(":") for s in Path(os.environ["ORDERS_AUTH"]).read_text().splitlines()]
RATE = int(os.environ["ORDERS_RATE"])
tokens = RATE
last = time.monotonic()
METHODS = {name:getattr(store,name) for name in
           ("create_order","get_order","update_order","list_orders","delete_order")}

async def rpc(request):
    global tokens, last
    now = time.monotonic()
    tokens = min(RATE, tokens + (now-last)*RATE)
    last = now
    if tokens < 1:
        return JSONResponse({"error":"limited"},status_code=429,headers={"Retry-After":"1"})
    tokens -= 1
    owner = None
    for name,key in KEYS:
        if hmac.compare_digest(request.headers.get("authorization","").encode(), ("Bearer "+key).encode()):
            owner = name
    if not owner:
        return JSONResponse({"error":"unauthorized"},status_code=401)
    data = await request.json()
    fn = METHODS.get(data.get("method"))
    if not fn or not isinstance(data.get("params"),list):
        return JSONResponse({"error":"invalid"},status_code=400)
    # The same synchronous transaction body as Zvelte. No await inside the call.
    store.zvelte_user = lambda: owner
    return JSONResponse({"result":fn(*data["params"])})

app = rx.App(api_transformer=Starlette(routes=[Route("/api/rpc",rpc,methods=["POST"])]))
app.add_page(lambda: rx.el.p("Order ledger"), route="/")
application = app()
