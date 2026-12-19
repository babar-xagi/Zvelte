#!/usr/bin/env python3
import sys
import json
import traceback
import asyncio
import inspect

_zv_production = sys.argv[1:2] == ["--zvelte-serve"]
_zv_output = sys.stdout
_zv_principal = None
def zvelte_user():
    return _zv_principal

if _zv_production:
    sys.stdout = sys.stderr  # Keep user print() calls off the RPC channel.

