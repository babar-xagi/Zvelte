"""Temporary projects for the production server integration suites."""
import os
import shutil
import tempfile
import time
from pathlib import Path


def temporary_project(register_cleanup):
    tmp = tempfile.TemporaryDirectory()

    def cleanup():
        if os.name == "nt":
            # TerminateProcess stops the host, not its Python children. They
            # release their cwd and SQLite handles after seeing stdin EOF.
            deadline = time.monotonic() + 5
            while True:
                try:
                    shutil.rmtree(tmp.name)
                    break
                except PermissionError as exc:
                    if exc.winerror not in (5, 32) or time.monotonic() >= deadline:
                        raise
                    time.sleep(0.05)
        tmp.cleanup()

    register_cleanup(cleanup)
    return Path(tmp.name)
