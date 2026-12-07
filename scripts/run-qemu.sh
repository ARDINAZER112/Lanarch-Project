#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
OUT_DIR="${OUT_DIR:-$ROOT_DIR/out}"

ISO_PATH="${1:-}"
if [[ -z "$ISO_PATH" ]]; then
    ISO_PATH="$(find "$OUT_DIR" -maxdepth 1 -name 'lanarch-*.iso' | head -n 1 || true)"
fi

if [[ -z "$ISO_PATH" || ! -f "$ISO_PATH" ]]; then
    echo "Error: No Lanarch ISO found in $OUT_DIR. Build it first or pass ISO path as \$1." >&2
    exit 1
fi

if ! command -v qemu-system-x86_64 >/dev/null 2>&1; then
    echo "Error: qemu-system-x86_64 is not installed." >&2
    exit 1
fi

OVMF_CODE="/usr/share/edk2/x64/OVMF_CODE.4m.fd"
QEMU_ARGS=(
    -m 2048
    -smp 2
    -enable-kvm
    -cdrom "$ISO_PATH"
    -boot d
    -vga virtio
)

if [[ -f "$OVMF_CODE" ]]; then
    QEMU_ARGS+=(-drive "if=pflash,format=raw,readonly=on,file=$OVMF_CODE")
fi

echo "==> Booting $ISO_PATH in QEMU"
exec qemu-system-x86_64 "${QEMU_ARGS[@]}"
