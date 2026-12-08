<div align="center">

# ☾ Lanarch Linux

**Arch Linux foundation, Rust-powered userland, and Lunar Theme.**  
*Fondasi Arch Linux, userland berbasis Rust zero-dependency, dan Tema Lunar.*

[English](#english) · [Bahasa Indonesia](#bahasa-indonesia)

</div>

---

## English

**Lanarch Linux** is an Arch Linux-based distribution featuring a zero-dependency **Rust** userland (`lanarchctl`, `lanarchd`, `lanarch-build`, **LunarInstall**, and **Lunar Toolbox**), a unified **Lunar Theme** across Desktop Editions (Hyprland, GNOME, XFCE), and **4 compact primary ISO images** designed to keep release downloads and storage lean.

### Release Editions (4 Primary ISOs)

| ISO File | Target Use | Live Environment | Key Features |
| :--- | :--- | :--- | :--- |
| `lanarch-user-amd-intel-*.iso` | Desktop & Laptop (AMD / Intel) | XFCE (Lunar Theme) + Mesa/Vulkan | Choose **Hyprland**, **GNOME**, or **XFCE** + `linux`/`linux-zen` in **LunarInstall** |
| `lanarch-user-nvidia-*.iso` | Desktop & Hybrid Laptop (NVIDIA Single & Dual-GPU) | XFCE (Lunar Theme) + `nvidia-dkms` + `nvidia-prime` + `switcheroo-control` | Hybrid Optimus & single-GPU ready (`nvidia_drm.modeset=1 fbdev=1`), choose DE & kernel in **LunarInstall** |
| `lanarch-server-*.iso` | Universal Headless Server | CLI / SSH (`multi-user.target`) | Minimalist server (`openssh`, `tmux`, `nftables`, `ufw`, `docker`), **LunarInstall TUI** (Auto/Manual) & **Lunar Toolbox TUI** |
| `lanarch-server-xfce-*.iso` | Universal Server (GUI Version) | Lightweight XFCE + LightDM | Minimalist server GUI + **LunarInstall** (Auto/Manual) & **Lunar Toolbox** (GUI & TUI) |

### System Requirements

- **Architecture**: `x86_64` (UEFI or BIOS/Legacy)
- **RAM**: Minimum 2 GiB (4 GiB+ recommended for GUI installation)
- **Storage**: 15 GiB+ free disk space (25 GiB+ recommended for Desktop)
- **Network**: Active internet connection during installation (**LunarInstall** installs fresh target packages via `pacstrap` from Arch Linux mirrors)

### Creating a Bootable USB

Verify your download checksum (when published with `.sha256` files):
```bash
sha256sum -c lanarch-*.iso.sha256
```

Flash to a USB drive using **Ventoy**, **Rufus**, **balenaEtcher**, or `dd` on Linux:
```bash
sudo dd bs=4M if=lanarch-user-amd-intel-*.iso of=/dev/sdX status=progress oflag=sync
```

### Live Session Credentials & Quick Start

- **GUI Live ISOs** (`user-amd-intel`, `user-nvidia`, `server-xfce`): log in with user **`lanarch`** / password **`lanarch`** (press `Ctrl+Alt+F2` for a root recovery shell on `tty2`).
- **Server Headless ISO** (`server`): boots directly into a `root` shell on `tty1` with SSH enabled.
- Launch **LunarInstall**:
  - **Desktop / Server-XFCE**: click **LunarInstall** on the Desktop / App Menu, or run `lunar-install --gui` (or `lunar-install` for TUI).
  - **Server Headless**: run `lunar-install`.
- Launch **Lunar Toolbox**:
  - **Desktop / Server-XFCE**: click **Lunar Toolbox** on the Desktop / App Menu, or run `lunar-toolbox --gui`.
  - **Server Headless / Terminal**: run `lunar-toolbox`.

### Lunar Suite Features

#### ☾ LunarInstall (`lunar-install` & `lunar-install-gui`)
Calamares/Garuda-style installation workflow in the **Lunar Theme**:
- **Installation Modes**: **Automatic** (guided partitioning) or **Manual** (keep custom partitions mounted at `/mnt` or drop into an interactive `cfdisk`/`mkfs`/`mount` shell).
- **Filesystems & Snapshots**: **Btrfs** with subvolumes (`@`, `@home`, `@cache`, `@log`, `@tmp`, `compress=zstd,noatime`) + `snapper` & `grub-btrfs`, or classic **ext4**.
- **Swap & Shell**: **ZRAM** (`zram-generator`), 4 GiB **Swapfile**, or **None**; default login shell **`fish`**, **`zsh`**, or **`bash`**.
- **Targets & Tweaks**: Choose **Hyprland**, **GNOME**, **XFCE**, **Server (Headless)**, or **Server XFCE**; **`linux`** or **`linux-zen`** kernel; **`amd-intel`** or **`nvidia`** (with matching kernel headers); `[multilib]`, `fstrim.timer`, `ufw` firewall, and `pacman.conf` (`Color`, `ILoveCandy`, `ParallelDownloads = 5`).

#### ☾ Lunar Toolbox (`lunar-toolbox` & `lunar-toolbox-gui`)
System maintenance & diagnostics utility (GTK3 GUI + pure-Rust TUI):
- **Maintenance**: Full System Update (`pacman -Syu`), Clear Package Cache (`pacman -Sc`), Remove Orphans, Remove Pacman DB Lock, Refresh Arch Keyring, Vacuum Systemd Journals (`7d`), Check Failed Units.
- **Diagnostics & Control**: `lanarchctl info`, `lanarchctl doctor`, GPU & Dual-GPU inspection (`drm` + `prime-run` + `nvidia-smi`), Service & Network management.

### Default Hyprland Shortcuts (Lunar Theme)

| Shortcut | Action |
| :--- | :--- |
| `Super + Return` | Open **Kitty** terminal |
| `Super + D` | Open **Wofi** app launcher |
| `Super + T` | Open **Lunar Toolbox** GUI |
| `Super + E` | Open **Thunar** file manager |
| `Super + Q` | Close active window |
| `Super + V` / `Super + F` | Toggle floating / Fullscreen |
| `Super + 1..5` | Switch workspace 1–5 |

### Building from Source

#### Prerequisites (Arch Linux Host)
```bash
sudo pacman -S --needed archiso rust git squashfs-tools libisoburn dosfstools mtools syslinux edk2-ovmf
```

#### Build ISOs (from inside `Lanarch/`)
```bash
sudo ./scripts/build-iso.sh all                  # Build all 4 main ISOs
sudo ./scripts/build-iso.sh user-amd-intel       # User AMD/Intel ISO
sudo ./scripts/build-iso.sh user-nvidia          # User NVIDIA (Single/Dual-GPU) ISO
sudo ./scripts/build-iso.sh server               # Server Headless (Universal) ISO
sudo ./scripts/build-iso.sh server-xfce          # Server XFCE (Universal GUI) ISO
```
*(If `cargo` is managed via `rustup`, run with `sudo env "PATH=$PATH" ./scripts/build-iso.sh all`.)*

#### Build via Docker (Windows PowerShell)
```powershell
.\scripts\build-docker.ps1                       # All 4 ISOs
.\scripts\build-docker.ps1 -Iso user-nvidia
.\scripts\build-docker.ps1 -Iso server
```

#### Test Rust Workspace & QEMU
```bash
cargo test --workspace
cargo run -p lanarch-install -- --disk /dev/nvme0n1 --edition hyprland --kernel zen --gpu nvidia --dry-run
./scripts/run-qemu.sh out/lanarch-user-amd-intel-*.iso
```

### Architecture & License

```text
Lanarch/
├── Cargo.toml                  # Rust workspace (edition 2021, zero external crates)
├── Dockerfile                  # Arch Linux + archiso ISO builder container
├── archiso/                    # Shared base profile, bootloaders, Lunar Night wallpaper
├── editions/                   # Overlays: user, hyprland, gnome, server, server-xfce
├── crates/
│   ├── lanarch-core/           # /proc, /etc/os-release, edition/kernel/GPU/ISO parsers
│   ├── lanarch-ctl/            # `lanarchctl` CLI (info, doctor, pkg, svc, net)
│   ├── lanarch-init/           # `lanarchd` systemd telemetry daemon
│   ├── lanarch-install/        # `lunar-install` & `lunar-install-gui` (LunarInstall)
│   ├── lanarch-build/          # ISO profile merger & mkarchiso orchestrator
│   └── lunar-toolbox/          # `lunar-toolbox` & `lunar-toolbox-gui` (Lunar Toolbox)
└── scripts/                    # build-iso.sh, build-docker.ps1, run-qemu.sh
```

Licensed under either of [Apache License, Version 2.0](LICENSE-APACHE) or [MIT License](LICENSE-MIT) at your option. Built on top of Arch Linux (`archiso`).

if you want to download the ISO, go to https://github.com/ARDINAZER112/Lanarch-Project/releases

---

## Bahasa Indonesia

**Lanarch Linux** adalah sistem operasi berbasis Arch Linux dengan **userland Rust zero-dependency** (`lanarchctl`, `lanarchd`, `lanarch-build`, **LunarInstall**, dan **Lunar Toolbox**), **Tema Lunar** yang seragam di seluruh Desktop Edition (Hyprland, GNOME, XFCE), serta **4 file ISO utama** agar ukuran release dan penyimpanan tetap hemat.

### Edisi Release (4 ISO Utama)

| File ISO | Peruntukan | Lingkungan Live | Fitur Utama |
| :--- | :--- | :--- | :--- |
| `lanarch-user-amd-intel-*.iso` | Desktop & Laptop (AMD / Intel) | XFCE (Tema Lunar) + Mesa/Vulkan | Pilih **Hyprland**, **GNOME**, atau **XFCE** + kernel `linux`/`linux-zen` di **LunarInstall** |
| `lanarch-user-nvidia-*.iso` | Desktop & Laptop Hybrid (NVIDIA Single & Dual-GPU) | XFCE (Tema Lunar) + `nvidia-dkms` + `nvidia-prime` + `switcheroo-control` | Siap untuk Dual-GPU Optimus & single-GPU (`nvidia_drm.modeset=1 fbdev=1`), pilih DE & kernel di **LunarInstall** |
| `lanarch-server-*.iso` | Server Headless Universal | CLI / SSH (`multi-user.target`) | Server minimalis (`openssh`, `tmux`, `nftables`, `ufw`, `docker`), **LunarInstall TUI** (Otomatis/Manual) & **Lunar Toolbox TUI** |
| `lanarch-server-xfce-*.iso` | Server GUI Universal | XFCE Ringan + LightDM | Server GUI minimalis + **LunarInstall** (Otomatis/Manual) & **Lunar Toolbox** (GUI & TUI) |

### Kebutuhan Sistem Minimum

- **Arsitektur**: `x86_64` (UEFI atau BIOS/Legacy)
- **RAM**: Minimal 2 GiB (disarankan 4 GiB+ untuk instalasi GUI)
- **Penyimpanan**: Minimal 15 GiB ruang kosong (disarankan 25 GiB+ untuk Desktop)
- **Jaringan**: Koneksi internet aktif saat instalasi (**LunarInstall** mengunduh paket sistem target terbaru melalui `pacstrap` dari mirror Arch Linux)

### Membuat Bootable USB

Verifikasi checksum file ISO (jika disertai file `.sha256`):
```bash
sha256sum -c lanarch-*.iso.sha256
```

Flash ke flashdisk menggunakan **Ventoy**, **Rufus**, **balenaEtcher**, atau `dd` di Linux:
```bash
sudo dd bs=4M if=lanarch-user-amd-intel-*.iso of=/dev/sdX status=progress oflag=sync
```

### Login Live ISO & Penggunaan Awal

- **ISO GUI** (`user-amd-intel`, `user-nvidia`, `server-xfce`): login dengan user **`lanarch`** / password **`lanarch`** (tekan `Ctrl+Alt+F2` untuk shell root darurat di `tty2`).
- **ISO Server Headless** (`server`): langsung masuk ke shell `root` di `tty1` dengan SSH aktif.
- Menjalankan **LunarInstall**:
  - **Desktop / Server-XFCE**: klik ikon **LunarInstall** di Desktop / Menu Aplikasi, atau jalankan `lunar-install --gui` (`lunar-install` untuk mode TUI).
  - **Server Headless**: jalankan `lunar-install`.
- Menjalankan **Lunar Toolbox**:
  - **Desktop / Server-XFCE**: klik ikon **Lunar Toolbox** di Desktop / Menu Aplikasi, atau jalankan `lunar-toolbox --gui`.
  - **Server Headless / Terminal**: jalankan `lunar-toolbox`.

### Fitur Lunar Suite

#### ☾ LunarInstall (`lunar-install` & `lunar-install-gui`)
Alur instalasi bergaya Calamares/Garuda dengan **Tema Lunar**:
- **Mode Instalasi**: **Automatic** (partisi & format otomatis) atau **Manual** (gunakan partisi kustom yang sudah di-mount ke `/mnt`, atau buka shell interaktif `cfdisk`/`mkfs`/`mount`).
- **Filesystem & Snapshot**: **Btrfs** dengan subvolume (`@`, `@home`, `@cache`, `@log`, `@tmp`, `compress=zstd,noatime`) + `snapper` & `grub-btrfs`, atau **ext4** klasik.
- **Swap & Shell**: **ZRAM** (`zram-generator`), **Swapfile** 4 GiB, atau **None**; pilihan shell login **`fish`**, **`zsh`**, atau **`bash`**.
- **Target & Tweak**: Pilih **Hyprland**, **GNOME**, **XFCE**, **Server (Headless)**, atau **Server XFCE**; kernel **`linux`** atau **`linux-zen`**; profil GPU **`amd-intel`** atau **`nvidia`** (beserta kernel headers yang sesuai); `[multilib]`, `fstrim.timer`, firewall `ufw`, serta `pacman.conf` (`Color`, `ILoveCandy`, `ParallelDownloads = 5`).

#### ☾ Lunar Toolbox (`lunar-toolbox` & `lunar-toolbox-gui`)
Aplikasi maintenance & diagnosa sistem (GUI GTK3 + TUI Rust):
- **Maintenance**: Full System Update (`pacman -Syu`), Clear Cache (`pacman -Sc`), Hapus Orphan Packages, Hapus Pacman DB Lock, Refresh Keyring Arch, Bersihkan Journal Systemd (`7d`), Cek Service Gagal.
- **Diagnosa & Kontrol**: `lanarchctl info`, `lanarchctl doctor`, cek GPU & Dual-GPU (`drm` + `prime-run` + `nvidia-smi`), manajemen service systemd dan jaringan.

### Shortcut Bawaan Hyprland (Tema Lunar)

| Shortcut | Fungsi |
| :--- | :--- |
| `Super + Return` | Buka terminal **Kitty** |
| `Super + D` | Buka launcher aplikasi **Wofi** |
| `Super + T` | Buka **Lunar Toolbox** GUI |
| `Super + E` | Buka file manager **Thunar** |
| `Super + Q` | Tutup jendela aktif |
| `Super + V` / `Super + F` | Mode floating / Fullscreen |
| `Super + 1..5` | Pindah ke workspace 1–5 |

### Build dari Source

#### Dependency Host (Arch Linux)
```bash
sudo pacman -S --needed archiso rust git squashfs-tools libisoburn dosfstools mtools syslinux edk2-ovmf
```

#### Build ISO (dari dalam folder `Lanarch/`)
```bash
sudo ./scripts/build-iso.sh all                  # Build semua 4 ISO utama
sudo ./scripts/build-iso.sh user-amd-intel       # ISO User AMD/Intel
sudo ./scripts/build-iso.sh user-nvidia          # ISO User NVIDIA (Single/Dual-GPU)
sudo ./scripts/build-iso.sh server               # ISO Server Headless (Universal)
sudo ./scripts/build-iso.sh server-xfce          # ISO Server XFCE (Universal GUI)
```
*(Jika `cargo` terpasang via `rustup`, jalankan dengan `sudo env "PATH=$PATH" ./scripts/build-iso.sh all`.)*

#### Build via Docker (Windows PowerShell)
```powershell
.\scripts\build-docker.ps1                       # Semua 4 ISO
.\scripts\build-docker.ps1 -Iso user-nvidia
.\scripts\build-docker.ps1 -Iso server
```

#### Test Rust Workspace & QEMU
```bash
cargo test --workspace
cargo run -p lanarch-install -- --disk /dev/nvme0n1 --edition hyprland --kernel zen --gpu nvidia --dry-run
./scripts/run-qemu.sh out/lanarch-user-amd-intel-*.iso
```

### Lisensi

Dirilis di bawah lisensi ganda [Apache License, Version 2.0](LICENSE-APACHE) atau [MIT License](LICENSE-MIT) sesuai pilihan Anda. Dibangun di atas fondasi Arch Linux (`archiso`).

kalau mau download ISOnya https://github.com/ARDINAZER112/Lanarch-Project/releases
