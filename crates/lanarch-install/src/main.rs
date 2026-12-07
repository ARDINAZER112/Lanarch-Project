//! `lunar-install` — LunarInstall (Garuda-style guided & manual installer with Lunar Theme).

mod plan;
mod tui;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::{Command, ExitCode};

use lanarch_core::exec::{command_exists, Runner};
use lanarch_core::info::{
    collect_metrics, kb_to_mib, read_current_edition, read_current_gpu, read_current_iso_flavor,
    read_current_kernel, DesktopEdition, GpuProfile, IsoFlavor, KernelFlavor,
};
use lanarch_core::ui::{confirm, print_banner, print_kv, section};
use plan::{BootMode, FilesystemType, InstallConfig, InstallMode, ShellChoice, SwapMode};

const LANARCHD_UNIT_FALLBACK: &str = "\
[Unit]
Description=Lanarch Rust System Health & Telemetry Daemon
After=network.target

[Service]
Type=simple
ExecStart=/usr/local/bin/lanarchd
Restart=on-failure
RestartSec=3

[Install]
WantedBy=multi-user.target
";

#[derive(Debug, Clone)]
pub struct DiskInfo {
    pub path: String,
    pub size: String,
    pub model: String,
}

enum Action {
    RunCli(InstallConfig),
    RunTui(bool),
    RunGui(bool),
    ListDisksJson,
    InfoJson,
    PreflightJson,
    ExitOk,
}

fn main() -> ExitCode {
    let action = match parse_args(env::args().skip(1)) {
        Ok(act) => act,
        Err(err) => {
            eprintln!("lunar-install error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let default_boot = if Path::new("/sys/firmware/efi/efivars").exists() {
        BootMode::Uefi
    } else {
        BootMode::Bios
    };

    let result = match action {
        Action::ExitOk => Ok(()),
        Action::ListDisksJson => {
            println!("{}", render_disks_json(&detect_disks()));
            Ok(())
        }
        Action::InfoJson => {
            println!("{}", render_info_json(default_boot));
            Ok(())
        }
        Action::PreflightJson => {
            println!("{}", render_preflight_json(default_boot));
            Ok(())
        }
        Action::RunGui(dry_run) => launch_gui(dry_run),
        Action::RunTui(dry_run) => tui::run_tui(dry_run, default_boot),
        Action::RunCli(cfg) => execute_install(&cfg),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lunar-install failed: {err}");
            ExitCode::FAILURE
        }
    }
}

fn parse_args<I>(args_iter: I) -> Result<Action, String>
where
    I: Iterator<Item = String>,
{
    let raw_args: Vec<String> = args_iter.collect();
    let dry_run = raw_args.iter().any(|a| a == "--dry-run");
    let force_tui = raw_args.iter().any(|a| a == "--tui");
    let force_gui = raw_args.iter().any(|a| a == "--gui");

    if raw_args.iter().any(|a| a == "-h" || a == "--help") {
        print_help();
        return Ok(Action::ExitOk);
    }
    if raw_args.iter().any(|a| a == "--list-disks-json") {
        return Ok(Action::ListDisksJson);
    }
    if raw_args.iter().any(|a| a == "--info-json") {
        return Ok(Action::InfoJson);
    }
    if raw_args.iter().any(|a| a == "--preflight-json") {
        return Ok(Action::PreflightJson);
    }
    if force_gui {
        return Ok(Action::RunGui(dry_run));
    }
    let has_cli_target = raw_args.iter().any(|a| a == "--disk" || a == "--manual");
    if force_tui || !has_cli_target {
        if !force_tui && raw_args.iter().any(|a| a != "--dry-run") {
            // Fall through to CLI parser for explicit errors on unknown flags / missing `--disk`.
        } else {
            return Ok(Action::RunTui(dry_run));
        }
    }

    let default_mode = if Path::new("/sys/firmware/efi/efivars").exists() {
        BootMode::Uefi
    } else {
        BootMode::Bios
    };
    let iso_flavor = read_current_iso_flavor();
    let default_edition = iso_flavor
        .map(IsoFlavor::default_install_edition)
        .or_else(read_current_edition)
        .unwrap_or(DesktopEdition::Hyprland);
    let default_gpu = iso_flavor
        .map(IsoFlavor::gpu_profile)
        .or_else(read_current_gpu)
        .unwrap_or(GpuProfile::AmdIntel);
    let default_shell = if default_edition.is_headless() {
        ShellChoice::Bash
    } else {
        ShellChoice::Fish
    };

    let mut cfg = InstallConfig {
        mode: InstallMode::Automatic,
        filesystem: FilesystemType::Btrfs,
        swap: SwapMode::Zram,
        shell: default_shell,
        disk: String::new(),
        hostname: "lanarch".into(),
        username: "lanarch".into(),
        password: None,
        timezone: "UTC".into(),
        locale: "en_US.UTF-8".into(),
        keymap: "us".into(),
        edition: default_edition,
        kernel: read_current_kernel().unwrap_or(KernelFlavor::Linux),
        gpu: default_gpu,
        boot_mode: default_mode,
        mount_root: "/mnt".into(),
        enable_multilib: !default_edition.is_headless(),
        enable_fstrim: true,
        enable_firewall: true,
        dry_run: false,
        assume_yes: false,
    };

    let mut args = raw_args.into_iter();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--auto" => cfg.mode = InstallMode::Automatic,
            "--manual" => cfg.mode = InstallMode::Manual,
            "--fs" => {
                let raw = next_value(&mut args, "--fs")?;
                cfg.filesystem = FilesystemType::parse(&raw)
                    .ok_or_else(|| format!("unknown filesystem `{raw}` (expected `btrfs` or `ext4`)"))?;
            }
            "--swap" => {
                let raw = next_value(&mut args, "--swap")?;
                cfg.swap = SwapMode::parse(&raw).ok_or_else(|| {
                    format!("unknown swap mode `{raw}` (expected `zram`, `swapfile`, or `none`)")
                })?;
            }
            "--shell" => {
                let raw = next_value(&mut args, "--shell")?;
                cfg.shell = ShellChoice::parse(&raw)
                    .ok_or_else(|| format!("unknown shell `{raw}` (expected `fish`, `zsh`, or `bash`)"))?;
            }
            "--disk" => cfg.disk = next_value(&mut args, "--disk")?,
            "--hostname" => cfg.hostname = next_value(&mut args, "--hostname")?,
            "--username" => cfg.username = next_value(&mut args, "--username")?,
            "--password" => cfg.password = Some(next_value(&mut args, "--password")?),
            "--timezone" => cfg.timezone = next_value(&mut args, "--timezone")?,
            "--locale" => cfg.locale = next_value(&mut args, "--locale")?,
            "--keymap" => cfg.keymap = next_value(&mut args, "--keymap")?,
            "--edition" | "--desktop" => {
                let raw = next_value(&mut args, &arg)?;
                cfg.edition = DesktopEdition::parse(&raw).ok_or_else(|| {
                    format!(
                        "unknown edition `{raw}` (expected `hyprland`, `gnome`, `xfce`, `server`, or `server-xfce`)"
                    )
                })?;
            }
            "--kernel" => {
                let raw = next_value(&mut args, "--kernel")?;
                cfg.kernel = KernelFlavor::parse(&raw)
                    .ok_or_else(|| format!("unknown kernel `{raw}` (expected `linux` or `zen`)"))?;
            }
            "--gpu" => {
                let raw = next_value(&mut args, "--gpu")?;
                cfg.gpu = GpuProfile::parse(&raw).ok_or_else(|| {
                    format!("unknown GPU profile `{raw}` (expected `amd-intel` or `nvidia`)")
                })?;
            }
            "--mount" => cfg.mount_root = next_value(&mut args, "--mount")?,
            "--uefi" => cfg.boot_mode = BootMode::Uefi,
            "--bios" => cfg.boot_mode = BootMode::Bios,
            "--multilib" => cfg.enable_multilib = true,
            "--no-multilib" => cfg.enable_multilib = false,
            "--fstrim" => cfg.enable_fstrim = true,
            "--no-fstrim" => cfg.enable_fstrim = false,
            "--firewall" => cfg.enable_firewall = true,
            "--no-firewall" => cfg.enable_firewall = false,
            "--dry-run" => cfg.dry_run = true,
            "--yes" => cfg.assume_yes = true,
            other => return Err(format!("unknown flag `{other}`. Run with `--help`.")),
        }
    }

    cfg.validate()?;
    Ok(Action::RunCli(cfg))
}

fn next_value<I>(args: &mut I, flag: &str) -> Result<String, String>
where
    I: Iterator<Item = String>,
{
    args.next()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn launch_gui(dry_run: bool) -> Result<(), String> {
    let gui_bin = if Path::new("/usr/local/bin/lunar-install-gui").exists() {
        "/usr/local/bin/lunar-install-gui"
    } else {
        "lunar-install-gui"
    };

    let mut cmd = Command::new(gui_bin);
    if dry_run {
        cmd.arg("--dry-run");
    }
    let status = cmd
        .status()
        .map_err(|e| format!("failed to launch `{gui_bin}`: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{gui_bin}` exited with {status}"))
    }
}

fn print_help() {
    print_banner();
    println!("LunarInstall — Garuda-style Guided & Manual Installer with Lunar Theme\n");
    println!("USAGE:");
    println!("  lunar-install [--tui] [--dry-run]            Launch LunarInstall Terminal UI");
    println!("  lunar-install --gui [--dry-run]              Launch LunarInstall GTK3 Wizard");
    println!("  lunar-install --disk /dev/sdX [OPTIONS]      Automatic partition + install");
    println!("  lunar-install --manual --mount /mnt [OPTS]   Install onto manually mounted partitions\n");
    println!("OPTIONS:");
    println!("  --auto | --manual      Guided disk setup vs pre-mounted `/mnt`");
    println!("  --fs btrfs|ext4        Root filesystem (default: btrfs with @/@home/@log/@cache/@tmp)");
    println!("  --swap zram|swapfile|none  Swap strategy (default: zram)");
    println!("  --shell fish|zsh|bash  Default user shell (default: fish for desktop, bash for server)");
    println!("  --disk PATH            Target block device (e.g. /dev/sda, /dev/nvme0n1)");
    println!("  --mount DIR            Target mount root (default: /mnt)");
    println!("  --edition NAME         hyprland | gnome | xfce | server | server-xfce");
    println!("  --kernel NAME          linux | zen (default: linux)");
    println!("  --gpu NAME             amd-intel | nvidia (auto-detected)");
    println!("  --hostname NAME        System hostname (default: lanarch)");
    println!("  --username USER        Primary sudo user (default: lanarch)");
    println!("  --password PASS        Password for user & root (prompted if omitted)");
    println!("  --timezone TZ          IANA timezone (default: UTC, e.g. Asia/Jakarta)");
    println!("  --locale LOCALE        Locale (default: en_US.UTF-8)");
    println!("  --keymap MAP           Console keymap (default: us)");
    println!("  --[no-]multilib        Enable [multilib] repository in pacman.conf");
    println!("  --[no-]fstrim          Enable weekly fstrim.timer for SSDs");
    println!("  --[no-]firewall        Install and enable UFW firewall");
    println!("  --uefi | --bios        Force UEFI or BIOS GRUB layout (auto-detected)");
    println!("  --dry-run              Preview every command without modifying disks");
    println!("  --yes                  Skip interactive destructive-write confirmation");
}

fn emit_progress(pct: u8, stage: &str) {
    println!("[PROGRESS {pct}%] {stage}");
}

pub fn execute_install(cfg: &InstallConfig) -> Result<(), String> {
    print_banner();
    let runner = Runner::new(cfg.dry_run);

    section("LunarInstall Plan (Garuda-Style Layout)");
    print_kv("Install Mode:", cfg.mode.label());
    print_kv("Target Edition:", cfg.edition.display_name());
    print_kv("Kernel:", cfg.kernel.display_name());
    print_kv("GPU Profile:", cfg.gpu.display_name());
    print_kv("Filesystem:", cfg.filesystem.label());
    print_kv("Swap:", cfg.swap.label());
    print_kv("Default Shell:", cfg.shell.label());
    print_kv(
        "Boot Mode:",
        match cfg.boot_mode {
            BootMode::Uefi => "UEFI (GPT: 512M EFI + Root)",
            BootMode::Bios => "BIOS (MBR: 512M /boot ext4 + Root)",
        },
    );
    if cfg.mode == InstallMode::Automatic {
        let (p1, p2) = cfg.partitions();
        print_kv("Target Disk:", &cfg.disk);
        print_kv("Part 1 / Part 2:", &format!("{p1} , {p2}"));
    } else {
        print_kv("Mount Root:", &cfg.mount_root);
        if !cfg.disk.is_empty() {
            print_kv("GRUB BIOS Disk:", &cfg.disk);
        }
    }
    print_kv("Hostname:", &cfg.hostname);
    print_kv("User:", &cfg.username);
    print_kv("Timezone / Keymap:", &format!("{} / {}", cfg.timezone, cfg.keymap));
    print_kv("Locale:", &cfg.locale);
    print_kv(
        "Tweaks:",
        &format!(
            "multilib={}, fstrim={}, ufw={}",
            cfg.enable_multilib, cfg.enable_fstrim, cfg.enable_firewall
        ),
    );
    print_kv("Dry Run:", if cfg.dry_run { "yes" } else { "no" });

    let password = resolve_password(cfg)?;

    if !cfg.dry_run {
        preflight_checks(cfg)?;
        if !cfg.assume_yes {
            let prompt = if cfg.mode == InstallMode::Automatic {
                format!(
                    "WARNING: All data on `{}` will be erased. Continue?",
                    cfg.disk
                )
            } else {
                format!(
                    "Install Lanarch onto pre-mounted `{}`? Continue?",
                    cfg.mount_root
                )
            };
            let confirmed = confirm(&prompt).map_err(|e| e.to_string())?;
            if !confirmed {
                println!("Installation aborted by user.");
                return Ok(());
            }
        }
    }

    emit_progress(10, "Preparing partitions & filesystems");
    match cfg.mode {
        InstallMode::Automatic => {
            let (p1, p2) = cfg.partitions();
            partition_and_format(&runner, cfg, &p1, &p2)?;
            emit_progress(25, "Mounting filesystems & subvolumes");
            mount_and_bootstrap(&runner, cfg, Some((&p1, &p2)))?;
        }
        InstallMode::Manual => {
            section("1/3 Using Manual Partitioning");
            println!(
                "  Skipping disk formatting; installing directly onto `{}`.",
                cfg.mount_root
            );
            emit_progress(25, "Installing base packages onto manual mount");
            mount_and_bootstrap(&runner, cfg, None)?;
        }
    }

    emit_progress(65, "Configuring Lanarch system, snapshots & bootloader");
    configure_target(&runner, cfg, &password)?;

    emit_progress(95, "Unmounting target filesystems");
    runner
        .run("umount", &["-R", &cfg.mount_root])
        .map_err(|e| e.to_string())?;

    emit_progress(100, "Installation complete");
    section("Done");
    println!("LunarInstall finished! You may now reboot into your new Lanarch system.");
    Ok(())
}

fn resolve_password(cfg: &InstallConfig) -> Result<String, String> {
    if let Some(ref pw) = cfg.password {
        return Ok(pw.clone());
    }
    if cfg.dry_run || cfg.assume_yes {
        println!(
            "  Note: `--password` not specified; using default password `lanarch` for `{}` and `root` (change it after login).",
            cfg.username
        );
        return Ok("lanarch".to_string());
    }

    print!(
        "Enter password for `{}` & `root` [default: lanarch]: ",
        cfg.username
    );
    io::stdout().flush().map_err(|e| e.to_string())?;
    let mut input = String::new();
    io::stdin().read_line(&mut input).map_err(|e| e.to_string())?;
    let trimmed = input.trim_end_matches(&['\r', '\n'][..]);
    if trimmed.is_empty() {
        Ok("lanarch".to_string())
    } else {
        Ok(trimmed.to_string())
    }
}

fn preflight_checks(cfg: &InstallConfig) -> Result<(), String> {
    if cfg.mode == InstallMode::Automatic || cfg.boot_mode == BootMode::Bios {
        if !Path::new(&cfg.disk).exists() {
            return Err(format!("block device `{}` does not exist", cfg.disk));
        }
    }
    if cfg.mode == InstallMode::Manual && !is_mountpoint(&cfg.mount_root) {
        return Err(format!(
            "`{}` is not mounted. Mount your root (and /boot) partitions first, or use Automatic mode.",
            cfg.mount_root
        ));
    }
    let mut required = vec!["parted", "mkfs.ext4", "mount", "pacstrap", "genfstab", "arch-chroot"];
    if cfg.mode == InstallMode::Automatic && cfg.filesystem == FilesystemType::Btrfs {
        required.push("mkfs.btrfs");
        required.push("btrfs");
    }
    for tool in required {
        if !command_exists(tool) {
            return Err(format!("required installer tool `{tool}` not found in PATH"));
        }
    }
    Ok(())
}

fn is_mountpoint(path: &str) -> bool {
    let Ok(mounts) = fs::read_to_string("/proc/mounts") else {
        return Path::new(path).is_dir();
    };
    let clean = path.trim_end_matches('/');
    mounts.lines().any(|line| {
        line.split_whitespace()
            .nth(1)
            .map(|mp| mp == clean)
            .unwrap_or(false)
    })
}

fn partition_and_format(
    runner: &Runner,
    cfg: &InstallConfig,
    p1: &str,
    p2: &str,
) -> Result<(), String> {
    section("1/3 Partitioning & Formatting");

    let root_fs_part_type = match cfg.filesystem {
        FilesystemType::Btrfs => "btrfs",
        FilesystemType::Ext4 => "ext4",
    };

    match cfg.boot_mode {
        BootMode::Uefi => {
            runner.run("parted", &["-s", &cfg.disk, "mklabel", "gpt"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "mkpart", "ESP", "fat32", "1MiB", "513MiB"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "set", "1", "esp", "on"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "mkpart", "LANARCH_ROOT", root_fs_part_type, "513MiB", "100%"]).map_err(|e| e.to_string())?;
            runner.run("mkfs.fat", &["-F32", p1]).map_err(|e| e.to_string())?;
        }
        BootMode::Bios => {
            runner.run("parted", &["-s", &cfg.disk, "mklabel", "msdos"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "mkpart", "primary", "ext4", "1MiB", "513MiB"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "set", "1", "boot", "on"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "mkpart", "primary", root_fs_part_type, "513MiB", "100%"]).map_err(|e| e.to_string())?;
            runner.run("mkfs.ext4", &["-F", "-L", "LANARCH_BOOT", p1]).map_err(|e| e.to_string())?;
        }
    }

    match cfg.filesystem {
        FilesystemType::Btrfs => {
            runner
                .run("mkfs.btrfs", &["-f", "-L", "LANARCH", p2])
                .map_err(|e| e.to_string())?;
        }
        FilesystemType::Ext4 => {
            runner
                .run("mkfs.ext4", &["-F", "-L", "LANARCH", p2])
                .map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

fn mount_and_bootstrap(
    runner: &Runner,
    cfg: &InstallConfig,
    parts: Option<(&str, &str)>,
) -> Result<(), String> {
    section("2/3 Mounting & Installing Base System (pacstrap)");
    if let Some((p1, p2)) = parts {
        let boot_mount = format!("{}/boot", cfg.mount_root);
        if cfg.filesystem == FilesystemType::Btrfs {
            runner.run("mount", &[p2, &cfg.mount_root]).map_err(|e| e.to_string())?;
            for sub in ["@", "@home", "@cache", "@log", "@tmp"] {
                let sub_path = format!("{}/{sub}", cfg.mount_root);
                runner
                    .run("btrfs", &["subvolume", "create", &sub_path])
                    .map_err(|e| e.to_string())?;
            }
            runner.run("umount", &[&cfg.mount_root]).map_err(|e| e.to_string())?;

            runner
                .run("mount", &["-o", "noatime,compress=zstd,subvol=@", p2, &cfg.mount_root])
                .map_err(|e| e.to_string())?;
            let home_dir = format!("{}/home", cfg.mount_root);
            let cache_dir = format!("{}/var/cache", cfg.mount_root);
            let log_dir = format!("{}/var/log", cfg.mount_root);
            let tmp_dir = format!("{}/tmp", cfg.mount_root);
            runner
                .run("mkdir", &["-p", &boot_mount, &home_dir, &cache_dir, &log_dir, &tmp_dir])
                .map_err(|e| e.to_string())?;
            runner
                .run("mount", &["-o", "noatime,compress=zstd,subvol=@home", p2, &home_dir])
                .map_err(|e| e.to_string())?;
            runner
                .run("mount", &["-o", "noatime,compress=zstd,subvol=@cache", p2, &cache_dir])
                .map_err(|e| e.to_string())?;
            runner
                .run("mount", &["-o", "noatime,compress=zstd,subvol=@log", p2, &log_dir])
                .map_err(|e| e.to_string())?;
            runner
                .run("mount", &["-o", "noatime,compress=zstd,subvol=@tmp", p2, &tmp_dir])
                .map_err(|e| e.to_string())?;
            runner.run("mount", &[p1, &boot_mount]).map_err(|e| e.to_string())?;
        } else {
            runner.run("mount", &[p2, &cfg.mount_root]).map_err(|e| e.to_string())?;
            runner.run("mkdir", &["-p", &boot_mount]).map_err(|e| e.to_string())?;
            runner.run("mount", &[p1, &boot_mount]).map_err(|e| e.to_string())?;
        }
    }

    emit_progress(35, "Installing packages via pacstrap");
    let pkgs = cfg.pacstrap_packages();
    let mut pacstrap_args = vec!["-K", cfg.mount_root.as_str()];
    pacstrap_args.extend(pkgs);
    runner.run("pacstrap", &pacstrap_args).map_err(|e| e.to_string())?;

    if cfg.swap == SwapMode::Swapfile {
        setup_swapfile(runner, cfg)?;
    }

    let fstab = runner.capture("genfstab", &["-U", &cfg.mount_root]).map_err(|e| e.to_string())?;
    if !cfg.dry_run {
        let fstab_path = format!("{}/etc/fstab", cfg.mount_root);
        let mut full_fstab = format!("{fstab}\n");
        if cfg.swap == SwapMode::Swapfile && !full_fstab.contains("/swapfile") {
            full_fstab.push_str("/swapfile none swap defaults 0 0\n");
        }
        fs::write(&fstab_path, full_fstab)
            .map_err(|e| format!("failed to write {fstab_path}: {e}"))?;
    } else {
        println!("[dry-run] write {}/etc/fstab", cfg.mount_root);
    }

    Ok(())
}

fn setup_swapfile(runner: &Runner, cfg: &InstallConfig) -> Result<(), String> {
    let swapfile = format!("{}/swapfile", cfg.mount_root);
    if cfg.filesystem == FilesystemType::Btrfs {
        runner
            .run("btrfs", &["filesystem", "mkswapfile", "--size", "4g", "--uuid", "clear", &swapfile])
            .map_err(|e| e.to_string())?;
    } else {
        runner
            .run("dd", &["if=/dev/zero", &format!("of={swapfile}"), "bs=1M", "count=4096", "status=progress"])
            .map_err(|e| e.to_string())?;
        runner.run("chmod", &["600", &swapfile]).map_err(|e| e.to_string())?;
        runner.run("mkswap", &[&swapfile]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn configure_target(runner: &Runner, cfg: &InstallConfig, password: &str) -> Result<(), String> {
    section("3/3 Configuring Lanarch Target System");

    let tz_link = format!("/usr/share/zoneinfo/{}", cfg.timezone);
    chroot(runner, &cfg.mount_root, &["ln", "-sf", &tz_link, "/etc/localtime"])?;
    chroot(runner, &cfg.mount_root, &["hwclock", "--systohc"])?;

    enable_locale(cfg)?;
    chroot(runner, &cfg.mount_root, &["locale-gen"])?;

    write_target_file(cfg, "/etc/hostname", &format!("{}\n", cfg.hostname))?;
    write_target_file(cfg, "/etc/locale.conf", &format!("LANG={}\n", cfg.locale))?;
    write_target_file(cfg, "/etc/vconsole.conf", &format!("KEYMAP={}\n", cfg.keymap))?;
    write_target_file(cfg, "/etc/lanarch-edition", &format!("{}\n", cfg.edition.id()))?;
    write_target_file(cfg, "/etc/lanarch-kernel", &format!("{}\n", cfg.kernel.id()))?;
    write_target_file(cfg, "/etc/lanarch-gpu", &format!("{}\n", cfg.gpu.id()))?;
    write_target_file(
        cfg,
        "/etc/os-release",
        &format!(
            "NAME=\"Lanarch Linux\"\nPRETTY_NAME=\"Lanarch Linux {} ({}, {})\"\nID=lanarch\nID_LIKE=arch\nBUILD_ID=rolling\n",
            cfg.edition.display_name(),
            cfg.kernel.display_name(),
            cfg.gpu.display_name()
        ),
    )?;

    // Configure Garuda-style pacman tweaks (Color, ILoveCandy, ParallelDownloads, optional multilib).
    configure_pacman_conf(cfg)?;

    // Configure ZRAM if selected.
    if cfg.swap == SwapMode::Zram {
        write_target_file(
            cfg,
            "/etc/systemd/zram-generator.conf",
            "[zram0]\nzram-size = ram / 2\ncompression-algorithm = zstd\nswap-priority = 100\n",
        )?;
    }

    // Enable sudo access for wheel group members.
    if cfg.dry_run {
        println!("[dry-run] write {}/etc/sudoers.d/wheel (mode 0440)", cfg.mount_root);
    } else {
        let sudoers_dir = format!("{}/etc/sudoers.d", cfg.mount_root);
        fs::create_dir_all(&sudoers_dir).map_err(|e| e.to_string())?;
        let wheel_path = format!("{sudoers_dir}/wheel");
        fs::write(&wheel_path, "%wheel ALL=(ALL:ALL) ALL\n").map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&wheel_path, fs::Permissions::from_mode(0o440))
                .map_err(|e| e.to_string())?;
        }
    }

    // Apply edition-specific Lunar presets from `/usr/share/lanarch/presets/<edition>` before useradd.
    apply_edition_presets(runner, cfg)?;

    // Copy installed Lanarch & Lunar tools into the target system.
    for bin in ["lanarchctl", "lanarchd", "lunar-toolbox", "lunar-install"] {
        let src = format!("/usr/local/bin/{bin}");
        let dst = format!("{}/usr/local/bin/{bin}", cfg.mount_root);
        if cfg.dry_run || Path::new(&src).exists() {
            runner.run("install", &["-Dm755", &src, &dst]).map_err(|e| e.to_string())?;
        }
    }
    let compat_link = format!("{}/usr/local/bin/lanarch-install", cfg.mount_root);
    if cfg.dry_run {
        println!("[dry-run] ln -sf lunar-install {compat_link}");
    } else {
        #[cfg(unix)]
        {
            if Path::new(&compat_link).exists() || fs::symlink_metadata(&compat_link).is_ok() {
                let _ = fs::remove_file(&compat_link);
            }
            let _ = std::os::unix::fs::symlink("lunar-install", &compat_link);
        }
    }

    if !cfg.edition.is_headless() {
        for (src, dst_rel, mode) in [
            (
                "/usr/local/bin/lunar-toolbox-gui",
                "/usr/local/bin/lunar-toolbox-gui",
                "755",
            ),
            (
                "/usr/local/bin/lunar-install-gui",
                "/usr/local/bin/lunar-install-gui",
                "755",
            ),
            (
                "/usr/share/applications/lunar-toolbox.desktop",
                "/usr/share/applications/lunar-toolbox.desktop",
                "644",
            ),
            (
                "/usr/share/applications/lunar-install.desktop",
                "/usr/share/applications/lunar-install.desktop",
                "644",
            ),
            (
                "/usr/share/polkit-1/actions/org.lanarch.lunartoolbox.policy",
                "/usr/share/polkit-1/actions/org.lanarch.lunartoolbox.policy",
                "644",
            ),
            (
                "/usr/share/polkit-1/actions/org.lanarch.lunarinstall.policy",
                "/usr/share/polkit-1/actions/org.lanarch.lunarinstall.policy",
                "644",
            ),
            (
                "/usr/share/backgrounds/lanarch-lunar.png",
                "/usr/share/backgrounds/lanarch-lunar.png",
                "644",
            ),
        ] {
            let dst = format!("{}{}", cfg.mount_root, dst_rel);
            if cfg.dry_run || Path::new(src).exists() {
                let mode_flag = format!("-Dm{mode}");
                runner.run("install", &[&mode_flag, src, &dst]).map_err(|e| e.to_string())?;
            }
        }
    }

    let unit_content = fs::read_to_string("/etc/systemd/system/lanarchd.service")
        .unwrap_or_else(|_| LANARCHD_UNIT_FALLBACK.to_string());
    write_target_file(cfg, "/etc/systemd/system/lanarchd.service", &unit_content)?;

    emit_progress(80, "Enabling systemd services & creating user");
    chroot(runner, &cfg.mount_root, &["systemctl", "enable", "NetworkManager"])?;
    chroot(runner, &cfg.mount_root, &["systemctl", "enable", "sshd.service"])?;
    chroot(runner, &cfg.mount_root, &["systemctl", "enable", "lanarchd.service"])?;
    if cfg.filesystem == FilesystemType::Btrfs {
        chroot(runner, &cfg.mount_root, &["systemctl", "enable", "grub-btrfsd.service"])?;
    }
    if cfg.enable_fstrim {
        chroot(runner, &cfg.mount_root, &["systemctl", "enable", "fstrim.timer"])?;
    }
    if cfg.enable_firewall {
        chroot(runner, &cfg.mount_root, &["systemctl", "enable", "ufw.service"])?;
    }
    if cfg.gpu == GpuProfile::Nvidia {
        write_target_file(
            cfg,
            "/etc/modprobe.d/lanarch-nvidia.conf",
            "options nvidia_drm modeset=1 fbdev=1\n",
        )?;
        enable_grub_nvidia_kargs(cfg)?;
        if !cfg.edition.is_headless() {
            chroot(
                runner,
                &cfg.mount_root,
                &["systemctl", "enable", "switcheroo-control.service"],
            )?;
        }
    }
    if let Some(dm_service) = cfg.edition.display_manager_service() {
        chroot(runner, &cfg.mount_root, &["systemctl", "enable", dm_service])?;
    }
    chroot(
        runner,
        &cfg.mount_root,
        &["systemctl", "set-default", cfg.edition.default_target()],
    )?;

    chroot(
        runner,
        &cfg.mount_root,
        &[
            "useradd",
            "-m",
            "-G",
            "wheel",
            "-s",
            cfg.shell.bin_path(),
            &cfg.username,
        ],
    )?;
    let chpasswd_input = format!("root:{password}\n{}:{password}\n", cfg.username);
    runner
        .run_with_stdin("arch-chroot", &[&cfg.mount_root, "chpasswd"], &chpasswd_input)
        .map_err(|e| e.to_string())?;

    emit_progress(90, "Installing GRUB bootloader");
    match cfg.boot_mode {
        BootMode::Uefi => {
            let efi_dir = if cfg.mode == InstallMode::Manual
                && Path::new(&format!("{}/boot/efi", cfg.mount_root)).is_dir()
                && !Path::new(&format!("{}/boot/EFI", cfg.mount_root)).exists()
            {
                "/boot/efi"
            } else {
                "/boot"
            };
            chroot(
                runner,
                &cfg.mount_root,
                &[
                    "grub-install",
                    "--target=x86_64-efi",
                    &format!("--efi-directory={efi_dir}"),
                    "--bootloader-id=Lanarch",
                ],
            )?;
        }
        BootMode::Bios => {
            chroot(
                runner,
                &cfg.mount_root,
                &["grub-install", "--target=i386-pc", &cfg.disk],
            )?;
        }
    }
    chroot(
        runner,
        &cfg.mount_root,
        &["grub-mkconfig", "-o", "/boot/grub/grub.cfg"],
    )?;

    Ok(())
}

fn configure_pacman_conf(cfg: &InstallConfig) -> Result<(), String> {
    let pacman_path = format!("{}/etc/pacman.conf", cfg.mount_root);
    if cfg.dry_run {
        println!(
            "[dry-run] configure Garuda-style Color/ILoveCandy/ParallelDownloads (multilib={}) in {pacman_path}",
            cfg.enable_multilib
        );
        return Ok(());
    }
    let raw = fs::read_to_string(&pacman_path).unwrap_or_default();
    let updated = patch_pacman_conf_str(&raw, cfg.enable_multilib);
    fs::write(&pacman_path, updated).map_err(|e| format!("failed to write {pacman_path}: {e}"))
}

fn patch_pacman_conf_str(raw: &str, enable_multilib: bool) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut seen_candy = raw.contains("ILoveCandy");
    let mut in_commented_multilib = false;

    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed == "#Color" || trimmed == "Color" {
            lines.push("Color".to_string());
            if !seen_candy {
                lines.push("ILoveCandy".to_string());
                seen_candy = true;
            }
            continue;
        }
        if trimmed.starts_with("#ParallelDownloads") || trimmed.starts_with("ParallelDownloads") {
            lines.push("ParallelDownloads = 5".to_string());
            continue;
        }
        if enable_multilib && trimmed == "#[multilib]" {
            in_commented_multilib = true;
            lines.push("[multilib]".to_string());
            continue;
        }
        if in_commented_multilib {
            if trimmed == "#Include = /etc/pacman.d/mirrorlist" {
                lines.push("Include = /etc/pacman.d/mirrorlist".to_string());
                in_commented_multilib = false;
                continue;
            }
            in_commented_multilib = false;
        }
        lines.push(line.to_string());
    }
    format!("{}\n", lines.join("\n"))
}

fn apply_edition_presets(runner: &Runner, cfg: &InstallConfig) -> Result<(), String> {
    match cfg.edition {
        DesktopEdition::Hyprland => {
            let preset_skel = "/usr/share/lanarch/presets/hyprland/skel";
            if cfg.dry_run || Path::new(preset_skel).exists() {
                copy_live_tree(runner, cfg, preset_skel, "/etc/skel")?;
            }
            if cfg.gpu == GpuProfile::Nvidia {
                let hypr_conf = format!("{}/etc/skel/.config/hypr/hyprland.conf", cfg.mount_root);
                if cfg.dry_run {
                    println!("[dry-run] append NVIDIA Wayland defaults to {hypr_conf}");
                } else if Path::new(&hypr_conf).exists() {
                    let mut content = fs::read_to_string(&hypr_conf).map_err(|e| e.to_string())?;
                    if !content.contains("LIBVA_DRIVER_NAME,nvidia") {
                        content.push_str(
                            "\n# Lanarch NVIDIA / Dual-GPU Wayland defaults\nenv = LIBVA_DRIVER_NAME,nvidia\nenv = NVD_BACKEND,direct\n# Uncomment below only on single-GPU NVIDIA desktops (keep commented on dual-GPU laptops):\n# env = __GLX_VENDOR_LIBRARY_NAME,nvidia\n",
                        );
                        fs::write(&hypr_conf, content).map_err(|e| e.to_string())?;
                    }
                }
            }
        }
        DesktopEdition::Gnome => {
            let preset_dconf = "/usr/share/lanarch/presets/gnome/dconf";
            if cfg.dry_run || Path::new(preset_dconf).exists() {
                copy_live_tree(runner, cfg, preset_dconf, "/etc/dconf")?;
                chroot(runner, &cfg.mount_root, &["dconf", "update"])?;
            }
        }
        DesktopEdition::Xfce | DesktopEdition::ServerXfce => {
            let preset_skel = "/usr/share/lanarch/presets/xfce/skel";
            if cfg.dry_run || Path::new(preset_skel).exists() {
                copy_live_tree(runner, cfg, preset_skel, "/etc/skel")?;
            }
            let preset_lightdm = "/usr/share/lanarch/presets/xfce/lightdm";
            if cfg.dry_run || Path::new(preset_lightdm).exists() {
                copy_live_tree(runner, cfg, preset_lightdm, "/etc/lightdm")?;
            } else {
                write_target_file(
                    cfg,
                    "/etc/lightdm/lightdm.conf.d/50-lanarch-greeter.conf",
                    "[Seat:*]\ngreeter-session=lightdm-gtk-greeter\nuser-session=xfce\n",
                )?;
            }
            let xfce_autostart = "/usr/share/lanarch/presets/xfce/autostart/lanarch-xfce-lunar.desktop";
            if cfg.dry_run || Path::new(xfce_autostart).exists() {
                let dst = format!("{}/etc/xdg/autostart/lanarch-xfce-lunar.desktop", cfg.mount_root);
                runner.run("install", &["-Dm644", xfce_autostart, &dst]).map_err(|e| e.to_string())?;
            }
            let xfce_apply = "/usr/share/lanarch/presets/xfce/bin/lanarch-xfce-lunar-apply";
            if cfg.dry_run || Path::new(xfce_apply).exists() {
                let dst = format!("{}/usr/local/bin/lanarch-xfce-lunar-apply", cfg.mount_root);
                runner.run("install", &["-Dm755", xfce_apply, &dst]).map_err(|e| e.to_string())?;
            }
        }
        DesktopEdition::Server => {}
    }
    Ok(())
}

pub fn detect_disks() -> Vec<DiskInfo> {
    let Ok(output) = Command::new("lsblk")
        .args(["-dnpo", "NAME,SIZE,MODEL,TYPE"])
        .output()
    else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    parse_lsblk_disks(&String::from_utf8_lossy(&output.stdout))
}

fn parse_lsblk_disks(raw: &str) -> Vec<DiskInfo> {
    let mut disks = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split_whitespace().collect();
        if parts.len() < 3 {
            continue;
        }
        let dev_type = parts.last().copied().unwrap_or("");
        if dev_type != "disk" {
            continue;
        }
        let path = parts[0].to_string();
        let size = parts[1].to_string();
        let model = if parts.len() > 3 {
            parts[2..parts.len() - 1].join(" ")
        } else {
            "Block Disk".to_string()
        };
        disks.push(DiskInfo { path, size, model });
    }
    disks
}

fn render_disks_json(disks: &[DiskInfo]) -> String {
    let items: Vec<String> = disks
        .iter()
        .map(|d| {
            format!(
                "  {{\"path\": \"{}\", \"size\": \"{}\", \"model\": \"{}\"}}",
                json_escape(&d.path),
                json_escape(&d.size),
                json_escape(&d.model)
            )
        })
        .collect();
    format!("[\n{}\n]", items.join(",\n"))
}

fn render_info_json(default_boot: BootMode) -> String {
    let iso_flavor = read_current_iso_flavor();
    let iso_id = iso_flavor.map(IsoFlavor::id).unwrap_or("custom");
    let iso_name = iso_flavor
        .map(IsoFlavor::display_name)
        .unwrap_or("Lanarch Live / Host");
    let default_ed = iso_flavor
        .map(IsoFlavor::default_install_edition)
        .or_else(read_current_edition)
        .unwrap_or(DesktopEdition::Hyprland);
    let default_gpu = iso_flavor
        .map(IsoFlavor::gpu_profile)
        .or_else(read_current_gpu)
        .unwrap_or(GpuProfile::AmdIntel);
    let default_kernel = read_current_kernel().unwrap_or(KernelFlavor::Linux);
    let default_shell = if default_ed.is_headless() {
        "bash"
    } else {
        "fish"
    };
    let boot = match default_boot {
        BootMode::Uefi => "uefi",
        BootMode::Bios => "bios",
    };

    format!(
        "{{\n  \"iso_id\": \"{}\",\n  \"iso_name\": \"{}\",\n  \"default_edition\": \"{}\",\n  \"default_kernel\": \"{}\",\n  \"default_gpu\": \"{}\",\n  \"default_shell\": \"{}\",\n  \"boot_mode\": \"{}\",\n  \"is_server_iso\": {}\n}}",
        json_escape(iso_id),
        json_escape(iso_name),
        json_escape(default_ed.id()),
        json_escape(default_kernel.id()),
        json_escape(default_gpu.id()),
        default_shell,
        boot,
        matches!(iso_flavor, Some(IsoFlavor::Server | IsoFlavor::ServerXfce))
    )
}

fn render_preflight_json(default_boot: BootMode) -> String {
    let metrics = collect_metrics();
    let disks = detect_disks();
    let ram_mib = kb_to_mib(metrics.mem_total_kb);
    let firmware = match default_boot {
        BootMode::Uefi => "UEFI",
        BootMode::Bios => "BIOS / Legacy",
    };
    let net_up = fs::read_dir("/sys/class/net")
        .ok()
        .map(|entries| {
            entries.flatten().any(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                name != "lo"
                    && fs::read_to_string(e.path().join("operstate"))
                        .map(|s| s.trim() == "up")
                        .unwrap_or(false)
            })
        })
        .unwrap_or(false);

    format!(
        "{{\n  \"ram_mib\": {},\n  \"ram_ok\": {},\n  \"disk_count\": {},\n  \"firmware\": \"{}\",\n  \"network_up\": {}\n}}",
        ram_mib,
        ram_mib >= 1024,
        disks.len(),
        firmware,
        net_up
    )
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

fn enable_locale(cfg: &InstallConfig) -> Result<(), String> {
    let locale_gen_path = format!("{}/etc/locale.gen", cfg.mount_root);
    if cfg.dry_run {
        println!("[dry-run] enable `{}` in {locale_gen_path}", cfg.locale);
        return Ok(());
    }

    let raw = fs::read_to_string(&locale_gen_path).unwrap_or_default();
    let updated = uncomment_locale_line(&raw, &cfg.locale);
    fs::write(&locale_gen_path, updated)
        .map_err(|e| format!("failed to write {locale_gen_path}: {e}"))
}

fn uncomment_locale_line(raw: &str, locale: &str) -> String {
    let target_prefix = format!("#{locale}");
    let mut found = false;
    let mut lines: Vec<String> = raw
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            if trimmed.starts_with(locale) {
                found = true;
                line.to_string()
            } else if trimmed.starts_with(&target_prefix) {
                found = true;
                trimmed.trim_start_matches('#').to_string()
            } else {
                line.to_string()
            }
        })
        .collect();

    if !found {
        lines.push(format!("{locale} UTF-8"));
    }
    format!("{}\n", lines.join("\n"))
}

fn copy_live_tree(
    runner: &Runner,
    cfg: &InstallConfig,
    src: &str,
    rel_dst: &str,
) -> Result<(), String> {
    let dst = format!("{}{}", cfg.mount_root, rel_dst);
    if cfg.dry_run || Path::new(src).exists() {
        let src_contents = format!("{src}/.");
        runner.run("mkdir", &["-p", &dst]).map_err(|e| e.to_string())?;
        runner.run("cp", &["-a", &src_contents, &dst]).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn chroot(runner: &Runner, root: &str, cmd: &[&str]) -> Result<(), String> {
    let mut args = Vec::with_capacity(cmd.len() + 1);
    args.push(root);
    args.extend_from_slice(cmd);
    runner.run("arch-chroot", &args).map_err(|e| e.to_string())
}

fn write_target_file(cfg: &InstallConfig, rel_path: &str, content: &str) -> Result<(), String> {
    let full = format!("{}{}", cfg.mount_root, rel_path);
    if cfg.dry_run {
        println!("[dry-run] write {full}");
        return Ok(());
    }
    if let Some(parent) = Path::new(&full).parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    fs::write(&full, content).map_err(|e| format!("failed to write {full}: {e}"))
}

fn enable_grub_nvidia_kargs(cfg: &InstallConfig) -> Result<(), String> {
    let grub_path = format!("{}/etc/default/grub", cfg.mount_root);
    if cfg.dry_run {
        println!("[dry-run] add nvidia_drm.modeset=1 nvidia_drm.fbdev=1 to {grub_path}");
        return Ok(());
    }
    let raw = fs::read_to_string(&grub_path).unwrap_or_default();
    let updated = inject_nvidia_grub_cmdline(&raw);
    fs::write(&grub_path, updated).map_err(|e| format!("failed to write {grub_path}: {e}"))
}

fn inject_nvidia_grub_cmdline(raw: &str) -> String {
    let mut found = false;
    let mut lines: Vec<String> = raw
        .lines()
        .map(|line| {
            if let Some(rest) = line.strip_prefix("GRUB_CMDLINE_LINUX_DEFAULT=\"") {
                found = true;
                let inner = rest.trim_end_matches('"');
                let mut extras = String::new();
                if !inner.contains("nvidia_drm.modeset=1") {
                    extras.push_str(" nvidia_drm.modeset=1");
                }
                if !inner.contains("nvidia_drm.fbdev=1") {
                    extras.push_str(" nvidia_drm.fbdev=1");
                }
                format!(
                    "GRUB_CMDLINE_LINUX_DEFAULT=\"{}{}\"",
                    inner.trim_end(),
                    extras
                )
            } else {
                line.to_string()
            }
        })
        .collect();
    if !found {
        lines.push("GRUB_CMDLINE_LINUX_DEFAULT=\"loglevel=3 quiet nvidia_drm.modeset=1 nvidia_drm.fbdev=1\"".to_string());
    }
    format!("{}\n", lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uncomments_target_locale_or_appends() {
        let sample = "#en_US.UTF-8 UTF-8\n#id_ID.UTF-8 UTF-8\n";
        let out = uncomment_locale_line(sample, "en_US.UTF-8");
        assert!(out.contains("\nen_US.UTF-8 UTF-8\n") || out.starts_with("en_US.UTF-8 UTF-8\n"));
        assert!(out.contains("#id_ID.UTF-8 UTF-8"));

        let custom = uncomment_locale_line(sample, "ja_JP.UTF-8");
        assert!(custom.contains("ja_JP.UTF-8 UTF-8"));
    }

    #[test]
    fn patches_pacman_conf_with_candy_and_multilib() {
        let sample = "#Color\n#ParallelDownloads = 5\n#[multilib]\n#Include = /etc/pacman.d/mirrorlist\n";
        let patched = patch_pacman_conf_str(sample, true);
        assert!(patched.contains("\nILoveCandy\n"));
        assert!(patched.contains("Color\n"));
        assert!(patched.contains("ParallelDownloads = 5\n"));
        assert!(patched.contains("\n[multilib]\nInclude = /etc/pacman.d/mirrorlist\n"));
    }

    #[test]
    fn injects_nvidia_drm_kargs_into_grub_default() {
        let grub = "GRUB_DEFAULT=0\nGRUB_CMDLINE_LINUX_DEFAULT=\"loglevel=3 quiet\"\n";
        let updated = inject_nvidia_grub_cmdline(grub);
        assert!(updated.contains("nvidia_drm.modeset=1"));
        assert!(updated.contains("nvidia_drm.fbdev=1"));
        assert!(updated.contains("loglevel=3 quiet"));
    }

    #[test]
    fn parses_lsblk_disks_cleanly() {
        let sample = "/dev/nvme0n1 953.9G Samsung SSD 980 PRO disk\n/dev/nvme0n1p1 512M part\n/dev/sda 50G QEMU HARDDISK disk\n";
        let disks = parse_lsblk_disks(sample);
        assert_eq!(disks.len(), 2);
        assert_eq!(disks[0].path, "/dev/nvme0n1");
        assert_eq!(disks[0].model, "Samsung SSD 980 PRO");
        assert_eq!(disks[1].path, "/dev/sda");
    }
}
