#!/usr/bin/env bash
set -euo pipefail

# Build stripped Zvelte release archives, SHA-256 checksums, and PEP 427 Python wheels.
# Usage:
#   ./scripts/build_release_artifacts.sh [TARGET_TRIPLE] [PROFILE] [OUT_DIR]
# Example:
#   ./scripts/build_release_artifacts.sh x86_64-unknown-linux-musl release release-artifacts

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TARGET="${1:-}"
PROFILE="${2:-release}"
OUT_DIR="${3:-${ROOT_DIR}/release-artifacts}"
VERSION="$(sed -n 's/^version = "\([^"]*\)"/\1/p' "${ROOT_DIR}/Cargo.toml" | head -n 1)"

mkdir -p "${OUT_DIR}"

CARGO_ARGS=(build --locked --manifest-path "${ROOT_DIR}/Cargo.toml")
if [[ "${PROFILE}" == "release" ]]; then
  CARGO_ARGS+=(--release)
  BIN_SUBDIR="release"
else
  CARGO_ARGS+=(--profile "${PROFILE}")
  BIN_SUBDIR="${PROFILE}"
fi

if [[ -n "${TARGET}" ]]; then
  CARGO_ARGS+=(--target "${TARGET}")
  BIN_PATH="${ROOT_DIR}/target/${TARGET}/${BIN_SUBDIR}/zvelte"
  LABEL="${TARGET}"
else
  BIN_PATH="${ROOT_DIR}/target/${BIN_SUBDIR}/zvelte"
  LABEL="$(uname -m)-$(uname -s | tr '[:upper:]' '[:lower:]')"
fi

if [[ "${TARGET}" == *"windows"* ]] && [[ -f "${BIN_PATH}.exe" ]]; then
  BIN_PATH="${BIN_PATH}.exe"
fi

echo "==> Building zvelte v${VERSION} (${LABEL}, profile=${PROFILE})..."
cargo "${CARGO_ARGS[@]}"

if [[ "${TARGET}" == *"windows"* ]] && [[ -f "${BIN_PATH}.exe" ]]; then
  BIN_PATH="${BIN_PATH}.exe"
fi

echo "==> Binary built: ${BIN_PATH} ($(wc -c < "${BIN_PATH}") bytes)"

# Map Rust target triple to PEP 425 wheel platform tag
case "${TARGET}" in
  x86_64-unknown-linux-musl)   WHEEL_TAG="musllinux_1_2_x86_64" ;;
  aarch64-unknown-linux-musl)  WHEEL_TAG="musllinux_1_2_aarch64" ;;
  x86_64-unknown-linux-gnu)    WHEEL_TAG="manylinux_2_17_x86_64" ;;
  aarch64-unknown-linux-gnu)   WHEEL_TAG="manylinux_2_17_aarch64" ;;
  x86_64-apple-darwin)         WHEEL_TAG="macosx_10_15_x86_64" ;;
  aarch64-apple-darwin)        WHEEL_TAG="macosx_11_0_arm64" ;;
  x86_64-pc-windows-msvc)      WHEEL_TAG="win_amd64" ;;
  "")                          WHEEL_TAG="" ;;
  *)                           WHEEL_TAG="any" ;;
esac

ARCHIVE_BASE="zvelte-v${VERSION}-${LABEL}"
if [[ "${BIN_PATH}" == *.exe ]]; then
  python3 - "$BIN_PATH" "${OUT_DIR}/${ARCHIVE_BASE}.zip" <<'PYZIP'
import sys, zipfile
with zipfile.ZipFile(sys.argv[2], "w", zipfile.ZIP_DEFLATED) as archive:
    archive.write(sys.argv[1], "zvelte.exe")
PYZIP
else
  tar -C "$(dirname "${BIN_PATH}")" -czf "${OUT_DIR}/${ARCHIVE_BASE}.tar.gz" "$(basename "${BIN_PATH}")"
fi

WHEEL_ARGS=(python3 "${ROOT_DIR}/scripts/build_wheel.py" --binary "${BIN_PATH}" --out-dir "${OUT_DIR}" --version "${VERSION}")
if [[ -n "${WHEEL_TAG}" ]]; then
  WHEEL_ARGS+=(--platform-tag "${WHEEL_TAG}")
fi
"${WHEEL_ARGS[@]}"

(
  cd "${OUT_DIR}"
  if command -v sha256sum >/dev/null 2>&1; then
    sha256sum zvelte-* > SHA256SUMS.txt
  elif command -v shasum >/dev/null 2>&1; then
    shasum -a 256 zvelte-* > SHA256SUMS.txt
  fi
)

echo "==> Artifacts written to ${OUT_DIR}:"
ls -lh "${OUT_DIR}"
