"""Zvelte — A Python reactive web framework powered by a Rust compiler and server."""

from .cli import build, check, clean, dev, find_binary, new, run, start, version

__version__ = "0.5.0"
__all__ = [
    "__version__",
    "find_binary",
    "run",
    "version",
    "new",
    "check",
    "build",
    "dev",
    "start",
    "clean",
]
