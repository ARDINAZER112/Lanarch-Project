//! Installation configuration, partition naming, and validation logic.

use lanarch_core::info::{DesktopEdition, GpuProfile, KernelFlavor};

/// Boot firmware mode for target installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BootMode {
    Uefi,
    Bios,
}

/// Target installation parameters.
#[derive(Debug, Clone)]
pub struct InstallConfig {
    pub disk: String,
    pub hostname: String,
    pub username: String,
    pub password: Option<String>,
    pub timezone: String,
    pub locale: String,
    pub edition: DesktopEdition,
    pub kernel: KernelFlavor,
    pub gpu: GpuProfile,
    pub boot_mode: BootMode,
    pub mount_root: String,
    pub dry_run: bool,
    pub assume_yes: bool,
}

impl InstallConfig {
    /// Returns the base + selected kernel + GPU/audio/graphics + edition packages installed via `pacstrap`.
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
        pkgs.extend_from_slice(self.edition.packages());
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

    /// Validates non-empty configuration values before running commands.
    pub fn validate(&self) -> Result<(), String> {
        if self.disk.trim().is_empty() {
            return Err("target `--disk` must not be empty (e.g. /dev/sda or /dev/nvme0n1)".into());
        }
        if !self.disk.starts_with("/dev/") {
            return Err(format!(
                "invalid disk path `{}`: expected `/dev/...`",
                self.disk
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
    fn validates_install_config_and_kernel_packages() {
        let valid = InstallConfig {
            disk: "/dev/nvme0n1".into(),
            hostname: "lanarch-pc".into(),
            username: "ardina".into(),
            password: Some("secret".into()),
            timezone: "Asia/Jakarta".into(),
            locale: "en_US.UTF-8".into(),
            edition: DesktopEdition::Hyprland,
            kernel: KernelFlavor::Zen,
            gpu: GpuProfile::Nvidia,
            boot_mode: BootMode::Uefi,
            mount_root: "/mnt".into(),
            dry_run: true,
            assume_yes: false,
        };
        assert!(valid.validate().is_ok());
        let pkgs = valid.pacstrap_packages();
        assert!(pkgs.contains(&"hyprland"));
        assert!(pkgs.contains(&"linux-zen"));
        assert!(pkgs.contains(&"linux-zen-headers"));
        assert!(pkgs.contains(&"nvidia-dkms"));
        assert!(pkgs.contains(&"nvidia-prime"));
        assert!(!pkgs.contains(&"linux"));
        assert_eq!(
            valid.partitions(),
            ("/dev/nvme0n1p1".into(), "/dev/nvme0n1p2".into())
        );

        let mut bad_disk = valid.clone();
        bad_disk.disk = "sda".into();
        assert!(bad_disk.validate().is_err());

        let mut headless = valid;
        headless.edition = DesktopEdition::Server;
        headless.gpu = GpuProfile::AmdIntel;
        let headless_pkgs = headless.pacstrap_packages();
        assert!(headless_pkgs.contains(&"tmux"));
        assert!(headless_pkgs.contains(&"openssh"));
        assert!(!headless_pkgs.contains(&"mesa"));
        assert!(!headless_pkgs.contains(&"pipewire"));
        assert!(!headless_pkgs.contains(&"nvidia-dkms"));
    }
}
