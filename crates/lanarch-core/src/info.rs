//! System and OS metadata inspection by reading Linux `/etc` and `/proc` files.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Supported Lanarch target system editions (Desktop & Server).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DesktopEdition {
    Hyprland,
    Gnome,
    Xfce,
    Server,
    ServerXfce,
}

/// Supported main Lanarch Live ISO distributions (4 compact builds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsoFlavor {
    UserAmdIntel,
    UserNvidia,
    Server,
    ServerXfce,
}

impl IsoFlavor {
    /// All 4 primary ISO builds in display order.
    pub const ALL: [IsoFlavor; 4] = [
        IsoFlavor::UserAmdIntel,
        IsoFlavor::UserNvidia,
        IsoFlavor::Server,
        IsoFlavor::ServerXfce,
    ];

    /// Parses an ISO flavor identifier (case-insensitive).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "user-amd-intel" | "user-amd" | "user-intel" => Some(Self::UserAmdIntel),
            "user-nvidia" | "user-nv" => Some(Self::UserNvidia),
            "server" | "server-headless" | "headless" => Some(Self::Server),
            "server-xfce" | "server-gui" => Some(Self::ServerXfce),
            _ => None,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::UserAmdIntel => "user-amd-intel",
            Self::UserNvidia => "user-nvidia",
            Self::Server => "server",
            Self::ServerXfce => "server-xfce",
        }
    }

    pub fn label_code(self) -> &'static str {
        match self {
            Self::UserAmdIntel => "USR_AMD",
            Self::UserNvidia => "USR_NVD",
            Self::Server => "SERVER",
            Self::ServerXfce => "SRVX",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Self::UserAmdIntel => "User (AMD / Intel)",
            Self::UserNvidia => "User (NVIDIA Single / Dual-GPU)",
            Self::Server => "Server (Universal Headless)",
            Self::ServerXfce => "Server XFCE (Universal GUI)",
        }
    }

    pub fn edition_dir_name(self) -> &'static str {
        match self {
            Self::UserAmdIntel | Self::UserNvidia => "user",
            Self::Server => "server",
            Self::ServerXfce => "server-xfce",
        }
    }

    pub fn gpu_profile(self) -> GpuProfile {
        match self {
            Self::UserNvidia => GpuProfile::Nvidia,
            Self::UserAmdIntel | Self::Server | Self::ServerXfce => GpuProfile::AmdIntel,
        }
    }

    pub fn is_headless(self) -> bool {
        matches!(self, Self::Server)
    }

    pub fn display_manager_service(self) -> Option<&'static str> {
        if self.is_headless() {
            None
        } else {
            Some("lightdm.service")
        }
    }

    pub fn default_target(self) -> &'static str {
        if self.is_headless() {
            "multi-user.target"
        } else {
            "graphical.target"
        }
    }

    pub fn default_install_edition(self) -> DesktopEdition {
        match self {
            Self::UserAmdIntel | Self::UserNvidia => DesktopEdition::Hyprland,
            Self::Server => DesktopEdition::Server,
            Self::ServerXfce => DesktopEdition::ServerXfce,
        }
    }
}

/// Supported Lanarch Linux kernel flavors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelFlavor {
    Linux,
    Zen,
}

/// Supported Lanarch GPU driver profiles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GpuProfile {
    AmdIntel,
    Nvidia,
}

impl GpuProfile {
    /// All supported GPU profiles in display order.
    pub const ALL: [GpuProfile; 2] = [GpuProfile::AmdIntel, GpuProfile::Nvidia];

    /// Parses a GPU profile name (case-insensitive).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "amd-intel" | "amd" | "intel" | "open" | "mesa" => Some(Self::AmdIntel),
            "nvidia" | "nv" | "hybrid" | "dual-gpu" | "optimus" => Some(Self::Nvidia),
            _ => None,
        }
    }

    /// Lowercase identifier used in CLI flags, metadata files, and ISO filenames.
    pub fn id(self) -> &'static str {
        match self {
            Self::AmdIntel => "amd-intel",
            Self::Nvidia => "nvidia",
        }
    }

    /// Compact uppercase code safe for 32-char ISO9660 volume labels.
    pub fn label_code(self) -> &'static str {
        match self {
            Self::AmdIntel => "AMD",
            Self::Nvidia => "NVD",
        }
    }

    /// Human-readable GPU profile label.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::AmdIntel => "AMD / Intel",
            Self::Nvidia => "NVIDIA (Single / Dual-GPU)",
        }
    }

    /// Arch Linux GPU packages for this profile (headless vs graphical).
    pub fn packages(self, headless: bool) -> &'static [&'static str] {
        match (self, headless) {
            (Self::AmdIntel, true) => &[],
            (Self::AmdIntel, false) => &["vulkan-radeon", "vulkan-intel", "intel-media-driver"],
            (Self::Nvidia, true) => &[
                "nvidia-dkms",
                "nvidia-utils",
                "nvidia-container-toolkit",
            ],
            (Self::Nvidia, false) => &[
                "nvidia-dkms",
                "nvidia-utils",
                "nvidia-settings",
                "nvidia-prime",
                "egl-wayland",
                "switcheroo-control",
                "vulkan-radeon",
                "vulkan-intel",
                "intel-media-driver",
            ],
        }
    }
}

impl KernelFlavor {
    /// All supported kernel flavors in display order.
    pub const ALL: [KernelFlavor; 2] = [KernelFlavor::Linux, KernelFlavor::Zen];

    /// Parses a kernel flavor name (case-insensitive).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "linux" | "default" => Some(Self::Linux),
            "zen" | "linux-zen" => Some(Self::Zen),
            _ => None,
        }
    }

    /// Lowercase identifier used in CLI flags, metadata files, and ISO filenames.
    pub fn id(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Zen => "zen",
        }
    }

    /// Compact uppercase code safe for 32-char ISO9660 volume labels.
    pub fn label_code(self) -> &'static str {
        match self {
            Self::Linux => "LNX",
            Self::Zen => "ZEN",
        }
    }

    /// Arch Linux pacman package name for this kernel.
    pub fn package_name(self) -> &'static str {
        match self {
            Self::Linux => "linux",
            Self::Zen => "linux-zen",
        }
    }

    /// Arch Linux pacman kernel headers package name (required for DKMS drivers).
    pub fn headers_package_name(self) -> &'static str {
        match self {
            Self::Linux => "linux-headers",
            Self::Zen => "linux-zen-headers",
        }
    }

    /// Human-readable kernel label.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Linux => "Linux (Default)",
            Self::Zen => "Zen (linux-zen)",
        }
    }

    /// Kernel image filename under `/boot` and archiso boot directory.
    pub fn vmlinuz_name(self) -> &'static str {
        match self {
            Self::Linux => "vmlinuz-linux",
            Self::Zen => "vmlinuz-linux-zen",
        }
    }

    /// Initramfs image filename under `/boot` and archiso boot directory.
    pub fn initramfs_name(self) -> &'static str {
        match self {
            Self::Linux => "initramfs-linux.img",
            Self::Zen => "initramfs-linux-zen.img",
        }
    }

    /// mkinitcpio preset filename under `/etc/mkinitcpio.d/`.
    pub fn mkinitcpio_preset_name(self) -> &'static str {
        match self {
            Self::Linux => "linux.preset",
            Self::Zen => "linux-zen.preset",
        }
    }
}

impl DesktopEdition {
    /// All supported target editions in display order.
    pub const ALL: [DesktopEdition; 5] = [
        DesktopEdition::Hyprland,
        DesktopEdition::Gnome,
        DesktopEdition::Xfce,
        DesktopEdition::Server,
        DesktopEdition::ServerXfce,
    ];

    /// Parses an edition name (case-insensitive).
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "hyprland" => Some(Self::Hyprland),
            "gnome" => Some(Self::Gnome),
            "xfce" | "xfce4" => Some(Self::Xfce),
            "server" | "server-headless" | "headless" => Some(Self::Server),
            "server-xfce" | "server-gui" => Some(Self::ServerXfce),
            _ => None,
        }
    }

    /// Lowercase identifier used in directories, CLI flags, and metadata.
    pub fn id(self) -> &'static str {
        match self {
            Self::Hyprland => "hyprland",
            Self::Gnome => "gnome",
            Self::Xfce => "xfce",
            Self::Server => "server",
            Self::ServerXfce => "server-xfce",
        }
    }

    /// Short uppercase identifier safe for 32-char ISO9660 volume labels.
    pub fn label_code(self) -> &'static str {
        match self {
            Self::Hyprland => "HYPR",
            Self::Gnome => "GNOME",
            Self::Xfce => "XFCE",
            Self::Server => "SRV",
            Self::ServerXfce => "SRVX",
        }
    }

    /// Human-readable edition title.
    pub fn display_name(self) -> &'static str {
        match self {
            Self::Hyprland => "Hyprland",
            Self::Gnome => "GNOME",
            Self::Xfce => "XFCE",
            Self::Server => "Server (Headless)",
            Self::ServerXfce => "Server XFCE",
        }
    }

    /// Whether this edition runs headless without a graphical display server.
    pub fn is_headless(self) -> bool {
        matches!(self, Self::Server)
    }

    /// Default systemd boot target for this edition.
    pub fn default_target(self) -> &'static str {
        if self.is_headless() {
            "multi-user.target"
        } else {
            "graphical.target"
        }
    }

    /// Primary systemd display manager unit for this edition, if graphical.
    pub fn display_manager_service(self) -> Option<&'static str> {
        match self {
            Self::Hyprland => Some("sddm.service"),
            Self::Gnome => Some("gdm.service"),
            Self::Xfce | Self::ServerXfce => Some("lightdm.service"),
            Self::Server => None,
        }
    }

    /// Edition-specific Arch packages.
    pub fn packages(self) -> &'static [&'static str] {
        match self {
            Self::Hyprland => &[
                "hyprland",
                "xdg-desktop-portal-hyprland",
                "waybar",
                "wofi",
                "kitty",
                "mako",
                "swaybg",
                "grim",
                "slurp",
                "wl-clipboard",
                "polkit-kde-agent",
                "qt5-wayland",
                "qt6-wayland",
                "sddm",
                "thunar",
                "network-manager-applet",
                "python",
                "python-gobject",
                "gtk3",
                "polkit",
            ],
            Self::Gnome => &[
                "gnome",
                "gdm",
                "gnome-console",
                "gnome-tweaks",
                "nautilus",
                "xdg-desktop-portal-gnome",
                "gvfs",
                "python",
                "python-gobject",
                "gtk3",
                "polkit",
            ],
            Self::Xfce => &[
                "xorg-server",
                "xfwm4",
                "xfce4-panel",
                "xfce4-session",
                "xfce4-settings",
                "xfdesktop",
                "xfce4-terminal",
                "thunar",
                "gvfs",
                "polkit-gnome",
                "network-manager-applet",
                "lightdm",
                "lightdm-gtk-greeter",
                "python",
                "python-gobject",
                "gtk3",
                "polkit",
            ],
            Self::Server => &[
                "tmux",
                "rsync",
                "lsof",
                "bind",
                "iproute2",
                "nftables",
                "ufw",
                "docker",
                "docker-compose",
                "jq",
                "ncdu",
                "ethtool",
                "lm_sensors",
            ],
            Self::ServerXfce => &[
                "xorg-server",
                "xfwm4",
                "xfce4-panel",
                "xfce4-session",
                "xfce4-settings",
                "xfdesktop",
                "xfce4-terminal",
                "thunar",
                "gvfs",
                "polkit-gnome",
                "network-manager-applet",
                "lightdm",
                "lightdm-gtk-greeter",
                "tmux",
                "rsync",
                "lsof",
                "bind",
                "jq",
                "ncdu",
                "python",
                "python-gobject",
                "gtk3",
                "polkit",
            ],
        }
    }
}

/// Reads `/etc/lanarch-edition` if present on the running system.
pub fn read_current_edition() -> Option<DesktopEdition> {
    fs::read_to_string("/etc/lanarch-edition")
        .ok()
        .and_then(|s| DesktopEdition::parse(&s))
}

/// Reads `/etc/lanarch-kernel` if present on the running system.
pub fn read_current_kernel() -> Option<KernelFlavor> {
    fs::read_to_string("/etc/lanarch-kernel")
        .ok()
        .and_then(|s| KernelFlavor::parse(&s))
}

/// Reads `/etc/lanarch-gpu` if present on the running system.
pub fn read_current_gpu() -> Option<GpuProfile> {
    fs::read_to_string("/etc/lanarch-gpu")
        .ok()
        .and_then(|s| GpuProfile::parse(&s))
}

/// Reads `/etc/lanarch-iso` if present on a running Live ISO.
pub fn read_current_iso_flavor() -> Option<IsoFlavor> {
    fs::read_to_string("/etc/lanarch-iso")
        .ok()
        .and_then(|s| IsoFlavor::parse(&s))
}

/// Parsed fields from an `/etc/os-release` file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OsRelease {
    pub name: String,
    pub pretty_name: String,
    pub id: String,
    pub id_like: String,
    pub build_id: String,
}

impl Default for OsRelease {
    fn default() -> Self {
        Self {
            name: crate::OS_NAME.to_string(),
            pretty_name: format!("{} ({})", crate::OS_NAME, crate::OS_TAGLINE),
            id: crate::OS_ID.to_string(),
            id_like: "arch".to_string(),
            build_id: "rolling".to_string(),
        }
    }
}

/// Snapshot of runtime hardware and kernel metrics.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemMetrics {
    pub hostname: String,
    pub kernel: String,
    pub arch: String,
    pub cpu_model: String,
    pub cpu_cores: usize,
    pub mem_total_kb: u64,
    pub mem_available_kb: u64,
    pub uptime_secs: u64,
    pub load_avg: String,
    pub is_uefi: bool,
}

/// Reads `/etc/os-release`, falling back to Lanarch defaults if unavailable.
pub fn read_os_release() -> OsRelease {
    match fs::read_to_string("/etc/os-release") {
        Ok(content) => parse_os_release(&content),
        Err(_) => OsRelease::default(),
    }
}

/// Parses `KEY=VALUE` lines from an `os-release` document.
pub fn parse_os_release(content: &str) -> OsRelease {
    let mut map = BTreeMap::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if let Some((key, raw_val)) = trimmed.split_once('=') {
            let val = raw_val
                .trim()
                .trim_matches('"')
                .trim_matches('\'')
                .to_string();
            map.insert(key.trim().to_string(), val);
        }
    }

    let defaults = OsRelease::default();
    OsRelease {
        name: map.remove("NAME").unwrap_or(defaults.name),
        pretty_name: map.remove("PRETTY_NAME").unwrap_or(defaults.pretty_name),
        id: map.remove("ID").unwrap_or(defaults.id),
        id_like: map.remove("ID_LIKE").unwrap_or(defaults.id_like),
        build_id: map.remove("BUILD_ID").unwrap_or(defaults.build_id),
    }
}

/// Collects live system metrics from `/proc`, `/etc`, and `/sys`.
pub fn collect_metrics() -> SystemMetrics {
    let hostname = read_trimmed("/etc/hostname").unwrap_or_else(|| "lanarch".to_string());
    let kernel = read_trimmed("/proc/sys/kernel/osrelease")
        .unwrap_or_else(|| std::env::consts::OS.to_string());
    let arch = std::env::consts::ARCH.to_string();

    let (cpu_model, cpu_cores) = fs::read_to_string("/proc/cpuinfo")
        .map(|s| parse_cpu_model_and_cores(&s))
        .unwrap_or_else(|_| ("Unknown CPU".to_string(), 1));

    let (mem_total_kb, mem_available_kb) = fs::read_to_string("/proc/meminfo")
        .map(|s| parse_meminfo(&s))
        .unwrap_or((0, 0));

    let uptime_secs = fs::read_to_string("/proc/uptime")
        .map(|s| parse_uptime(&s))
        .unwrap_or(0);

    let load_avg = fs::read_to_string("/proc/loadavg")
        .map(|s| parse_loadavg(&s))
        .unwrap_or_else(|_| "0.00 0.00 0.00".to_string());

    let is_uefi = Path::new("/sys/firmware/efi/efivars").exists();

    SystemMetrics {
        hostname,
        kernel,
        arch,
        cpu_model,
        cpu_cores,
        mem_total_kb,
        mem_available_kb,
        uptime_secs,
        load_avg,
        is_uefi,
    }
}

fn read_trimmed(path: &str) -> Option<String> {
    fs::read_to_string(path)
        .ok()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// Extracts CPU model name and logical processor count from `/proc/cpuinfo`.
pub fn parse_cpu_model_and_cores(content: &str) -> (String, usize) {
    let mut model = None;
    let mut cores = 0usize;

    for line in content.lines() {
        if let Some((key, val)) = line.split_once(':') {
            let k = key.trim();
            if k == "processor" {
                cores += 1;
            } else if k == "model name" && model.is_none() {
                model = Some(val.trim().to_string());
            }
        }
    }

    (
        model.unwrap_or_else(|| "Unknown CPU".to_string()),
        cores.max(1),
    )
}

/// Extracts `(MemTotal, MemAvailable)` in KiB from `/proc/meminfo`.
pub fn parse_meminfo(content: &str) -> (u64, u64) {
    let mut total = 0u64;
    let mut available = 0u64;

    for line in content.lines() {
        if let Some((key, rest)) = line.split_once(':') {
            let kb = rest
                .split_whitespace()
                .next()
                .and_then(|n| n.parse::<u64>().ok())
                .unwrap_or(0);
            match key.trim() {
                "MemTotal" => total = kb,
                "MemAvailable" => available = kb,
                _ => {}
            }
        }
    }

    (total, available)
}

/// Extracts whole uptime seconds from `/proc/uptime`.
pub fn parse_uptime(content: &str) -> u64 {
    content
        .split_whitespace()
        .next()
        .and_then(|v| v.split('.').next())
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
}

/// Extracts the 1m / 5m / 15m load averages from `/proc/loadavg`.
pub fn parse_loadavg(content: &str) -> String {
    let parts: Vec<&str> = content.split_whitespace().take(3).collect();
    if parts.len() == 3 {
        parts.join(" ")
    } else {
        "0.00 0.00 0.00".to_string()
    }
}

/// Formats seconds into a human-readable `Xd Xh Xm Xs` string.
pub fn format_uptime(total_secs: u64) -> String {
    let days = total_secs / 86_400;
    let hours = (total_secs % 86_400) / 3_600;
    let mins = (total_secs % 3_600) / 60;
    let secs = total_secs % 60;

    let mut parts = Vec::new();
    if days > 0 {
        parts.push(format!("{days}d"));
    }
    if hours > 0 {
        parts.push(format!("{hours}h"));
    }
    if mins > 0 {
        parts.push(format!("{mins}m"));
    }
    if parts.is_empty() || secs > 0 {
        parts.push(format!("{secs}s"));
    }
    parts.join(" ")
}

/// Converts KiB to MiB rounded to nearest whole MiB.
pub fn kb_to_mib(kb: u64) -> u64 {
    kb / 1024
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_os_release_fields() {
        let sample = r#"
NAME="Lanarch Linux"
PRETTY_NAME="Lanarch Linux (Rust-Powered Arch Derivative)"
ID=lanarch
ID_LIKE=arch
BUILD_ID=rolling
"#;
        let parsed = parse_os_release(sample);
        assert_eq!(parsed.name, "Lanarch Linux");
        assert_eq!(parsed.id, "lanarch");
        assert_eq!(parsed.id_like, "arch");
    }

    #[test]
    fn parses_proc_meminfo_and_cpuinfo() {
        let mem = "MemTotal:       16384000 kB\nMemFree:         2000000 kB\nMemAvailable:   12288000 kB\n";
        assert_eq!(parse_meminfo(mem), (16_384_000, 12_288_000));

        let cpu = "processor\t: 0\nmodel name\t: AMD Ryzen 7\nprocessor\t: 1\nmodel name\t: AMD Ryzen 7\n";
        assert_eq!(
            parse_cpu_model_and_cores(cpu),
            ("AMD Ryzen 7".to_string(), 2)
        );
    }

    #[test]
    fn formats_uptime_cleanly() {
        assert_eq!(parse_uptime("3725.42 7400.10"), 3725);
        assert_eq!(format_uptime(3725), "1h 2m 5s");
        assert_eq!(format_uptime(0), "0s");
    }

    #[test]
    fn parses_desktop_editions() {
        assert_eq!(DesktopEdition::parse("Hyprland"), Some(DesktopEdition::Hyprland));
        assert_eq!(DesktopEdition::parse("gnome\n"), Some(DesktopEdition::Gnome));
        assert_eq!(DesktopEdition::parse("server"), Some(DesktopEdition::Server));
        assert_eq!(DesktopEdition::parse("server-headless"), Some(DesktopEdition::Server));
        assert_eq!(DesktopEdition::parse("server-xfce"), Some(DesktopEdition::ServerXfce));
        assert_eq!(DesktopEdition::parse("xfce"), Some(DesktopEdition::Xfce));
        assert_eq!(DesktopEdition::parse("kde"), None);
        assert_eq!(
            DesktopEdition::Xfce.display_manager_service(),
            Some("lightdm.service")
        );
        assert_eq!(IsoFlavor::ALL.len(), 4);
        assert_eq!(IsoFlavor::parse("user-amd-intel"), Some(IsoFlavor::UserAmdIntel));
        assert_eq!(IsoFlavor::parse("user-nvidia"), Some(IsoFlavor::UserNvidia));
        assert_eq!(IsoFlavor::UserNvidia.gpu_profile(), GpuProfile::Nvidia);
        assert_eq!(IsoFlavor::Server.is_headless(), true);
        assert_eq!(IsoFlavor::ServerXfce.is_headless(), false);
        assert_eq!(
            DesktopEdition::Hyprland.display_manager_service(),
            Some("sddm.service")
        );
        assert_eq!(
            DesktopEdition::Gnome.display_manager_service(),
            Some("gdm.service")
        );
        assert_eq!(DesktopEdition::Server.display_manager_service(), None);
        assert!(DesktopEdition::Server.is_headless());
        assert_eq!(DesktopEdition::Server.default_target(), "multi-user.target");
        assert_eq!(
            DesktopEdition::ServerXfce.display_manager_service(),
            Some("lightdm.service")
        );
        assert!(!DesktopEdition::ServerXfce.is_headless());
    }

    #[test]
    fn parses_kernel_flavors() {
        assert_eq!(KernelFlavor::parse("linux"), Some(KernelFlavor::Linux));
        assert_eq!(KernelFlavor::parse("default"), Some(KernelFlavor::Linux));
        assert_eq!(KernelFlavor::parse("zen\n"), Some(KernelFlavor::Zen));
        assert_eq!(KernelFlavor::parse("linux-zen"), Some(KernelFlavor::Zen));
        assert_eq!(KernelFlavor::parse("lts"), None);
        assert_eq!(KernelFlavor::Linux.package_name(), "linux");
        assert_eq!(KernelFlavor::Zen.package_name(), "linux-zen");
        assert_eq!(KernelFlavor::Zen.vmlinuz_name(), "vmlinuz-linux-zen");
        assert_eq!(KernelFlavor::Zen.initramfs_name(), "initramfs-linux-zen.img");
        assert_eq!(KernelFlavor::Zen.mkinitcpio_preset_name(), "linux-zen.preset");
        assert_eq!(KernelFlavor::Linux.headers_package_name(), "linux-headers");
        assert_eq!(KernelFlavor::Zen.headers_package_name(), "linux-zen-headers");
    }

    #[test]
    fn parses_gpu_profiles_and_packages() {
        assert_eq!(GpuProfile::parse("amd-intel"), Some(GpuProfile::AmdIntel));
        assert_eq!(GpuProfile::parse("amd"), Some(GpuProfile::AmdIntel));
        assert_eq!(GpuProfile::parse("nvidia\n"), Some(GpuProfile::Nvidia));
        assert_eq!(GpuProfile::parse("dual-gpu"), Some(GpuProfile::Nvidia));
        assert_eq!(GpuProfile::parse("matrox"), None);

        let nv_gui = GpuProfile::Nvidia.packages(false);
        assert!(nv_gui.contains(&"nvidia-dkms"));
        assert!(nv_gui.contains(&"nvidia-prime"));
        assert!(nv_gui.contains(&"switcheroo-control"));
        assert!(nv_gui.contains(&"vulkan-radeon"));
        assert!(nv_gui.contains(&"vulkan-intel"));

        let nv_headless = GpuProfile::Nvidia.packages(true);
        assert!(nv_headless.contains(&"nvidia-dkms"));
        assert!(nv_headless.contains(&"nvidia-container-toolkit"));
        assert!(!nv_headless.contains(&"nvidia-settings"));
    }
}
