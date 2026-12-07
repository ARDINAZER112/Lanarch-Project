//! System maintenance catalog and execution engine for Lunar Toolbox.

use std::fs;
use std::path::Path;

use lanarch_core::exec::{command_exists, Runner};
use lanarch_core::info::{
    collect_metrics, read_current_edition, read_current_gpu, read_current_kernel, read_os_release,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Maintenance,
    SystemInfo,
    Services,
    Network,
    Tools,
}

impl Category {
    pub const ALL: [Category; 5] = [
        Category::Maintenance,
        Category::SystemInfo,
        Category::Services,
        Category::Network,
        Category::Tools,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Maintenance => "maintenance",
            Self::SystemInfo => "system-info",
            Self::Services => "services",
            Self::Network => "network",
            Self::Tools => "tools",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Maintenance => "Maintenance",
            Self::SystemInfo => "System Info",
            Self::Services => "Services",
            Self::Network => "Network",
            Self::Tools => "Tools",
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct ActionSpec {
    pub id: &'static str,
    pub category: Category,
    pub title: &'static str,
    pub description: &'static str,
    pub needs_root: bool,
    pub confirm: bool,
    pub command_preview: &'static str,
}

pub const ACTIONS: &[ActionSpec] = &[
    // Maintenance
    ActionSpec {
        id: "update-system",
        category: Category::Maintenance,
        title: "Full System Update",
        description: "Synchronize repositories and upgrade all installed Arch/Lanarch packages.",
        needs_root: true,
        confirm: true,
        command_preview: "pacman -Syu",
    },
    ActionSpec {
        id: "clear-cache",
        category: Category::Maintenance,
        title: "Clear Old Package Cache",
        description: "Remove uninstalled package tarballs from /var/cache/pacman/pkg to free disk space.",
        needs_root: true,
        confirm: true,
        command_preview: "pacman -Sc --noconfirm",
    },
    ActionSpec {
        id: "remove-orphans",
        category: Category::Maintenance,
        title: "Remove Orphan Packages",
        description: "Find unused dependency packages (pacman -Qtdq) and remove them cleanly.",
        needs_root: true,
        confirm: true,
        command_preview: "pacman -Rns $(pacman -Qtdq)",
    },
    ActionSpec {
        id: "unlock-pacman",
        category: Category::Maintenance,
        title: "Remove Pacman DB Lock",
        description: "Delete stale /var/lib/pacman/db.lck if a previous package operation was interrupted.",
        needs_root: true,
        confirm: true,
        command_preview: "rm -f /var/lib/pacman/db.lck",
    },
    ActionSpec {
        id: "refresh-keyring",
        category: Category::Maintenance,
        title: "Refresh Arch Keyring",
        description: "Re-initialize and populate Arch Linux PGP keys to fix signature verification errors.",
        needs_root: true,
        confirm: true,
        command_preview: "pacman-key --init && pacman-key --populate archlinux",
    },
    ActionSpec {
        id: "vacuum-journal",
        category: Category::Maintenance,
        title: "Clean Systemd Journals",
        description: "Trim systemd journal logs older than 7 days to reclaim disk space.",
        needs_root: true,
        confirm: true,
        command_preview: "journalctl --vacuum-time=7d",
    },
    ActionSpec {
        id: "failed-units",
        category: Category::Maintenance,
        title: "Check Failed Services",
        description: "Inspect systemd units currently in a failed state.",
        needs_root: false,
        confirm: false,
        command_preview: "systemctl --failed --no-pager",
    },
    // System Info
    ActionSpec {
        id: "system-info",
        category: Category::SystemInfo,
        title: "Lanarch System Identity",
        description: "Display active Lanarch edition, kernel flavor, CPU, memory, uptime, and daemon state.",
        needs_root: false,
        confirm: false,
        command_preview: "lanarchctl info",
    },
    ActionSpec {
        id: "system-doctor",
        category: Category::SystemInfo,
        title: "System Health Doctor",
        description: "Verify pacman, systemd, NetworkManager, edition binaries, kernel flavor, and UEFI.",
        needs_root: false,
        confirm: false,
        command_preview: "lanarchctl doctor",
    },
    ActionSpec {
        id: "kernel-disks",
        category: Category::SystemInfo,
        title: "Kernel & Block Devices",
        description: "Show running kernel details (uname -a) and filesystem layout (lsblk -f).",
        needs_root: false,
        confirm: false,
        command_preview: "uname -a && lsblk -f",
    },
    ActionSpec {
        id: "disk-usage",
        category: Category::SystemInfo,
        title: "Disk Space Summary",
        description: "Show mounted filesystems and available disk capacity.",
        needs_root: false,
        confirm: false,
        command_preview: "df -h",
    },
    ActionSpec {
        id: "gpu-status",
        category: Category::SystemInfo,
        title: "GPU & Dual-GPU Status",
        description: "Inspect DRM graphics adapters, active GPU profile, prime-run, and nvidia-smi.",
        needs_root: false,
        confirm: false,
        command_preview: "drm-info && nvidia-smi",
    },
    // Services
    ActionSpec {
        id: "list-services",
        category: Category::Services,
        title: "List Running Services",
        description: "Show all currently active systemd service units.",
        needs_root: false,
        confirm: false,
        command_preview: "systemctl list-units --type=service --state=running --no-pager",
    },
    ActionSpec {
        id: "restart-net",
        category: Category::Services,
        title: "Restart NetworkManager",
        description: "Restart NetworkManager to recover Wi-Fi or wired network connections.",
        needs_root: true,
        confirm: true,
        command_preview: "systemctl restart NetworkManager",
    },
    ActionSpec {
        id: "restart-lanarchd",
        category: Category::Services,
        title: "Restart Lanarch Daemon",
        description: "Restart lanarchd.service telemetry and health monitor.",
        needs_root: true,
        confirm: false,
        command_preview: "systemctl restart lanarchd.service",
    },
    ActionSpec {
        id: "enable-sshd",
        category: Category::Services,
        title: "Enable & Start SSH Server",
        description: "Enable sshd.service on boot and start it immediately for remote administration.",
        needs_root: true,
        confirm: true,
        command_preview: "systemctl enable --now sshd.service",
    },
    ActionSpec {
        id: "enable-docker",
        category: Category::Services,
        title: "Enable & Start Docker",
        description: "Enable and start docker.service (available on Server / Docker-equipped systems).",
        needs_root: true,
        confirm: true,
        command_preview: "systemctl enable --now docker.service",
    },
    // Network
    ActionSpec {
        id: "net-status",
        category: Category::Network,
        title: "Network & Device Status",
        description: "Inspect /sys/class/net interfaces and NetworkManager connection state.",
        needs_root: false,
        confirm: false,
        command_preview: "lanarchctl net status && lanarchctl net devices",
    },
    ActionSpec {
        id: "ip-routes",
        category: Category::Network,
        title: "IP Addresses & Routes",
        description: "Display brief interface IP addresses and kernel routing table.",
        needs_root: false,
        confirm: false,
        command_preview: "ip -br addr && ip route",
    },
    ActionSpec {
        id: "test-mirrors",
        category: Category::Network,
        title: "Test Connectivity & Sync DB",
        description: "Ping archlinux.org and refresh pacman package sync databases.",
        needs_root: true,
        confirm: false,
        command_preview: "ping -c 3 archlinux.org && pacman -Sy",
    },
    // Tools
    ActionSpec {
        id: "telemetry-json",
        category: Category::Tools,
        title: "View lanarchd Telemetry",
        description: "Print the live JSON snapshot written by lanarchd at /run/lanarch/status.json.",
        needs_root: false,
        confirm: false,
        command_preview: "cat /run/lanarch/status.json",
    },
    ActionSpec {
        id: "installer-help",
        category: Category::Tools,
        title: "Lanarch Installer Usage",
        description: "Display guided disk installation options for lanarch-install.",
        needs_root: false,
        confirm: false,
        command_preview: "lanarch-install --help",
    },
];

pub fn actions_for_category(category: Category) -> Vec<&'static ActionSpec> {
    ACTIONS
        .iter()
        .filter(|a| a.category == category)
        .collect()
}

pub fn find_action(id: &str) -> Option<&'static ActionSpec> {
    ACTIONS.iter().find(|a| a.id == id)
}

/// Checks whether the current process has effective UID 0 by reading `/proc/self/status`.
pub fn is_root() -> bool {
    fs::read_to_string("/proc/self/status")
        .map(|s| parse_effective_uid(&s) == Some(0))
        .unwrap_or(false)
}

fn parse_effective_uid(status: &str) -> Option<u32> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("Uid:") {
            return rest
                .split_whitespace()
                .nth(1)
                .and_then(|v| v.parse::<u32>().ok());
        }
    }
    None
}

fn run_maybe_elevated(
    runner: &Runner,
    needs_root: bool,
    program: &str,
    args: &[&str],
) -> Result<(), String> {
    if needs_root && !is_root() {
        let mut sudo_args = Vec::with_capacity(args.len() + 1);
        sudo_args.push(program);
        sudo_args.extend_from_slice(args);
        runner
            .run("sudo", &sudo_args)
            .map_err(|e| e.to_string())
    } else {
        runner.run(program, args).map_err(|e| e.to_string())
    }
}

fn resolve_lanarch_tool(name: &str) -> &str {
    if command_exists(name) {
        name
    } else {
        match name {
            "lanarchctl" if Path::new("/usr/local/bin/lanarchctl").exists() => {
                "/usr/local/bin/lanarchctl"
            }
            "lanarch-install" if Path::new("/usr/local/bin/lanarch-install").exists() => {
                "/usr/local/bin/lanarch-install"
            }
            _ => name,
        }
    }
}

pub fn execute_action(action: &ActionSpec, dry_run: bool, assume_yes: bool) -> Result<(), String> {
    let runner = Runner::new(dry_run);
    match action.id {
        "update-system" => {
            if assume_yes {
                run_maybe_elevated(&runner, true, "pacman", &["-Syu", "--noconfirm"])
            } else {
                run_maybe_elevated(&runner, true, "pacman", &["-Syu"])
            }
        }
        "clear-cache" => run_maybe_elevated(&runner, true, "pacman", &["-Sc", "--noconfirm"]),
        "remove-orphans" => {
            if dry_run {
                println!("[dry-run] pacman -Qtdq");
                return run_maybe_elevated(&runner, true, "pacman", &["-Rns", "<orphans>"]);
            }
            let out = match std::process::Command::new("pacman")
                .args(["-Qtdq"])
                .output()
            {
                Ok(o) => o,
                Err(e) => return Err(format!("failed to run `pacman -Qtdq`: {e}")),
            };
            let stdout = String::from_utf8_lossy(&out.stdout);
            let orphans: Vec<&str> = stdout.split_whitespace().collect();
            if orphans.is_empty() {
                println!("No orphan packages found.");
                return Ok(());
            }
            let mut args = vec!["-Rns"];
            if assume_yes {
                args.push("--noconfirm");
            }
            args.extend(orphans);
            run_maybe_elevated(&runner, true, "pacman", &args)
        }
        "unlock-pacman" => {
            run_maybe_elevated(&runner, true, "rm", &["-f", "/var/lib/pacman/db.lck"])
        }
        "refresh-keyring" => {
            run_maybe_elevated(&runner, true, "pacman-key", &["--init"])?;
            run_maybe_elevated(&runner, true, "pacman-key", &["--populate", "archlinux"])
        }
        "vacuum-journal" => {
            run_maybe_elevated(&runner, true, "journalctl", &["--vacuum-time=7d"])
        }
        "failed-units" => runner
            .run("systemctl", &["--failed", "--no-pager"])
            .map_err(|e| e.to_string()),
        "system-info" => runner
            .run(resolve_lanarch_tool("lanarchctl"), &["info"])
            .map_err(|e| e.to_string()),
        "system-doctor" => runner
            .run(resolve_lanarch_tool("lanarchctl"), &["doctor"])
            .map_err(|e| e.to_string()),
        "kernel-disks" => {
            runner.run("uname", &["-a"]).map_err(|e| e.to_string())?;
            println!();
            runner.run("lsblk", &["-f"]).map_err(|e| e.to_string())
        }
        "disk-usage" => runner.run("df", &["-h"]).map_err(|e| e.to_string()),
        "gpu-status" => inspect_gpus(&runner, dry_run),
        "list-services" => runner
            .run(
                "systemctl",
                &[
                    "list-units",
                    "--type=service",
                    "--state=running",
                    "--no-pager",
                ],
            )
            .map_err(|e| e.to_string()),
        "restart-net" => {
            run_maybe_elevated(&runner, true, "systemctl", &["restart", "NetworkManager"])
        }
        "restart-lanarchd" => {
            run_maybe_elevated(&runner, true, "systemctl", &["restart", "lanarchd.service"])
        }
        "enable-sshd" => run_maybe_elevated(
            &runner,
            true,
            "systemctl",
            &["enable", "--now", "sshd.service"],
        ),
        "enable-docker" => run_maybe_elevated(
            &runner,
            true,
            "systemctl",
            &["enable", "--now", "docker.service"],
        ),
        "net-status" => {
            let ctl = resolve_lanarch_tool("lanarchctl");
            runner.run(ctl, &["net", "status"]).map_err(|e| e.to_string())?;
            if command_exists("nmcli") {
                println!();
                runner.run(ctl, &["net", "devices"]).map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "ip-routes" => {
            runner
                .run("ip", &["-br", "addr"])
                .map_err(|e| e.to_string())?;
            println!();
            runner.run("ip", &["route"]).map_err(|e| e.to_string())
        }
        "test-mirrors" => {
            runner
                .run("ping", &["-c", "3", "archlinux.org"])
                .map_err(|e| e.to_string())?;
            println!();
            run_maybe_elevated(&runner, true, "pacman", &["-Sy"])
        }
        "telemetry-json" => {
            if dry_run {
                println!("[dry-run] cat /run/lanarch/status.json");
                return Ok(());
            }
            match fs::read_to_string("/run/lanarch/status.json") {
                Ok(content) => {
                    println!("{content}");
                    Ok(())
                }
                Err(e) => Err(format!(
                    "cannot read /run/lanarch/status.json ({e}). Is `lanarchd` running?"
                )),
            }
        }
        "installer-help" => runner
            .run(resolve_lanarch_tool("lanarch-install"), &["--help"])
            .map_err(|e| e.to_string()),
        other => Err(format!("unknown action `{other}`")),
    }
}

pub fn render_actions_json() -> String {
    let mut items = Vec::with_capacity(ACTIONS.len());
    for a in ACTIONS {
        items.push(format!(
            "  {{\n    \"id\": \"{}\",\n    \"category\": \"{}\",\n    \"category_label\": \"{}\",\n    \"title\": \"{}\",\n    \"description\": \"{}\",\n    \"needs_root\": {},\n    \"confirm\": {},\n    \"command\": \"{}\"\n  }}",
            json_escape(a.id),
            json_escape(a.category.id()),
            json_escape(a.category.label()),
            json_escape(a.title),
            json_escape(a.description),
            a.needs_root,
            a.confirm,
            json_escape(a.command_preview)
        ));
    }
    format!("[\n{}\n]", items.join(",\n"))
}

pub fn render_info_json() -> String {
    let os = read_os_release();
    let m = collect_metrics();
    let edition = read_current_edition()
        .map(|e| e.display_name())
        .unwrap_or("Base / Unspecified");
    let edition_id = read_current_edition()
        .map(|e| e.id())
        .unwrap_or("base");
    let kernel_flavor = read_current_kernel()
        .map(|k| k.display_name())
        .unwrap_or("Default / Unspecified");
    let gpu_profile = read_current_gpu()
        .map(|g| g.display_name())
        .unwrap_or("Auto / Unspecified");
    let is_headless = read_current_edition()
        .map(|e| e.is_headless())
        .unwrap_or(false);
    format!(
        "{{\n  \"os_name\": \"{}\",\n  \"edition\": \"{}\",\n  \"edition_id\": \"{}\",\n  \"kernel_flavor\": \"{}\",\n  \"gpu_profile\": \"{}\",\n  \"kernel\": \"{}\",\n  \"hostname\": \"{}\",\n  \"is_root\": {},\n  \"is_headless\": {},\n  \"uefi\": {}\n}}",
        json_escape(&os.name),
        json_escape(edition),
        json_escape(edition_id),
        json_escape(kernel_flavor),
        json_escape(gpu_profile),
        json_escape(&m.kernel),
        json_escape(&m.hostname),
        is_root(),
        is_headless,
        m.is_uefi
    )
}

fn inspect_gpus(runner: &Runner, dry_run: bool) -> Result<(), String> {
    if dry_run {
        println!("[dry-run] inspect /sys/class/drm && nvidia-smi");
        return Ok(());
    }

    let profile = read_current_gpu()
        .map(|g| g.display_name())
        .unwrap_or("Unspecified");
    println!("Lanarch GPU Profile : {profile}");
    println!(
        "prime-run offload   : {}",
        if command_exists("prime-run") {
            "available (`prime-run <app>`)"
        } else {
            "not installed"
        }
    );

    if let Ok(entries) = fs::read_dir("/sys/class/drm") {
        let mut cards = Vec::new();
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with("card") && !name.contains('-') {
                let vendor = fs::read_to_string(entry.path().join("device/vendor"))
                    .map(|s| s.trim().to_string())
                    .unwrap_or_else(|_| "unknown".to_string());
                let vendor_label = match vendor.as_str() {
                    "0x10de" => "NVIDIA (0x10de)",
                    "0x1002" => "AMD (0x1002)",
                    "0x8086" => "Intel (0x8086)",
                    other => other,
                };
                cards.push(format!("  {name}: {vendor_label}"));
            }
        }
        cards.sort();
        if !cards.is_empty() {
            println!("\nDRM Graphics Cards (/sys/class/drm):");
            for c in cards {
                println!("{c}");
            }
        }
    }

    if command_exists("nvidia-smi") {
        println!();
        runner.run("nvidia-smi", &[]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_effective_uid_from_proc_status() {
        let root_status = "Name:\tlunar-toolbox\nUid:\t1000\t0\t0\t0\n";
        assert_eq!(parse_effective_uid(root_status), Some(0));

        let user_status = "Name:\tlunar-toolbox\nUid:\t1000\t1000\t1000\t1000\n";
        assert_eq!(parse_effective_uid(user_status), Some(1000));
    }

    #[test]
    fn lists_all_actions_and_renders_valid_json() {
        assert!(!ACTIONS.is_empty());
        assert!(find_action("update-system").is_some());
        assert!(find_action("nonexistent").is_none());

        let json = render_actions_json();
        assert!(json.contains("\"id\": \"update-system\""));
        assert!(json.contains("\"category\": \"maintenance\""));

        let info = render_info_json();
        assert!(info.contains("\"os_name\":"));
        assert!(info.contains("\"kernel_flavor\":"));
    }

    #[test]
    fn executes_dry_run_actions_safely() {
        for action in ACTIONS {
            assert!(
                execute_action(action, true, true).is_ok(),
                "dry-run failed for {}",
                action.id
            );
        }
    }
}
