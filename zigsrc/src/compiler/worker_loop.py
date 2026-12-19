
# =======================================

if _zv_production:
    _zv_allowed = {}
    for _zv_name in sys.argv[2:]:
        _zv_func = globals().get(_zv_name)
        if (_zv_name.startswith("_") or not inspect.isfunction(_zv_func)
                or _zv_func.__module__ != __name__):
            raise RuntimeError("Invalid RPC export: " + _zv_name)
        _zv_allowed[_zv_name] = _zv_func

def _invoke_callable(func, params):
    if isinstance(params, list):
        return func(*params)
    elif isinstance(params, dict):
        return func(**params)
    return func(params)

def handle_rpc(payload):
    method = payload.get("method")
    params = payload.get("params", [])
    if not method:
        return {"error": "Missing 'method' in RPC request"}
    func = (_zv_allowed if _zv_production else globals()).get(method)
    if not func or not callable(func):
        return {"error": f"Function '{method}' not found on Python server"}
    try:
        res = _invoke_callable(func, params)
        if inspect.isgenerator(res):
            res = list(res)
        elif inspect.isasyncgen(res):
            async def _collect():
                items = []
                async for item in res:
                    items.append(item)
                return items
            res = asyncio.run(_collect())
        elif inspect.iscoroutine(res):
            res = asyncio.run(res)
        return {"result": res}
    except Exception as e:
        return {"error": str(e), "traceback": traceback.format_exc()}

def _emit_line(obj):
    if _zv_production:
        if "error" in obj:
            print(obj.get("traceback", "RPC failed"), file=sys.stderr)
            obj = {"error": "RPC failed"}
        line = json.dumps(obj, allow_nan=False, separators=(",", ":"))
    else:
        line = json.dumps(obj)
    _zv_output.write(line + "\n")
    _zv_output.flush()

def handle_rpc_stream(payload):
    method = payload.get("method")
    params = payload.get("params", [])
    req_id = payload.get("id")
    if not method:
        err = {"error": "Missing 'method' in RPC stream request"}
        if req_id is not None:
            err["id"] = req_id
        _emit_line(err)
        return
    func = (_zv_allowed if _zv_production else globals()).get(method)
    if not func or not callable(func):
        err = {"error": f"Function '{method}' not found on Python server"}
        if req_id is not None:
            err["id"] = req_id
        _emit_line(err)
        return
    try:
        res = _invoke_callable(func, params)
        if inspect.isgenerator(res):
            for chunk in res:
                msg = {"chunk": chunk}
                if req_id is not None:
                    msg["id"] = req_id
                _emit_line(msg)
        elif inspect.isasyncgen(res):
            async def _drain():
                async for chunk in res:
                    msg = {"chunk": chunk}
                    if req_id is not None:
                        msg["id"] = req_id
                    _emit_line(msg)
            asyncio.run(_drain())
        elif inspect.iscoroutine(res):
            val = asyncio.run(res)
            msg = {"chunk": val}
            if req_id is not None:
                msg["id"] = req_id
            _emit_line(msg)
        else:
            msg = {"chunk": res}
            if req_id is not None:
                msg["id"] = req_id
            _emit_line(msg)
        done = {"done": True}
        if req_id is not None:
            done["id"] = req_id
        _emit_line(done)
    except Exception as e:
        err = {"error": str(e), "traceback": traceback.format_exc()}
        if req_id is not None:
            err["id"] = req_id
        _emit_line(err)

def main():
    global _zv_principal
    if _zv_production:
        if "_native_lib" in globals() and _native_lib is None:
            raise RuntimeError("Cannot load native library")
        _emit_line({"ready": True})
    try:
        while True:
            line = sys.stdin.readline()
            if not line:
                break
            line = line.strip()
            if not line:
                continue
            try:
                req = json.loads(line)
                _zv_principal = (req.get("principal") or None) if _zv_production else None
                if req.get("stream"):
                    handle_rpc_stream(req)
                else:
                    res = handle_rpc(req)
                    if "id" in req:
                        res["id"] = req["id"]
                    _emit_line(res)
            except Exception as err:
                _emit_line({"error": str(err)})
    except KeyboardInterrupt:
        sys.exit(0)

if __name__ == "__main__":
    main()
