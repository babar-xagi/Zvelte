"""Zvelte — A Python reactive web framework powered by a zero-dependency Rust core."""

from .cli import build, check, clean, dev, find_binary, new, run, version

__version__ = "0.4.0"
__all__ = [
    "__version__",
    "find_binary",
    "run",
    "version",
    "new",
    "check",
    "build",
    "dev",
    "clean",
]
