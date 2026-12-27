#!/usr/bin/env bash
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/.." && pwd)"
cd "$ROOT"

VERSION="$(awk -F'"' '/^version[[:space:]]*=/ {print $2; exit}' Cargo.toml)"
TARGET="${1:-$(rustc -vV | awk '/^host:/ {print $2}')}"
PKG_NAME="chl-v${VERSION}-${TARGET}"
DIST_DIR="${ROOT}/dist"

echo "==> Building Chloroform CLI (chl v${VERSION}) for ${TARGET}..."
cargo build -p vstruc-cli --release --locked --target "${TARGET}"

BIN_SRC="${ROOT}/target/${TARGET}/release/chl"
if [[ "${TARGET}" == *windows* ]]; then
  BIN_SRC="${BIN_SRC}.exe"
fi

rm -rf "${DIST_DIR}/${PKG_NAME}" "${DIST_DIR}/${PKG_NAME}.tar.gz"
mkdir -p "${DIST_DIR}/${PKG_NAME}/docs" "${DIST_DIR}/${PKG_NAME}/examples"

cp "${BIN_SRC}" "${DIST_DIR}/$(basename "${BIN_SRC}")"
cp "${BIN_SRC}" "${DIST_DIR}/${PKG_NAME}/$(basename "${BIN_SRC}")"
chmod +x "${DIST_DIR}/$(basename "${BIN_SRC}")" "${DIST_DIR}/${PKG_NAME}/$(basename "${BIN_SRC}")"

# Re-sign ad-hoc on macOS so downloaded local binaries launch cleanly without Gatekeeper code-signature errors
if [[ "$(uname -s)" == "Darwin" && "${TARGET}" == *apple-darwin* ]]; then
  codesign --force --sign - "${DIST_DIR}/$(basename "${BIN_SRC}")" 2>/dev/null || true
  codesign --force --sign - "${DIST_DIR}/${PKG_NAME}/$(basename "${BIN_SRC}")" 2>/dev/null || true
fi

cp README.md LICENSE "${DIST_DIR}/${PKG_NAME}/"
cp docs/SKILL.md docs/NARRATION_GUIDE.md "${DIST_DIR}/${PKG_NAME}/docs/"
cp examples/chloroform_original_showcase.yaml "${DIST_DIR}/${PKG_NAME}/examples/"

tar -C "${DIST_DIR}" -czf "${DIST_DIR}/${PKG_NAME}.tar.gz" "${PKG_NAME}"
rm -rf "${DIST_DIR}/${PKG_NAME}"

(
  cd "${DIST_DIR}"
  shasum -a 256 "$(basename "${BIN_SRC}")" "${PKG_NAME}.tar.gz" > SHA256SUMS.txt
)

echo ""
echo "==> Packaged ready-to-download CLI artifacts in dist/:"
ls -lh "${DIST_DIR}"
echo ""
cat "${DIST_DIR}/SHA256SUMS.txt"
