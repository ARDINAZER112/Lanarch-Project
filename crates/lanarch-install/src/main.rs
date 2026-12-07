//! `lanarch-install` — Guided Arch/Lanarch disk installer written in Rust.

mod plan;

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use lanarch_core::exec::{command_exists, Runner};
use lanarch_core::info::{
    read_current_edition, read_current_gpu, read_current_kernel, DesktopEdition, GpuProfile,
    KernelFlavor,
};
use lanarch_core::ui::{confirm, print_banner, print_kv, section};
use plan::{BootMode, InstallConfig};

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

fn main() -> ExitCode {
    let cfg = match parse_args(env::args().skip(1)) {
        Ok(Some(c)) => c,
        Ok(None) => return ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lanarch-install error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(err) = execute_install(&cfg) {
        eprintln!("lanarch-install failed: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn parse_args<I>(mut args: I) -> Result<Option<InstallConfig>, String>
where
    I: Iterator<Item = String>,
{
    let default_mode = if Path::new("/sys/firmware/efi/efivars").exists() {
        BootMode::Uefi
    } else {
        BootMode::Bios
    };

    let mut cfg = InstallConfig {
        disk: String::new(),
        hostname: "lanarch".into(),
        username: "lanarch".into(),
        password: None,
        timezone: "UTC".into(),
        locale: "en_US.UTF-8".into(),
        edition: read_current_edition().unwrap_or(DesktopEdition::Hyprland),
        kernel: read_current_kernel().unwrap_or(KernelFlavor::Linux),
        gpu: read_current_gpu().unwrap_or(GpuProfile::AmdIntel),
        boot_mode: default_mode,
        mount_root: "/mnt".into(),
        dry_run: false,
        assume_yes: false,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                print_help();
                return Ok(None);
            }
            "--disk" => cfg.disk = next_value(&mut args, "--disk")?,
            "--hostname" => cfg.hostname = next_value(&mut args, "--hostname")?,
            "--username" => cfg.username = next_value(&mut args, "--username")?,
            "--password" => cfg.password = Some(next_value(&mut args, "--password")?),
            "--timezone" => cfg.timezone = next_value(&mut args, "--timezone")?,
            "--locale" => cfg.locale = next_value(&mut args, "--locale")?,
            "--edition" => {
                let raw = next_value(&mut args, "--edition")?;
                cfg.edition = DesktopEdition::parse(&raw).ok_or_else(|| {
                    format!("unknown edition `{raw}` (expected `hyprland`, `gnome`, `server`, or `server-xfce`)")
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
            "--dry-run" => cfg.dry_run = true,
            "--yes" => cfg.assume_yes = true,
            other => return Err(format!("unknown flag `{other}`. Run with `--help`.")),
        }
    }

    cfg.validate()?;
    Ok(Some(cfg))
}

fn next_value<I>(args: &mut I, flag: &str) -> Result<String, String>
where
    I: Iterator<Item = String>,
{
    args.next()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn print_help() {
    print_banner();
    println!("USAGE:");
    println!("  lanarch-install --disk /dev/sdX [OPTIONS]\n");
    println!("OPTIONS:");
    println!("  --disk PATH        Target block device (e.g. /dev/sda, /dev/nvme0n1)");
    println!("  --hostname NAME    System hostname (default: lanarch)");
    println!("  --username USER    Primary sudo user (default: lanarch)");
    println!("  --password PASS    Password for user & root (prompted if omitted)");
    println!("  --timezone TZ      IANA timezone (default: UTC, e.g. Asia/Jakarta)");
    println!("  --locale LOCALE    Locale (default: en_US.UTF-8)");
    println!("  --edition NAME     Edition: hyprland | gnome | server | server-xfce (auto-detected)");
    println!("  --kernel NAME      Kernel flavor: linux | zen (auto-detected)");
    println!("  --gpu NAME         GPU profile: amd-intel | nvidia (auto-detected)");
    println!("  --uefi | --bios    Force UEFI or BIOS GRUB layout (auto-detected)");
    println!("  --dry-run          Print every installation step without modifying disks");
    println!("  --yes              Skip interactive destructive-write confirmation");
}

fn execute_install(cfg: &InstallConfig) -> Result<(), String> {
    print_banner();
    let (p1, p2) = cfg.partitions();
    let runner = Runner::new(cfg.dry_run);

    section("Installation Plan");
    print_kv("Target Disk:", &cfg.disk);
    print_kv("Edition:", cfg.edition.display_name());
    print_kv("Kernel:", cfg.kernel.display_name());
    print_kv("GPU Profile:", cfg.gpu.display_name());
    print_kv(
        "Boot Mode:",
        match cfg.boot_mode {
            BootMode::Uefi => "UEFI (GPT: 512M EFI + Root ext4)",
            BootMode::Bios => "BIOS (MBR: 512M /boot ext4 + Root ext4)",
        },
    );
    print_kv("Part 1 / Part 2:", &format!("{p1} , {p2}"));
    print_kv("Hostname:", &cfg.hostname);
    print_kv("User:", &cfg.username);
    print_kv("Timezone:", &cfg.timezone);
    print_kv("Locale:", &cfg.locale);
    print_kv("Dry Run:", if cfg.dry_run { "yes" } else { "no" });

    let password = resolve_password(cfg)?;

    if !cfg.dry_run {
        preflight_checks(cfg)?;
        if !cfg.assume_yes {
            let confirmed = confirm(&format!(
                "WARNING: All data on `{}` will be erased. Continue?",
                cfg.disk
            ))
            .map_err(|e| e.to_string())?;
            if !confirmed {
                println!("Installation aborted by user.");
                return Ok(());
            }
        }
    }

    partition_and_format(&runner, cfg, &p1, &p2)?;
    mount_and_bootstrap(&runner, cfg, &p1, &p2)?;
    configure_target(&runner, cfg, &password)?;
    runner.run("umount", &["-R", &cfg.mount_root]).map_err(|e| e.to_string())?;

    section("Done");
    println!("Lanarch installation finished. You may now reboot into your new system.");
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
    if !Path::new(&cfg.disk).exists() {
        return Err(format!("block device `{}` does not exist", cfg.disk));
    }
    for tool in ["parted", "mkfs.ext4", "mount", "pacstrap", "genfstab", "arch-chroot"] {
        if !command_exists(tool) {
            return Err(format!("required installer tool `{tool}` not found in PATH"));
        }
    }
    Ok(())
}

fn partition_and_format(
    runner: &Runner,
    cfg: &InstallConfig,
    p1: &str,
    p2: &str,
) -> Result<(), String> {
    section("1/3 Partitioning & Formatting");

    match cfg.boot_mode {
        BootMode::Uefi => {
            runner.run("parted", &["-s", &cfg.disk, "mklabel", "gpt"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "mkpart", "ESP", "fat32", "1MiB", "513MiB"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "set", "1", "esp", "on"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "mkpart", "LANARCH_ROOT", "ext4", "513MiB", "100%"]).map_err(|e| e.to_string())?;
            runner.run("mkfs.fat", &["-F32", p1]).map_err(|e| e.to_string())?;
            runner.run("mkfs.ext4", &["-F", "-L", "LANARCH", p2]).map_err(|e| e.to_string())?;
        }
        BootMode::Bios => {
            runner.run("parted", &["-s", &cfg.disk, "mklabel", "msdos"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "mkpart", "primary", "ext4", "1MiB", "513MiB"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "set", "1", "boot", "on"]).map_err(|e| e.to_string())?;
            runner.run("parted", &["-s", &cfg.disk, "mkpart", "primary", "ext4", "513MiB", "100%"]).map_err(|e| e.to_string())?;
            runner.run("mkfs.ext4", &["-F", "-L", "LANARCH_BOOT", p1]).map_err(|e| e.to_string())?;
            runner.run("mkfs.ext4", &["-F", "-L", "LANARCH", p2]).map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

fn mount_and_bootstrap(
    runner: &Runner,
    cfg: &InstallConfig,
    p1: &str,
    p2: &str,
) -> Result<(), String> {
    section("2/3 Mounting & Installing Base System (pacstrap)");
    let boot_mount = format!("{}/boot", cfg.mount_root);

    runner.run("mount", &[p2, &cfg.mount_root]).map_err(|e| e.to_string())?;
    runner.run("mkdir", &["-p", &boot_mount]).map_err(|e| e.to_string())?;
    runner.run("mount", &[p1, &boot_mount]).map_err(|e| e.to_string())?;

    let pkgs = cfg.pacstrap_packages();
    let mut pacstrap_args = vec!["-K", cfg.mount_root.as_str()];
    pacstrap_args.extend(pkgs);
    runner.run("pacstrap", &pacstrap_args).map_err(|e| e.to_string())?;

    let fstab = runner.capture("genfstab", &["-U", &cfg.mount_root]).map_err(|e| e.to_string())?;
    if !cfg.dry_run {
        let fstab_path = format!("{}/etc/fstab", cfg.mount_root);
        fs::write(&fstab_path, format!("{fstab}\n"))
            .map_err(|e| format!("failed to write {fstab_path}: {e}"))?;
    } else {
        println!("[dry-run] write {}/etc/fstab", cfg.mount_root);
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
    write_target_file(
        cfg,
        "/etc/locale.conf",
        &format!("LANG={}\n", cfg.locale),
    )?;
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

    // Copy /etc/skel and edition-specific desktop configs before creating the user.
    copy_live_tree(runner, cfg, "/etc/skel", "/etc/skel")?;
    if cfg.edition == DesktopEdition::Gnome {
        copy_live_tree(runner, cfg, "/etc/dconf", "/etc/dconf")?;
        chroot(runner, &cfg.mount_root, &["dconf", "update"])?;
    } else if cfg.edition == DesktopEdition::ServerXfce {
        copy_live_tree(runner, cfg, "/etc/lightdm", "/etc/lightdm")?;
    }

    // Copy installed Lanarch & Lunar Toolbox tools and systemd unit into the target system.
    for bin in ["lanarchctl", "lanarch-install", "lanarchd", "lunar-toolbox"] {
        let src = format!("/usr/local/bin/{bin}");
        let dst = format!("{}/usr/local/bin/{bin}", cfg.mount_root);
        if cfg.dry_run || Path::new(&src).exists() {
            runner.run("install", &["-Dm755", &src, &dst]).map_err(|e| e.to_string())?;
        }
    }
    if !cfg.edition.is_headless() {
        let gui_src = "/usr/local/bin/lunar-toolbox-gui";
        let gui_dst = format!("{}/usr/local/bin/lunar-toolbox-gui", cfg.mount_root);
        if cfg.dry_run || Path::new(gui_src).exists() {
            runner.run("install", &["-Dm755", gui_src, &gui_dst]).map_err(|e| e.to_string())?;
        }
        let desktop_src = "/usr/share/applications/lunar-toolbox.desktop";
        let desktop_dst = format!("{}/usr/share/applications/lunar-toolbox.desktop", cfg.mount_root);
        if cfg.dry_run || Path::new(desktop_src).exists() {
            runner.run("install", &["-Dm644", desktop_src, &desktop_dst]).map_err(|e| e.to_string())?;
        }
        let polkit_src = "/usr/share/polkit-1/actions/org.lanarch.lunartoolbox.policy";
        let polkit_dst = format!(
            "{}/usr/share/polkit-1/actions/org.lanarch.lunartoolbox.policy",
            cfg.mount_root
        );
        if cfg.dry_run || Path::new(polkit_src).exists() {
            runner.run("install", &["-Dm644", polkit_src, &polkit_dst]).map_err(|e| e.to_string())?;
        }
    }
    let unit_content = fs::read_to_string("/etc/systemd/system/lanarchd.service")
        .unwrap_or_else(|_| LANARCHD_UNIT_FALLBACK.to_string());
    write_target_file(cfg, "/etc/systemd/system/lanarchd.service", &unit_content)?;

    chroot(runner, &cfg.mount_root, &["systemctl", "enable", "NetworkManager"])?;
    chroot(runner, &cfg.mount_root, &["systemctl", "enable", "sshd.service"])?;
    chroot(runner, &cfg.mount_root, &["systemctl", "enable", "lanarchd.service"])?;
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

    chroot(runner, &cfg.mount_root, &["useradd", "-m", "-G", "wheel", &cfg.username])?;
    let chpasswd_input = format!("root:{password}\n{}:{password}\n", cfg.username);
    runner
        .run_with_stdin("arch-chroot", &[&cfg.mount_root, "chpasswd"], &chpasswd_input)
        .map_err(|e| e.to_string())?;

    match cfg.boot_mode {
        BootMode::Uefi => {
            chroot(
                runner,
                &cfg.mount_root,
                &[
                    "grub-install",
                    "--target=x86_64-efi",
                    "--efi-directory=/boot",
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
    fn injects_nvidia_drm_kargs_into_grub_default() {
        let grub = "GRUB_DEFAULT=0\nGRUB_CMDLINE_LINUX_DEFAULT=\"loglevel=3 quiet\"\n";
        let updated = inject_nvidia_grub_cmdline(grub);
        assert!(updated.contains("nvidia_drm.modeset=1"));
        assert!(updated.contains("nvidia_drm.fbdev=1"));
        assert!(updated.contains("loglevel=3 quiet"));
    }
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
                format!("GRUB_CMDLINE_LINUX_DEFAULT=\"{}{}\"", inner.trim_end(), extras)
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
