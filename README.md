# Lanarch Linux

**Lanarch** is an Arch Linux-based operating system featuring a zero-dependency **Rust** userland (`lanarchctl`, `lanarchd`, `lanarch-build`, **LunarInstall**, and **Lunar Toolbox**) and **4 compact primary ISO images**:

1. **User (AMD / Intel)** — `lanarch-user-amd-intel-*.iso`
   Lightweight XFCE Live Desktop with AMD/Intel Mesa & Vulkan drivers + **LunarInstall** (lets you install **Hyprland**, **GNOME**, **XFCE**, etc., with `linux` or `linux-zen`, Automatic or Manual partitioning).
2. **User (NVIDIA Single / Dual-GPU)** — `lanarch-user-nvidia-*.iso`
   Lightweight XFCE Live Desktop with `nvidia-dkms`, `nvidia-prime`, `switcheroo-control`, `vulkan-radeon`, `vulkan-intel`, and `nvidia_drm.modeset=1 nvidia_drm.fbdev=1` + **LunarInstall** with full Desktop/Kernel/Automatic-or-Manual selection.
3. **Server (Universal Headless)** — `lanarch-server-*.iso`
   Minimal headless CLI/SSH server (`multi-user.target`, `openssh`, `tmux`, `nftables`, `ufw`, `docker`) + **LunarInstall TUI** (**Automatic** or **Manual** custom `/mnt`/shell mode, `linux`/`zen`, universal `amd-intel`/`nvidia` target choice) + **Lunar Toolbox TUI**.
4. **Server XFCE (Universal GUI)** — `lanarch-server-xfce-*.iso`
   Minimalist XFCE + LightDM server GUI + **LunarInstall** (GUI & TUI with **Automatic** or **Manual** mode, `linux`/`zen`, `amd-intel`/`nvidia`) + **Lunar Toolbox** (GUI & TUI).

Live GUI editions use `lanarch` / `lanarch` (and `tty2` provides a root recovery shell); Server Headless boots directly to `tty1` root shell with SSH ready.

## Lunar Suite (Unified Lunar Theme)

- **`LunarInstall`** (`lunar-install` TUI/CLI & `lunar-install-gui` GTK3 wizard, Calamares/Garuda-style workflow in **Lunar Theme**):
  - **Storage & Snapshots**: **Btrfs** with Garuda-style subvolumes (`@`, `@home`, `@cache`, `@log`, `@tmp`, `compress=zstd`, `noatime`) + `snapper` & `grub-btrfs`, or classic **ext4**; **ZRAM** compressed swap (`zram-generator`), 4 GiB swapfile, or none.
  - **User & Server Modes**: Choose **Automatic** (guided partitioning) or **Manual** (keep custom `/mnt` mounts or open interactive `cfdisk`/`mkfs`/`mount` shell), plus **Default Shell** (`fish`, `zsh`, `bash`), **Keymap**, `[multilib]`, `fstrim.timer`, and `ufw` firewall.
  - **User ISOs**: Choose target Desktop (**Hyprland**, **GNOME**, **XFCE** — all Lunar-themed, or Server), Kernel (`linux` / `linux-zen`), and GPU (`AMD / Intel` / `NVIDIA Single & Dual-GPU`).
  - **Server & Server-XFCE ISOs**: Same **Automatic** vs **Manual** workflow, Btrfs/ZRAM/Shell/Firewall tweaks, Kernel (`linux` / `linux-zen`), and GPU (`AMD / Intel` / `NVIDIA`).
- **`Lunar Toolbox`** (`lunar-toolbox` TUI/CLI & `lunar-toolbox-gui` GTK3 app):
  - Maintenance (*Full System Update*, *Clear Cache*, *Remove Orphans*, *Remove DB Lock*, *Refresh Keyring*, *Vacuum Journal*, *Failed Units*), System & GPU/Dual-GPU Info, Services, Network, and Installer/Telemetry tools.

## Building & Testing

### 1. Test Rust Workspace (Any OS with Rust installed)

```bash
cargo test --workspace
cargo run -p lanarch-install -- --disk /dev/nvme0n1 --edition hyprland --kernel zen --gpu nvidia --dry-run
cargo run -p lanarch-install -- --manual --mount /mnt --uefi --edition server --kernel linux --gpu amd-intel --dry-run
cargo run -p lanarch-build -- --iso all --dry-run
```

### 2. Build the 4 Bootable ISOs on Arch Linux (from inside `Lanarch/`)

```bash
sudo ./scripts/build-iso.sh all                  # Builds all 4 main ISOs
sudo ./scripts/build-iso.sh user-amd-intel       # User AMD/Intel ISO
sudo ./scripts/build-iso.sh user-nvidia          # User NVIDIA (Single/Dual-GPU) ISO
sudo ./scripts/build-iso.sh server               # Server Headless (Universal) ISO
sudo ./scripts/build-iso.sh server-xfce          # Server XFCE (Universal GUI) ISO
```

*(If `cargo` is installed via `rustup`, run with `sudo env "PATH=$PATH" ./scripts/build-iso.sh all`.)*

### 3. Build via Docker (Windows)

```powershell
.\scripts\build-docker.ps1                       # All 4 ISOs
.\scripts\build-docker.ps1 -Iso user-nvidia
.\scripts\build-docker.ps1 -Iso server
```

### 4. Boot in QEMU

```bash
./scripts/run-qemu.sh out/lanarch-user-amd-intel-*.iso
./scripts/run-qemu.sh out/lanarch-server-*.iso
```
