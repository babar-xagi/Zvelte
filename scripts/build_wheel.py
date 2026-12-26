#!/usr/bin/env python3
"""Zero-dependency PEP 427 platform wheel (.whl) builder for Zvelte.

Bundles the pure-Python launcher (`python/zvelte/`) together with a compiled
native Rust `zvelte` binary into a standard pip-installable `.whl` archive
using only Python's standard library (`zipfile`, `hashlib`, `base64`).
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import os
import platform
import re
import stat
import sys
import zipfile
from pathlib import Path

PACKAGE_NAME = "zvelte"
PACKAGE_VERSION = "0.5.0"


def default_platform_tag() -> str:
    sys_name = platform.system().lower()
    machine = platform.machine().lower()
    if sys_name == "linux":
        if machine in ("x86_64", "amd64"):
            return "manylinux_2_17_x86_64"
        if machine in ("aarch64", "arm64"):
            return "manylinux_2_17_aarch64"
        return f"linux_{machine}"
    if sys_name == "darwin":
        if machine in ("arm64", "aarch64"):
            return "macosx_11_0_arm64"
        return "macosx_10_15_x86_64"
    if sys_name == "windows":
        return "win_amd64" if machine in ("x86_64", "amd64") else "win32"
    return "any"


def record_entry(arcname: str, data: bytes) -> str:
    digest = hashlib.sha256(data).digest()
    b64 = base64.urlsafe_b64encode(digest).rstrip(b"=").decode("ascii")
    return f"{arcname},sha256={b64},{len(data)}"


def build_metadata(repo_root: Path, version: str) -> bytes:
    readme_path = repo_root / "README.md"
    readme = readme_path.read_text(encoding="utf-8") if readme_path.is_file() else ""
    # PyPI renders the Markdown outside the repository.
    readme = re.sub(
        r"(!?\[[^\]\n]*\]\()((?![a-zA-Z]+:|#|/)[^()\s]+)\)",
        lambda m: m[1] + "https://github.com/babar-xagi/Zvelte/"
        + ("raw/" if m[1].startswith("!") else "blob/") + f"v{version}/{m[2]})",
        readme,
    )
    headers = [
        "Metadata-Version: 2.1",
        f"Name: {PACKAGE_NAME}",
        f"Version: {version}",
        "Summary: Reactive web apps with a Rust compiler, a built-in HTTP server and optional Python functions.",
        "Home-page: https://github.com/babar-xagi/Zvelte",
        "License: MIT",
        "Requires-Python: >=3.10",
        "Description-Content-Type: text/markdown",
        "",
        readme,
    ]
    return "\n".join(headers).encode("utf-8")


def build_wheel_file(
    repo_root: Path,
    binary_path: Path,
    out_dir: Path,
    platform_tag: str,
    version: str = PACKAGE_VERSION,
) -> Path:
    if not binary_path.is_file():
        raise FileNotFoundError(f"Native binary not found: {binary_path}")

    out_dir.mkdir(parents=True, exist_ok=True)
    wheel_name = f"{PACKAGE_NAME}-{version}-py3-none-{platform_tag}.whl"
    wheel_path = out_dir / wheel_name
    dist_info = f"{PACKAGE_NAME}-{version}.dist-info"
    exe_name = "zvelte.exe" if platform_tag.startswith("win") or binary_path.suffix == ".exe" else "zvelte"

    records: list[str] = []

    with zipfile.ZipFile(wheel_path, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        # 1. Pure-Python package files
        py_pkg = repo_root / "python" / PACKAGE_NAME
        for src_file in sorted(py_pkg.rglob("*.py")):
            rel = src_file.relative_to(repo_root / "python").as_posix()
            data = src_file.read_bytes()
            zi = zipfile.ZipInfo(rel)
            zi.external_attr = (stat.S_IFREG | 0o644) << 16
            zf.writestr(zi, data)
            records.append(record_entry(rel, data))

        # 2. Native compiled Rust binary (`zvelte/bin/zvelte[.exe]`)
        bin_arc = f"{PACKAGE_NAME}/bin/{exe_name}"
        bin_data = binary_path.read_bytes()
        zi_bin = zipfile.ZipInfo(bin_arc)
        zi_bin.external_attr = (stat.S_IFREG | 0o755) << 16
        zf.writestr(zi_bin, bin_data)
        records.append(record_entry(bin_arc, bin_data))

        # 3. PEP 427 dist-info metadata
        meta_bytes = build_metadata(repo_root, version)
        meta_arc = f"{dist_info}/METADATA"
        zf.writestr(meta_arc, meta_bytes)
        records.append(record_entry(meta_arc, meta_bytes))

        wheel_meta = (
            "Wheel-Version: 1.0\n"
            "Generator: zvelte-build-wheel\n"
            "Root-Is-Purelib: false\n"
            f"Tag: py3-none-{platform_tag}\n"
        ).encode("utf-8")
        wheel_arc = f"{dist_info}/WHEEL"
        zf.writestr(wheel_arc, wheel_meta)
        records.append(record_entry(wheel_arc, wheel_meta))

        ep_bytes = b"[console_scripts]\nzvelte = zvelte.cli:main\n"
        ep_arc = f"{dist_info}/entry_points.txt"
        zf.writestr(ep_arc, ep_bytes)
        records.append(record_entry(ep_arc, ep_bytes))

        license_path = repo_root / "LICENSE"
        if license_path.is_file():
            lic_bytes = license_path.read_bytes()
            lic_arc = f"{dist_info}/LICENSE"
            zf.writestr(lic_arc, lic_bytes)
            records.append(record_entry(lic_arc, lic_bytes))

        record_arc = f"{dist_info}/RECORD"
        records.append(f"{record_arc},,")
        zf.writestr(record_arc, ("\n".join(records) + "\n").encode("utf-8"))

    return wheel_path


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Build a PEP 427 Zvelte platform wheel.")
    parser.add_argument("--binary", required=True, help="Path to compiled native zvelte binary")
    parser.add_argument("--out-dir", default="dist/wheels", help="Output directory for .whl")
    parser.add_argument("--platform-tag", default=default_platform_tag(), help="PEP 425 platform tag")
    parser.add_argument("--version", default=PACKAGE_VERSION, help="Package version")
    args = parser.parse_args(argv)

    repo_root = Path(__file__).resolve().parent.parent
    wheel = build_wheel_file(
        repo_root=repo_root,
        binary_path=Path(args.binary).resolve(),
        out_dir=Path(args.out_dir).resolve(),
        platform_tag=args.platform_tag,
        version=args.version,
    )
    print(f"Built wheel: {wheel} ({os.path.getsize(wheel)} bytes)")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
