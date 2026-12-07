//! `lanarchctl` — Unified Rust system control CLI for Lanarch Linux.

use std::env;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use lanarch_core::exec::{command_exists, Runner};
use lanarch_core::info::{
    collect_metrics, format_uptime, kb_to_mib, read_current_edition, read_current_gpu,
    read_current_kernel, read_os_release, DesktopEdition, GpuProfile,
};
use lanarch_core::ui::{print_banner, print_kv, section, status_line};

fn main() -> ExitCode {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let (dry_run, args) = strip_dry_run(&raw_args);

    let Some(cmd) = args.first().map(String::as_str) else {
        print_help();
        return ExitCode::SUCCESS;
    };

    let runner = Runner::new(dry_run);
    let result = match cmd {
        "help" | "-h" | "--help" => {
            print_help();
            Ok(())
        }
        "banner" => {
            print_banner();
            Ok(())
        }
        "info" => cmd_info(),
        "doctor" => cmd_doctor(),
        "pkg" => cmd_pkg(&runner, &args[1..]),
        "svc" => cmd_svc(&runner, &args[1..]),
        "net" => cmd_net(&runner, &args[1..]),
        other => Err(format!(
            "unknown subcommand `{other}`. Run `lanarchctl --help` for usage."
        )),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("lanarchctl error: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn strip_dry_run(raw: &[String]) -> (bool, Vec<String>) {
    let mut dry_run = false;
    let mut filtered = Vec::with_capacity(raw.len());
    for arg in raw {
        if arg == "--dry-run" {
            dry_run = true;
        } else {
            filtered.push(arg.clone());
        }
    }
    (dry_run, filtered)
}

fn print_help() {
    print_banner();
    println!("USAGE:");
    println!("  lanarchctl [--dry-run] <COMMAND> [ARGS...]\n");
    println!("COMMANDS:");
    println!("  info                         Display OS, kernel, CPU, memory, and uptime");
    println!("  doctor                       Check Lanarch system tools and runtime health");
    println!("  banner                       Print the Lanarch ASCII banner");
    println!("  pkg <action> [packages...]   Package manager wrapper over pacman");
    println!("      actions: sync | update | install | remove | search | info | list");
    println!("  svc <action> [unit]          Service wrapper over systemctl");
    println!("      actions: list | status | start | stop | restart | enable | disable");
    println!("  net [status|devices]         Inspect network interfaces and NetworkManager");
}

fn cmd_info() -> Result<(), String> {
    print_banner();
    let os = read_os_release();
    let m = collect_metrics();

    section("System Identity");
    print_kv("OS:", &os.pretty_name);
    let edition_label = read_current_edition()
        .map(|e| e.display_name())
        .unwrap_or("Base / Unspecified");
    print_kv("Edition:", edition_label);
    let kernel_label = read_current_kernel()
        .map(|k| k.display_name())
        .unwrap_or("Default / Unspecified");
    print_kv("Kernel Flavor:", kernel_label);
    let gpu_label = read_current_gpu()
        .map(|g| g.display_name())
        .unwrap_or("Auto / Unspecified");
    print_kv("GPU Profile:", gpu_label);
    print_kv("ID / Base:", &format!("{} (like {})", os.id, os.id_like));
    print_kv("Hostname:", &m.hostname);
    print_kv("Kernel:", &m.kernel);
    print_kv("Architecture:", &m.arch);
    print_kv("Firmware:", if m.is_uefi { "UEFI" } else { "BIOS / Legacy" });

    section("Hardware & Runtime");
    print_kv("CPU:", &format!("{} ({} threads)", m.cpu_model, m.cpu_cores));
    let used_kb = m.mem_total_kb.saturating_sub(m.mem_available_kb);
    print_kv(
        "Memory:",
        &format!(
            "{} MiB used / {} MiB total",
            kb_to_mib(used_kb),
            kb_to_mib(m.mem_total_kb)
        ),
    );
    print_kv("Uptime:", &format_uptime(m.uptime_secs));
    print_kv("Load Avg:", &m.load_avg);

    if let Ok(daemon_status) = fs::read_to_string("/run/lanarch/status.json") {
        section("Lanarch Daemon (/run/lanarch/status.json)");
        println!("{daemon_status}");
    }
    Ok(())
}

fn cmd_doctor() -> Result<(), String> {
    section("Lanarch System Diagnostics");

    let os_present = Path::new("/etc/os-release").exists();
    status_line(os_present, "/etc/os-release", if os_present { "present" } else { "missing" });

    for bin in ["pacman", "systemctl", "nmcli", "lsblk", "pacstrap", "mkarchiso", "lunar-toolbox", "lunar-install"] {
        let found = command_exists(bin);
        status_line(found, bin, if found { "installed" } else { "not found in PATH" });
    }

    match read_current_edition() {
        Some(DesktopEdition::Hyprland) => {
            status_line(true, "Edition", "Hyprland");
            for bin in ["Hyprland", "waybar", "sddm"] {
                let found = command_exists(bin);
                status_line(found, bin, if found { "installed" } else { "not found in PATH" });
            }
        }
        Some(DesktopEdition::Gnome) => {
            status_line(true, "Edition", "GNOME");
            for bin in ["gnome-shell", "gdm"] {
                let found = command_exists(bin);
                status_line(found, bin, if found { "installed" } else { "not found in PATH" });
            }
        }
        Some(DesktopEdition::Xfce) => {
            status_line(true, "Edition", "XFCE");
            for bin in ["xfce4-session", "xfwm4", "lightdm"] {
                let found = command_exists(bin);
                status_line(found, bin, if found { "installed" } else { "not found in PATH" });
            }
        }
        Some(DesktopEdition::Server) => {
            status_line(true, "Edition", "Server (Headless)");
            for bin in ["sshd", "tmux", "docker"] {
                let found = command_exists(bin);
                status_line(found, bin, if found { "installed" } else { "not found in PATH" });
            }
        }
        Some(DesktopEdition::ServerXfce) => {
            status_line(true, "Edition", "Server XFCE");
            for bin in ["xfce4-session", "xfwm4", "lightdm", "sshd"] {
                let found = command_exists(bin);
                status_line(found, bin, if found { "installed" } else { "not found in PATH" });
            }
        }
        None => status_line(false, "Edition", "no /etc/lanarch-edition file found"),
    }

    match read_current_kernel() {
        Some(kernel) => status_line(true, "Kernel Flavor", kernel.display_name()),
        None => status_line(false, "Kernel Flavor", "no /etc/lanarch-kernel file found"),
    }

    match read_current_gpu() {
        Some(gpu) => {
            status_line(true, "GPU Profile", gpu.display_name());
            if gpu == GpuProfile::Nvidia {
                let smi = command_exists("nvidia-smi");
                status_line(smi, "nvidia-smi", if smi { "installed" } else { "not found in PATH" });
                let prime = command_exists("prime-run");
                if !read_current_edition().map(|e| e.is_headless()).unwrap_or(false) {
                    status_line(prime, "prime-run", if prime { "installed (dual-GPU offload ready)" } else { "not found in PATH" });
                }
            }
        }
        None => status_line(false, "GPU Profile", "no /etc/lanarch-gpu file found"),
    }

    let daemon_state = Path::new("/run/lanarch/status.json").exists();
    status_line(
        daemon_state,
        "lanarchd state",
        if daemon_state {
            "active (/run/lanarch/status.json)"
        } else {
            "not running or state file absent"
        },
    );

    let efi = Path::new("/sys/firmware/efi/efivars").exists();
    status_line(
        true,
        "Boot firmware",
        if efi { "UEFI efivars mounted" } else { "BIOS mode (or non-EFI host)" },
    );

    Ok(())
}

fn run_pacman(runner: &Runner, args: &[&str]) -> Result<(), String> {
    runner.run("pacman", args).map_err(|e| e.to_string())
}

fn cmd_pkg(runner: &Runner, args: &[String]) -> Result<(), String> {
    let Some(action) = args.first().map(String::as_str) else {
        return Err("missing `pkg` action (sync|update|install|remove|search|info|list)".into());
    };
    let rest: Vec<&str> = args[1..].iter().map(String::as_str).collect();

    match action {
        "sync" => run_pacman(runner, &["-Sy"]),
        "update" => run_pacman(runner, &["-Syu"]),
        "install" => {
            require_non_empty(&rest, "specify at least one package to install")?;
            let mut cmd_args = vec!["-S", "--needed"];
            cmd_args.extend(rest);
            run_pacman(runner, &cmd_args)
        }
        "remove" => {
            require_non_empty(&rest, "specify at least one package to remove")?;
            let mut cmd_args = vec!["-Rs"];
            cmd_args.extend(rest);
            run_pacman(runner, &cmd_args)
        }
        "search" => {
            require_non_empty(&rest, "specify a search query")?;
            let mut cmd_args = vec!["-Ss"];
            cmd_args.extend(rest);
            run_pacman(runner, &cmd_args)
        }
        "info" => {
            require_non_empty(&rest, "specify a package name")?;
            let mut cmd_args = vec!["-Si"];
            cmd_args.extend(rest);
            run_pacman(runner, &cmd_args)
        }
        "list" => run_pacman(runner, &["-Qe"]),
        other => Err(format!("unknown `pkg` action `{other}`")),
    }
}

fn cmd_svc(runner: &Runner, args: &[String]) -> Result<(), String> {
    let action = args.first().map(String::as_str).unwrap_or("list");
    let unit = args.get(1).map(String::as_str);

    match action {
        "list" => runner
            .run("systemctl", &["list-units", "--type=service", "--state=running"])
            .map_err(|e| e.to_string()),
        "status" | "start" | "stop" | "restart" | "enable" | "disable" => {
            let unit_name = unit.ok_or_else(|| format!("`svc {action}` requires a unit name"))?;
            runner
                .run("systemctl", &[action, unit_name])
                .map_err(|e| e.to_string())
        }
        other => Err(format!("unknown `svc` action `{other}`")),
    }
}

fn cmd_net(runner: &Runner, args: &[String]) -> Result<(), String> {
    let action = args.first().map(String::as_str).unwrap_or("status");
    match action {
        "status" => {
            section("Network Interfaces (/sys/class/net)");
            if let Ok(entries) = fs::read_dir("/sys/class/net") {
                for entry in entries.flatten() {
                    let name = entry.file_name().to_string_lossy().to_string();
                    let state = fs::read_to_string(entry.path().join("operstate"))
                        .map(|s| s.trim().to_string())
                        .unwrap_or_else(|_| "unknown".to_string());
                    print_kv(&name, &state);
                }
            } else {
                println!("  /sys/class/net unavailable on this host.");
            }
            if command_exists("nmcli") {
                section("NetworkManager");
                runner
                    .run("nmcli", &["general", "status"])
                    .map_err(|e| e.to_string())?;
            }
            Ok(())
        }
        "devices" => runner
            .run("nmcli", &["device", "status"])
            .map_err(|e| e.to_string()),
        other => Err(format!("unknown `net` action `{other}`")),
    }
}

fn require_non_empty(items: &[&str], msg: &str) -> Result<(), String> {
    if items.is_empty() {
        Err(msg.to_string())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strips_dry_run_flag_anywhere() {
        let input = vec![
            "pkg".to_string(),
            "--dry-run".to_string(),
            "install".to_string(),
            "neovim".to_string(),
        ];
        let (dry, rest) = strip_dry_run(&input);
        assert!(dry);
        assert_eq!(rest, vec!["pkg", "install", "neovim"]);
    }
}
