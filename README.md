# Lanarch Linux

**Lanarch** is an Arch Linux-based operating system distribution featuring a zero-dependency **Rust** userland (`lanarchctl`, `lanarch-install`, `lanarchd`, `lanarch-build`, and `lunar-toolbox`), **4 editions**, **2 kernel flavors**, and **2 GPU profiles** (**16 ISO targets**):

### Matrix (`<edition> × <kernel> × <gpu>`)
- **Editions**:
  - `hyprland` — Wayland tiling compositor (`hyprland`, `waybar`, `wofi`, `kitty`, `sddm`) + **Lunar Toolbox GUI**
  - `gnome` — Modern Wayland desktop (`gnome`, `gdm`, `gnome-console`, `nautilus`) + **Lunar Toolbox GUI**
  - `server` — Minimal headless CLI/SSH server (`multi-user.target`, `openssh`, `tmux`, `nftables`, `ufw`, `docker`) + **Lunar Toolbox TUI**
  - `server-xfce` — Minimalist non-headless server with **XFCE** + LightDM + **Lunar Toolbox GUI & TUI**
- **Kernels** (every edition):
  - `linux` — Standard Arch Linux kernel (`linux`)
  - `zen` — Tuned desktop/server responsiveness (`linux-zen`)
- **GPU Profiles** (every edition × kernel):
  - `amd-intel` — Open-source Mesa + `vulkan-radeon` + `vulkan-intel` + `intel-media-driver`
  - `nvidia` — **NVIDIA Single-GPU & Dual-GPU (Hybrid / Optimus)**: `nvidia-dkms` + `<kernel>-headers`, `nvidia-utils`, `nvidia-prime` (`prime-run`), `switcheroo-control`, `egl-wayland`, `nvidia_drm.modeset=1 nvidia_drm.fbdev=1`, plus `vulkan-radeon` & `vulkan-intel` for hybrid iGPU+dGPU laptops/desktops (and `nvidia-container-toolkit` on Server Headless).

Live GUI editions use `lanarch` / `lanarch` (and `tty2` provides a root recovery shell); Server Headless boots directly to `tty1` root shell with SSH ready.

## Rust Userland & Lunar Toolbox

- **`lanarchctl`** (`info`, `doctor`, `pkg`, `svc`, `net`) — Displays edition, kernel flavor, GPU profile, hardware metrics, and diagnostics.
- **`lanarchd`** — Systemd telemetry daemon writing `/run/lanarch/status.json`.
- **`lanarch-install`** — Guided disk installer (`--edition`, `--kernel`, `--gpu` auto-detected from live ISO).
- **`lanarch-build`** — Workspace compiler, overlay/kernel/GPU merger, and `mkarchiso` orchestrator.
- **`lunar-toolbox` & `lunar-toolbox-gui`** — Garuda Toolbox-inspired maintenance app (GTK3 GUI on Desktop/Server-XFCE; pure-Rust Terminal TUI on Server Headless and any terminal).

## Building & Testing

### 1. Test Rust Workspace (Any OS with Rust installed)

```bash
cargo test --workspace
cargo run -p lanarch-install -- --disk /dev/nvme0n1 --edition hyprland --kernel zen --gpu nvidia --dry-run
cargo run -p lanarch-build -- --edition all --kernel all --gpu all --dry-run
```

### 2. Build Bootable ISO(s) on Arch Linux (from inside `Lanarch/`)

```bash
sudo ./scripts/build-iso.sh all all all                    # All 16 ISOs
sudo ./scripts/build-iso.sh hyprland zen nvidia            # Hyprland + Zen + NVIDIA/Dual-GPU
sudo ./scripts/build-iso.sh gnome linux amd-intel          # GNOME + Linux + AMD/Intel
sudo ./scripts/build-iso.sh server zen nvidia              # Server Headless + Zen + NVIDIA
sudo ./scripts/build-iso.sh server-xfce linux amd-intel    # Server XFCE + Linux + AMD/Intel
```

*(If `cargo` is installed via `rustup`, run with `sudo env "PATH=$PATH" ./scripts/build-iso.sh ...`.)*

### 3. Build via Docker (Windows)

```powershell
.\scripts\build-docker.ps1                                          # All 16 ISOs
.\scripts\build-docker.ps1 -Edition hyprland -Kernel zen -Gpu nvidia
```

### 4. Boot in QEMU

```bash
./scripts/run-qemu.sh out/lanarch-hyprland-zen-nvidia-*.iso
```
