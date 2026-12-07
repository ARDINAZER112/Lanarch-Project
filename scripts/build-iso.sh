#!/usr/bin/env bash
set -euo pipefail

ISO_TARGET="${1:-all}"
LIVE_KERNEL="${2:-linux}"
ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WORK_DIR="${WORK_DIR:-$ROOT_DIR/work}"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/out}"

if [[ "$(id -u)" -ne 0 ]]; then
    echo "Error: mkarchiso requires root privileges. Re-run with sudo." >&2
    exit 1
fi

for cmd in cargo mkarchiso; do
    if ! command -v "$cmd" >/dev/null 2>&1; then
        echo "Error: required command '$cmd' is not installed." >&2
        exit 1
    fi
done

cd "$ROOT_DIR"

echo "==> Running Rust unit tests"
cargo test --workspace

echo "==> Building Lanarch ISO(s) for target: $ISO_TARGET (live kernel: $LIVE_KERNEL)"
rm -rf "$WORK_DIR"
mkdir -p "$OUT_DIR"
cargo run --release -p lanarch-build -- \
    --iso "$ISO_TARGET" \
    --kernel "$LIVE_KERNEL" \
    --root "$ROOT_DIR" \
    --work "$WORK_DIR" \
    --out "$OUT_DIR"

echo "==> Build complete! Output ISO(s) in: $OUT_DIR"
ls -lh "$OUT_DIR"/*.iso
