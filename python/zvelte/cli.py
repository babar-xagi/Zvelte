"""CLI launcher and programmatic Python wrapper for the native Zvelte Rust binary."""

from __future__ import annotations

import os
import shutil
import stat
import subprocess
import sys
from pathlib import Path
from typing import Sequence


def _exe_name() -> str:
    return "zvelte.exe" if os.name == "nt" else "zvelte"


def find_binary() -> Path:
    """Locate the native `zvelte` binary across bundled wheel, env var, local build, or PATH."""
    exe = _exe_name()

    # 1. Explicit override via ZVELTE_BIN
    env_bin = os.environ.get("ZVELTE_BIN", "").strip()
    if env_bin:
        p = Path(env_bin)
        if p.is_file():
            return p

    # 2. Bundled inside installed platform wheel: zvelte/bin/zvelte[.exe]
    pkg_dir = Path(__file__).resolve().parent
    bundled = pkg_dir / "bin" / exe
    if bundled.is_file():
        if os.name != "nt" and not os.access(bundled, os.X_OK):
            try:
                bundled.chmod(bundled.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)
            except OSError:
                pass
        return bundled

    # 3. Local repository Cargo build output (for editable / source installs)
    repo_root = pkg_dir.parent.parent
    for profile in ("release", "release-small", "debug"):
        cand = repo_root / "target" / profile / exe
        if cand.is_file():
            return cand

    # 4. System PATH (avoid recursing back into this Python console script)
    which_path = shutil.which(exe)
    if which_path:
        resolved = Path(which_path).resolve()
        if resolved != Path(sys.argv[0]).resolve():
            return resolved

    raise FileNotFoundError(
        "Could not locate native 'zvelte' binary. "
        "Install a prebuilt platform wheel (`pip install zvelte`), set ZVELTE_BIN=/path/to/zvelte, "
        "or build from source with `cargo build --release`."
    )


def run(
    args: Sequence[str],
    *,
    capture_output: bool = False,
    check: bool = False,
    cwd: str | os.PathLike[str] | None = None,
) -> subprocess.CompletedProcess[str]:
    """Execute the native `zvelte` compiler CLI with the given arguments."""
    binary = find_binary()
    return subprocess.run(
        [str(binary), *args],
        cwd=str(cwd) if cwd is not None else None,
        capture_output=capture_output,
        text=True,
        check=check,
    )


def version() -> str:
    """Return the version string reported by the native `zvelte` binary."""
    res = run(["--version"], capture_output=True, check=True)
    return res.stdout.strip()


def new(name: str, *, cwd: str | os.PathLike[str] | None = None) -> int:
    return run(["new", name], cwd=cwd).returncode


def check(path: str | os.PathLike[str] = ".") -> int:
    return run(["check", str(path)]).returncode


def build(path: str | os.PathLike[str] = ".") -> int:
    return run(["build", str(path)]).returncode


def dev(path: str | os.PathLike[str] = ".") -> int:
    return run(["dev", str(path)]).returncode


def start(
    path: str | os.PathLike[str] = ".",
    *,
    allow: Sequence[str] = (),
    serialize: Sequence[str] = (),
    port: int = 3000,
    workers: int | None = None,
    origin: str | None = None,
    host: str | None = None,
    tls_cert: str | os.PathLike[str] | None = None,
    tls_key: str | os.PathLike[str] | None = None,
    auth_file: str | os.PathLike[str] | None = None,
    rate_limit: int | None = None,
    burst: int | None = None,
    timeout_ms: int | None = None,
) -> int:
    """Run an existing production build until shutdown."""
    args = ["start", str(path), "--port", str(port)]
    if allow:
        args.extend(["--allow", ",".join(allow)])
    if serialize:
        args.extend(["--serialize", ",".join(serialize)])
    if workers is not None:
        args.extend(["--workers", str(workers)])
    for flag, value in (
        ("--host", host), ("--origin", origin), ("--tls-cert", tls_cert),
        ("--tls-key", tls_key), ("--auth-file", auth_file), ("--rate-limit", rate_limit),
        ("--burst", burst), ("--timeout-ms", timeout_ms),
    ):
        if value is not None:
            args.extend([flag, str(value)])
    return run(args).returncode


def clean(path: str | os.PathLike[str] = ".") -> int:
    return run(["clean", str(path)]).returncode


def main(argv: Sequence[str] | None = None) -> int:
    """Console entry point (`zvelte` / `python -m zvelte`)."""
    args = list(sys.argv[1:] if argv is None else argv)
    try:
        binary = find_binary()
    except FileNotFoundError as exc:
        print(f"zvelte error: {exc}", file=sys.stderr)
        return 1

    if os.name != "nt":
        try:
            os.execv(str(binary), [str(binary), *args])
        except OSError:
            pass

    proc = subprocess.run([str(binary), *args])
    return proc.returncode


if __name__ == "__main__":
    raise SystemExit(main())
