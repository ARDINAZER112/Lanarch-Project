//! Installation configuration, filesystem/swap/shell choices, and validation logic for LunarInstall.

use lanarch_core::info::{DesktopEdition, GpuProfile, KernelFlavor};

/// Partitioning and installation workflow mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallMode {
    Automatic,
    Manual,
}

impl InstallMode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Automatic => "Automatic (Guided Garuda-style Layout)",
            Self::Manual => "Manual (Pre-mounted /mnt or Custom Shell)",
        }
    }
}

/// Root filesystem type for Automatic mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilesystemType {
    Btrfs,
    Ext4,
}

impl FilesystemType {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "btrfs" => Some(Self::Btrfs),
            "ext4" => Some(Self::Ext4),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Btrfs => "btrfs",
            Self::Ext4 => "ext4",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Btrfs => "Btrfs (@, @home, @cache, @log, @tmp + zstd + Snapper)",
            Self::Ext4 => "ext4 (Classic Single Root)",
        }
    }
}

/// Swap strategy for the installed system.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SwapMode {
    Zram,
    Swapfile,
    None,
}

impl SwapMode {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "zram" => Some(Self::Zram),
            "swapfile" | "file" => Some(Self::Swapfile),
            "none" | "off" => Some(Self::None),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Zram => "zram",
            Self::Swapfile => "swapfile",
            Self::None => "none",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Zram => "ZRAM (Compressed RAM Swap — Garuda Default)",
            Self::Swapfile => "Swapfile (4 GiB /swapfile)",
            Self::None => "None (No Swap)",
        }
    }
}

/// Default login shell for the created user.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShellChoice {
    Fish,
    Zsh,
    Bash,
}

impl ShellChoice {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "fish" => Some(Self::Fish),
            "zsh" => Some(Self::Zsh),
            "bash" => Some(Self::Bash),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Fish => "fish",
            Self::Zsh => "zsh",
            Self::Bash => "bash",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fish => "fish (Friendly Interactive — Garuda Style)",
            Self::Zsh => "zsh (Z Shell)",
            Self::Bash => "bash (Standard Bourne Again Shell)",
        }
    }

    pub fn bin_path(self) -> &'static str {
        match self {
            Self::Fish => "/usr/bin/fish",
            Self::Zsh => "/usr/bin/zsh",
            Self::Bash => "/bin/bash",
        }
    }

    pub fn package_name(self) -> Option<&'static str> {
        match self {
            Self::Fish => Some("fish"),
            Self::Zsh => Some("zsh"),
            Self::Bash => None,
        }
    }
}

/// Boot firmware mode for target installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootMode {
    Uefi,
    Bios,
}

/// Target installation parameters.
#[derive(Debug, Clone)]
pub struct InstallConfig {
    pub mode: InstallMode,
    pub filesystem: FilesystemType,
    pub swap: SwapMode,
    pub shell: ShellChoice,
    pub disk: String,
    pub hostname: String,
    pub username: String,
    pub password: Option<String>,
    pub timezone: String,
    pub locale: String,
    pub keymap: String,
    pub edition: DesktopEdition,
    pub kernel: KernelFlavor,
    pub gpu: GpuProfile,
    pub boot_mode: BootMode,
    pub mount_root: String,
    pub enable_multilib: bool,
    pub enable_fstrim: bool,
    pub enable_firewall: bool,
    pub dry_run: bool,
    pub assume_yes: bool,
}

impl InstallConfig {
    /// Returns the base + kernel + filesystem/swap/shell + GPU + edition packages installed via `pacstrap`.
    pub fn pacstrap_packages(&self) -> Vec<&'static str> {
        let mut pkgs = vec![
            "base",
            self.kernel.package_name(),
            "linux-firmware",
            "amd-ucode",
            "intel-ucode",
            "networkmanager",
            "openssh",
            "sudo",
            "vim",
            "git",
            "grub",
            "efibootmgr",
        ];
        if self.gpu == GpuProfile::Nvidia {
            pkgs.push(self.kernel.headers_package_name());
        }
        if self.filesystem == FilesystemType::Btrfs {
            pkgs.extend_from_slice(&["btrfs-progs", "snapper", "grub-btrfs", "inotify-tools"]);
        }
        if self.swap == SwapMode::Zram {
            pkgs.push("zram-generator");
        }
        if let Some(shell_pkg) = self.shell.package_name() {
            pkgs.push(shell_pkg);
        }
        if self.enable_firewall {
            pkgs.push("ufw");
        }
        if !self.edition.is_headless() {
            pkgs.extend_from_slice(&[
                "mesa",
                "pipewire",
                "pipewire-alsa",
                "pipewire-pulse",
                "wireplumber",
                "noto-fonts",
                "ttf-dejavu",
                "xdg-user-dirs",
            ]);
        } else {
            pkgs.push("nano");
        }
        for ed_pkg in self.edition.packages() {
            if !pkgs.contains(ed_pkg) {
                pkgs.push(ed_pkg);
            }
        }
        for gpu_pkg in self.gpu.packages(self.edition.is_headless()) {
            if !pkgs.contains(&gpu_pkg) {
                pkgs.push(gpu_pkg);
            }
        }
        pkgs
    }

    /// Computes partition device paths `(boot_or_efi_part, root_part)` for the target disk.
    pub fn partitions(&self) -> (String, String) {
        (
            partition_path(&self.disk, 1),
            partition_path(&self.disk, 2),
        )
    }

    /// Validates configuration values before running commands.
    pub fn validate(&self) -> Result<(), String> {
        let needs_disk = self.mode == InstallMode::Automatic || self.boot_mode == BootMode::Bios;
        if needs_disk {
            if self.disk.trim().is_empty() {
                return Err(if self.mode == InstallMode::Manual {
                    "BIOS GRUB installation in `--manual` mode requires `--disk /dev/sdX` (or pass `--uefi`)".into()
                } else {
                    "target `--disk` must not be empty (e.g. /dev/sda or /dev/nvme0n1)".into()
                });
            }
            if !self.disk.starts_with("/dev/") {
                return Err(format!(
                    "invalid disk path `{}`: expected `/dev/...`",
                    self.disk
                ));
            }
        } else if !self.disk.trim().is_empty() && !self.disk.starts_with("/dev/") {
            return Err(format!(
                "invalid disk path `{}`: expected `/dev/...`",
                self.disk
            ));
        }

        if self.mount_root.trim().is_empty() || !self.mount_root.starts_with('/') {
            return Err(format!(
                "invalid mount root `{}`: expected an absolute path like `/mnt`",
                self.mount_root
            ));
        }

        if self.hostname.trim().is_empty()
            || !self
                .hostname
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        {
            return Err(format!("invalid hostname `{}`", self.hostname));
        }
        if self.username.trim().is_empty()
            || !self
                .username
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
        {
            return Err(format!(
                "invalid username `{}`: use lowercase letters, digits, `_`, or `-`",
                self.username
            ));
        }
        if self.keymap.trim().is_empty() || self.keymap.contains(char::is_whitespace) {
            return Err(format!("invalid keymap `{}`", self.keymap));
        }
        if let Some(ref pw) = self.password {
            if pw.is_empty() || pw.contains('\n') || pw.contains('\r') {
                return Err("password must not be empty or contain newlines".into());
            }
        }
        Ok(())
    }
}

/// Formats Linux partition device names correctly for SATA (`sda1`) and NVMe/MMC (`nvme0n1p1`).
pub fn partition_path(disk: &str, index: u8) -> String {
    let needs_p = disk
        .rsplit('/')
        .next()
        .and_then(|name| name.chars().last())
        .map(|ch| ch.is_ascii_digit())
        .unwrap_or(false);

    if needs_p {
        format!("{disk}p{index}")
    } else {
        format!("{disk}{index}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_partition_paths_for_sata_and_nvme() {
        assert_eq!(partition_path("/dev/sda", 1), "/dev/sda1");
        assert_eq!(partition_path("/dev/vda", 2), "/dev/vda2");
        assert_eq!(partition_path("/dev/nvme0n1", 1), "/dev/nvme0n1p1");
        assert_eq!(partition_path("/dev/mmcblk0", 2), "/dev/mmcblk0p2");
    }

    #[test]
    fn validates_garuda_style_btrfs_zram_and_manual_mode() {
        let valid = InstallConfig {
            mode: InstallMode::Automatic,
            filesystem: FilesystemType::Btrfs,
            swap: SwapMode::Zram,
            shell: ShellChoice::Fish,
            disk: "/dev/nvme0n1".into(),
            hostname: "lanarch-pc".into(),
            username: "ardina".into(),
            password: Some("secret".into()),
            timezone: "Asia/Jakarta".into(),
            locale: "en_US.UTF-8".into(),
            keymap: "us".into(),
            edition: DesktopEdition::Hyprland,
            kernel: KernelFlavor::Zen,
            gpu: GpuProfile::Nvidia,
            boot_mode: BootMode::Uefi,
            mount_root: "/mnt".into(),
            enable_multilib: true,
            enable_fstrim: true,
            enable_firewall: true,
            dry_run: true,
            assume_yes: false,
        };
        assert!(valid.validate().is_ok());
        let pkgs = valid.pacstrap_packages();
        assert!(pkgs.contains(&"btrfs-progs"));
        assert!(pkgs.contains(&"snapper"));
        assert!(pkgs.contains(&"grub-btrfs"));
        assert!(pkgs.contains(&"zram-generator"));
        assert!(pkgs.contains(&"fish"));
        assert!(pkgs.contains(&"ufw"));
        assert!(pkgs.contains(&"nvidia-dkms"));

        let mut manual_uefi = valid.clone();
        manual_uefi.mode = InstallMode::Manual;
        manual_uefi.disk = String::new();
        assert!(manual_uefi.validate().is_ok());

        let mut manual_bios = manual_uefi;
        manual_bios.boot_mode = BootMode::Bios;
        assert!(manual_bios.validate().is_err());
    }
}
