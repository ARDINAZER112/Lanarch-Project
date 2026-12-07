//! LunarInstall Terminal UI (TUI) — Calamares/Garuda-style tabbed workflow in Lunar Theme.

use std::io::{self, IsTerminal, Read, Write};
use std::process::{Command, Stdio};

use lanarch_core::info::{
    read_current_edition, read_current_gpu, read_current_iso_flavor, read_current_kernel,
    DesktopEdition, GpuProfile, IsoFlavor, KernelFlavor,
};

use crate::plan::{BootMode, FilesystemType, InstallConfig, InstallMode, ShellChoice, SwapMode};
use crate::{detect_disks, execute_install, DiskInfo};

const TABS: [&str; 4] = [
    "Profile & Mode",
    "Storage & Swap",
    "System & Tweaks",
    "Review & Install",
];

enum Key {
    Up,
    Down,
    Left,
    Right,
    Tab,
    Enter,
    Char(char),
    Quit,
}

struct TermGuard {
    saved_stty: Option<String>,
}

impl TermGuard {
    fn enter() -> Result<Self, String> {
        let saved = Command::new("stty")
            .arg("-g")
            .stdin(Stdio::inherit())
            .output()
            .ok()
            .filter(|o| o.status.success())
            .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());

        let status = Command::new("stty")
            .args(["-icanon", "-echo", "min", "1", "time", "0"])
            .stdin(Stdio::inherit())
            .status()
            .map_err(|e| format!("failed to enter terminal raw mode (`stty`): {e}"))?;
        if !status.success() {
            return Err("`stty` failed to enter raw mode".into());
        }

        print!("\x1b[?1049h\x1b[?25l");
        let _ = io::stdout().flush();

        Ok(Self { saved_stty: saved })
    }
}

impl Drop for TermGuard {
    fn drop(&mut self) {
        print!("\x1b[?25h\x1b[?1049l\x1b[0m");
        let _ = io::stdout().flush();
        if let Some(ref saved) = self.saved_stty {
            let _ = Command::new("stty")
                .arg(saved)
                .stdin(Stdio::inherit())
                .status();
        } else {
            let _ = Command::new("stty")
                .arg("sane")
                .stdin(Stdio::inherit())
                .status();
        }
    }
}

pub fn run_tui(initial_dry_run: bool, default_boot: BootMode) -> Result<(), String> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(
            "LunarInstall TUI requires an interactive terminal (pass `--disk ...` or `--manual` for CLI mode)."
                .into(),
        );
    }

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

    let mut disks = detect_disks();
    let first_disk = disks
        .first()
        .map(|d| d.path.clone())
        .unwrap_or_else(|| "/dev/sda".to_string());

    let mut cfg = InstallConfig {
        mode: InstallMode::Automatic,
        filesystem: FilesystemType::Btrfs,
        swap: SwapMode::Zram,
        shell: default_shell,
        disk: first_disk,
        hostname: "lanarch".into(),
        username: "lanarch".into(),
        password: Some("lanarch".into()),
        timezone: "UTC".into(),
        locale: "en_US.UTF-8".into(),
        keymap: "us".into(),
        edition: default_edition,
        kernel: read_current_kernel().unwrap_or(KernelFlavor::Linux),
        gpu: default_gpu,
        boot_mode: default_boot,
        mount_root: "/mnt".into(),
        enable_multilib: !default_edition.is_headless(),
        enable_fstrim: true,
        enable_firewall: true,
        dry_run: initial_dry_run,
        assume_yes: false,
    };

    let mut tab_idx: usize = 0;
    let mut row_idx: usize = 0;
    let mut status_msg: Option<String> = None;
    let mut guard = Some(TermGuard::enter()?);

    loop {
        let row_count = tab_row_count(tab_idx);
        if row_idx >= row_count {
            row_idx = row_count.saturating_sub(1);
        }

        render_tui(iso_flavor, &cfg, &disks, tab_idx, row_idx, status_msg.as_deref());
        let Some(key) = read_key()? else {
            continue;
        };
        status_msg = None;

        match key {
            Key::Quit => break,
            Key::Up | Key::Char('k') => {
                row_idx = if row_idx == 0 {
                    row_count - 1
                } else {
                    row_idx - 1
                };
            }
            Key::Down | Key::Char('j') => {
                row_idx = (row_idx + 1) % row_count;
            }
            Key::Tab => {
                tab_idx = (tab_idx + 1) % TABS.len();
                row_idx = 0;
            }
            Key::Char('1') => {
                tab_idx = 0;
                row_idx = 0;
            }
            Key::Char('2') => {
                tab_idx = 1;
                row_idx = 0;
            }
            Key::Char('3') => {
                tab_idx = 2;
                row_idx = 0;
            }
            Key::Char('4') => {
                tab_idx = 3;
                row_idx = 0;
            }
            Key::Left | Key::Char('h') => {
                if !cycle_row(&mut cfg, &disks, tab_idx, row_idx, false) {
                    tab_idx = if tab_idx == 0 {
                        TABS.len() - 1
                    } else {
                        tab_idx - 1
                    };
                    row_idx = 0;
                }
            }
            Key::Right | Key::Char('l') => {
                if !cycle_row(&mut cfg, &disks, tab_idx, row_idx, true) {
                    tab_idx = (tab_idx + 1) % TABS.len();
                    row_idx = 0;
                }
            }
            Key::Char('d') | Key::Char('D') => {
                cfg.dry_run = !cfg.dry_run;
                status_msg = Some(if cfg.dry_run {
                    "Dry-run enabled (no disk changes will be written).".into()
                } else {
                    "Live mode enabled.".into()
                });
            }
            Key::Char('r') | Key::Char('R') => {
                disks = detect_disks();
                if let Some(first) = disks.first() {
                    if !disks.iter().any(|d| d.path == cfg.disk) {
                        cfg.disk = first.path.clone();
                    }
                }
                status_msg = Some(format!("Detected {} disk(s).", disks.len()));
            }
            Key::Enter | Key::Char(' ') => match (tab_idx, row_idx) {
                (0, 0..=4) | (1, 0..=2) | (2, 6..=8) => {
                    cycle_row(&mut cfg, &disks, tab_idx, row_idx, true);
                }
                (1, 3 | 4) | (2, 0..=5) => {
                    drop(guard.take());
                    status_msg = Some(edit_field_in_cooked(&mut cfg, &disks, tab_idx, row_idx));
                    guard = Some(TermGuard::enter()?);
                }
                (1, 5) => {
                    drop(guard.take());
                    status_msg = Some(open_manual_shell(&cfg.mount_root));
                    disks = detect_disks();
                    guard = Some(TermGuard::enter()?);
                }
                (3, 0) => {
                    drop(guard.take());
                    status_msg = Some(run_install_from_tui(&cfg));
                    guard = Some(TermGuard::enter()?);
                }
                (3, 1) => {
                    drop(guard.take());
                    status_msg = Some(open_manual_shell(&cfg.mount_root));
                    disks = detect_disks();
                    guard = Some(TermGuard::enter()?);
                }
                _ => {}
            },
            Key::Char(_) => {}
        }
    }

    drop(guard.take());
    Ok(())
}

fn tab_row_count(tab: usize) -> usize {
    match tab {
        0 => 5,
        1 => 6,
        2 => 9,
        _ => 2,
    }
}

fn cycle_row(
    cfg: &mut InstallConfig,
    disks: &[DiskInfo],
    tab: usize,
    row: usize,
    forward: bool,
) -> bool {
    match (tab, row) {
        (0, 0) => {
            cfg.mode = match cfg.mode {
                InstallMode::Automatic => InstallMode::Manual,
                InstallMode::Manual => InstallMode::Automatic,
            };
            true
        }
        (0, 1) => {
            let all = DesktopEdition::ALL;
            let idx = all.iter().position(|e| *e == cfg.edition).unwrap_or(0);
            let next = if forward {
                (idx + 1) % all.len()
            } else if idx == 0 {
                all.len() - 1
            } else {
                idx - 1
            };
            cfg.edition = all[next];
            true
        }
        (0, 2) => {
            cfg.kernel = match cfg.kernel {
                KernelFlavor::Linux => KernelFlavor::Zen,
                KernelFlavor::Zen => KernelFlavor::Linux,
            };
            true
        }
        (0, 3) => {
            cfg.gpu = match cfg.gpu {
                GpuProfile::AmdIntel => GpuProfile::Nvidia,
                GpuProfile::Nvidia => GpuProfile::AmdIntel,
            };
            true
        }
        (0, 4) => {
            let all = [ShellChoice::Fish, ShellChoice::Zsh, ShellChoice::Bash];
            let idx = all.iter().position(|s| *s == cfg.shell).unwrap_or(0);
            let next = if forward {
                (idx + 1) % all.len()
            } else if idx == 0 {
                all.len() - 1
            } else {
                idx - 1
            };
            cfg.shell = all[next];
            true
        }
        (1, 0) => {
            cfg.boot_mode = match cfg.boot_mode {
                BootMode::Uefi => BootMode::Bios,
                BootMode::Bios => BootMode::Uefi,
            };
            true
        }
        (1, 1) => {
            cfg.filesystem = match cfg.filesystem {
                FilesystemType::Btrfs => FilesystemType::Ext4,
                FilesystemType::Ext4 => FilesystemType::Btrfs,
            };
            true
        }
        (1, 2) => {
            let all = [SwapMode::Zram, SwapMode::Swapfile, SwapMode::None];
            let idx = all.iter().position(|s| *s == cfg.swap).unwrap_or(0);
            let next = if forward {
                (idx + 1) % all.len()
            } else if idx == 0 {
                all.len() - 1
            } else {
                idx - 1
            };
            cfg.swap = all[next];
            true
        }
        (1, 3) if !disks.is_empty() => {
            let idx = disks.iter().position(|d| d.path == cfg.disk).unwrap_or(0);
            let next = if forward {
                (idx + 1) % disks.len()
            } else if idx == 0 {
                disks.len() - 1
            } else {
                idx - 1
            };
            cfg.disk = disks[next].path.clone();
            true
        }
        (2, 6) => {
            cfg.enable_multilib = !cfg.enable_multilib;
            true
        }
        (2, 7) => {
            cfg.enable_fstrim = !cfg.enable_fstrim;
            true
        }
        (2, 8) => {
            cfg.enable_firewall = !cfg.enable_firewall;
            true
        }
        _ => false,
    }
}

fn edit_field_in_cooked(
    cfg: &mut InstallConfig,
    disks: &[DiskInfo],
    tab: usize,
    row: usize,
) -> String {
    println!("\x1b[38;5;141m============================================================\x1b[0m");
    println!("\x1b[1;36m  ☾ LunarInstall\x1b[0m  ::  Edit Field");
    println!("\x1b[38;5;141m============================================================\x1b[0m\n");

    let res = match (tab, row) {
        (1, 3) => {
            if !disks.is_empty() {
                println!("Detected disks:");
                for d in disks {
                    println!("  - {} ({}, {})", d.path, d.size, d.model);
                }
                println!();
            }
            prompt_field("Target Disk", &mut cfg.disk)
        }
        (1, 4) => prompt_field("Mount Root (Manual mode)", &mut cfg.mount_root),
        (2, 0) => prompt_field("Hostname", &mut cfg.hostname),
        (2, 1) => prompt_field("Username", &mut cfg.username),
        (2, 2) => {
            let mut pw = cfg.password.clone().unwrap_or_else(|| "lanarch".to_string());
            let msg = prompt_field("User & Root Password", &mut pw);
            cfg.password = Some(pw);
            msg
        }
        (2, 3) => prompt_field("Timezone (e.g. Asia/Jakarta, UTC)", &mut cfg.timezone),
        (2, 4) => prompt_field("Locale (e.g. en_US.UTF-8, id_ID.UTF-8)", &mut cfg.locale),
        (2, 5) => prompt_field("Console Keymap (e.g. us, uk, de)", &mut cfg.keymap),
        _ => "No edit performed.".to_string(),
    };

    if let Err(err) = cfg.validate() {
        format!("Warning: {err}")
    } else {
        res
    }
}

fn prompt_field(label: &str, field: &mut String) -> String {
    print!("{label} [{field}]: ");
    let _ = io::stdout().flush();
    let mut input = String::new();
    if io::stdin().read_line(&mut input).is_ok() {
        let trimmed = input.trim().to_string();
        if !trimmed.is_empty() {
            *field = trimmed;
            return format!("Updated {label}.");
        }
    }
    format!("Kept existing {label}.")
}

fn open_manual_shell(mount_root: &str) -> String {
    println!("\x1b[38;5;141m============================================================\x1b[0m");
    println!("\x1b[1;36m  ☾ LunarInstall\x1b[0m  ::  Manual Partitioning Shell");
    println!("\x1b[38;5;141m============================================================\x1b[0m");
    println!("  Tips for manual setup:");
    println!("    1. Partition disk  : cfdisk /dev/sdX  (or parted /dev/sdX)");
    println!("    2. Format root/EFI : mkfs.btrfs -f /dev/sdX2 && mkfs.fat -F32 /dev/sdX1");
    println!("    3. Mount to {mount_root:<6} : mount /dev/sdX2 {mount_root} && mount --mkdir /dev/sdX1 {mount_root}/boot");
    println!("    4. Exit shell      : type `exit` to return to LunarInstall and set Mode = Manual\n");

    let status = Command::new("bash").status();
    match status {
        Ok(s) if s.success() => "Returned from manual partitioning shell.".into(),
        Ok(s) => format!("Shell exited with {s}."),
        Err(e) => format!("Failed to launch bash shell: {e}"),
    }
}

fn run_install_from_tui(cfg: &InstallConfig) -> String {
    if let Err(err) = cfg.validate() {
        println!("\x1b[1;31mValidation Error:\x1b[0m {err}");
        print!("\nPress Enter to return to LunarInstall...");
        let _ = io::stdout().flush();
        let mut pause = String::new();
        let _ = io::stdin().read_line(&mut pause);
        return format!("Validation error: {err}");
    }

    let result = execute_install(cfg);
    println!();
    let msg = match result {
        Ok(()) => "Installation sequence completed.".to_string(),
        Err(err) => {
            eprintln!("\x1b[1;31m[ERROR]\x1b[0m {err}");
            format!("Installation failed: {err}")
        }
    };

    print!("\nPress Enter to return to LunarInstall...");
    let _ = io::stdout().flush();
    let mut pause = String::new();
    let _ = io::stdin().read_line(&mut pause);
    msg
}

fn render_tui(
    iso_flavor: Option<IsoFlavor>,
    cfg: &InstallConfig,
    disks: &[DiskInfo],
    tab_idx: usize,
    row_idx: usize,
    status_msg: Option<&str>,
) {
    let width = terminal_cols().clamp(76, 110);
    let inner = width - 2;

    let iso_label = iso_flavor
        .map(IsoFlavor::display_name)
        .unwrap_or("Lanarch Host / Live ISO");
    let mode_badge = if cfg.dry_run {
        "\x1b[1;33m[DRY-RUN]\x1b[0m"
    } else {
        "\x1b[1;32m[LIVE]\x1b[0m"
    };

    let disk_detail = disks
        .iter()
        .find(|d| d.path == cfg.disk)
        .map(|d| format!("{} ({}, {})", d.path, d.size, d.model))
        .unwrap_or_else(|| {
            if cfg.disk.is_empty() {
                "(none — UEFI manual)".to_string()
            } else {
                cfg.disk.clone()
            }
        });

    let pw_masked = match &cfg.password {
        Some(p) if !p.is_empty() => "*".repeat(p.len().min(12)),
        _ => "(default: lanarch)".to_string(),
    };

    let rows: Vec<(&str, String)> = match tab_idx {
        0 => vec![
            ("Install Mode", format!("< {} >", cfg.mode.label())),
            ("Target Edition", format!("< {} >", cfg.edition.display_name())),
            ("Kernel Flavor", format!("< {} >", cfg.kernel.display_name())),
            ("GPU Profile", format!("< {} >", cfg.gpu.display_name())),
            ("Default Shell", format!("< {} >", cfg.shell.label())),
        ],
        1 => vec![
            (
                "Boot Firmware",
                format!(
                    "< {} >",
                    match cfg.boot_mode {
                        BootMode::Uefi => "UEFI (GPT)",
                        BootMode::Bios => "BIOS (MBR)",
                    }
                ),
            ),
            ("Filesystem", format!("< {} >", cfg.filesystem.label())),
            ("Swap Strategy", format!("< {} >", cfg.swap.label())),
            ("Target Disk", disk_detail),
            ("Mount Root", cfg.mount_root.clone()),
            (
                "Manual Shell",
                "[Open bash shell for cfdisk / mkfs / mount]".into(),
            ),
        ],
        2 => vec![
            ("Hostname", cfg.hostname.clone()),
            ("Username", cfg.username.clone()),
            ("Password", pw_masked),
            ("Timezone", cfg.timezone.clone()),
            ("Locale", cfg.locale.clone()),
            ("Keymap", cfg.keymap.clone()),
            (
                "Multilib Repo",
                format!("< {} >", if cfg.enable_multilib { "Enabled" } else { "Disabled" }),
            ),
            (
                "SSD TRIM Timer",
                format!("< {} >", if cfg.enable_fstrim { "Enabled (fstrim.timer)" } else { "Disabled" }),
            ),
            (
                "UFW Firewall",
                format!("< {} >", if cfg.enable_firewall { "Enabled (ufw)" } else { "Disabled" }),
            ),
        ],
        _ => vec![
            (
                "Start Install",
                if cfg.dry_run {
                    "[Preview Garuda-style LunarInstall plan (Dry-Run)]".into()
                } else {
                    "[Execute LunarInstall now]".into()
                },
            ),
            (
                "Manual Shell",
                "[Open bash shell before installing]".into(),
            ),
        ],
    };

    let mut out = String::with_capacity(4096);
    out.push_str("\x1b[H\x1b[2J");

    out.push_str(&format!("\x1b[38;5;141m╭{}╮\x1b[0m\n", "─".repeat(inner)));
    let title = format!("  ☾ LUNAR INSTALL  •  ISO: {iso_label}");
    out.push_str(&format!(
        "\x1b[38;5;141m│\x1b[1;36m{:<width$}\x1b[38;5;141m│\x1b[0m\n",
        truncate(&title, inner),
        width = inner
    ));
    let sub = "  Garuda-Style Btrfs / ZRAM / Fish Installer (Lunar Theme)";
    let badge_len = if cfg.dry_run { 9 } else { 6 };
    let pad = inner.saturating_sub(sub.chars().count() + badge_len + 2);
    out.push_str(&format!(
        "\x1b[38;5;141m│\x1b[2m{sub}\x1b[0m{}{mode_badge}  \x1b[38;5;141m│\x1b[0m\n",
        " ".repeat(pad)
    ));
    out.push_str(&format!("\x1b[38;5;141m├{}┤\x1b[0m\n", "─".repeat(inner)));

    // Tab header
    let mut tab_bar = String::from(" ");
    let mut tab_plain = 1usize;
    for (idx, tlabel) in TABS.iter().enumerate() {
        let pill = format!(" [{}] {} ", idx + 1, tlabel);
        tab_plain += pill.chars().count() + 1;
        if idx == tab_idx {
            tab_bar.push_str(&format!("\x1b[1;37;48;5;62m{pill}\x1b[0m "));
        } else {
            tab_bar.push_str(&format!("\x1b[37m{pill}\x1b[0m "));
        }
    }
    let tab_pad = inner.saturating_sub(tab_plain);
    out.push_str(&format!(
        "\x1b[38;5;141m│\x1b[0m{tab_bar}{}\x1b[38;5;141m│\x1b[0m\n",
        " ".repeat(tab_pad)
    ));
    out.push_str(&format!("\x1b[38;5;141m├{}┤\x1b[0m\n", "─".repeat(inner)));

    for (idx, (label, val)) in rows.iter().enumerate() {
        let is_sel = idx == row_idx;
        let pointer = if is_sel { "▶" } else { " " };
        let line = format!(" {pointer} {:<16} {}", format!("{label}:"), val);
        let formatted = truncate(&line, inner);
        if is_sel {
            let bg = if tab_idx == 3 && idx == 0 {
                "48;5;62"
            } else {
                "48;5;24"
            };
            out.push_str(&format!(
                "\x1b[38;5;141m│\x1b[1;37;{bg}m{:<width$}\x1b[0m\x1b[38;5;141m│\x1b[0m\n",
                formatted,
                width = inner
            ));
        } else {
            out.push_str(&format!(
                "\x1b[38;5;141m│\x1b[0m{:<width$}\x1b[38;5;141m│\x1b[0m\n",
                formatted,
                width = inner
            ));
        }
    }

    if tab_idx == 3 {
        out.push_str(&format!("\x1b[38;5;141m├{}┤\x1b[0m\n", "─".repeat(inner)));
        let summary_lines = [
            format!(
                "  Edition : {}  |  Kernel: {}  |  GPU: {}",
                cfg.edition.display_name(),
                cfg.kernel.package_name(),
                cfg.gpu.id()
            ),
            format!(
                "  Storage : {} | FS: {} | Swap: {} | Disk: {}",
                cfg.mode.label(),
                cfg.filesystem.id(),
                cfg.swap.id(),
                if cfg.mode == InstallMode::Automatic {
                    cfg.disk.as_str()
                } else {
                    cfg.mount_root.as_str()
                }
            ),
            format!(
                "  Account : {}@{} (shell: {}) | TZ: {} | Locale: {} | Keymap: {}",
                cfg.username,
                cfg.hostname,
                cfg.shell.id(),
                cfg.timezone,
                cfg.locale,
                cfg.keymap
            ),
            format!(
                "  Tweaks  : multilib={}  fstrim={}  firewall={}",
                cfg.enable_multilib, cfg.enable_fstrim, cfg.enable_firewall
            ),
        ];
        for sline in summary_lines {
            out.push_str(&format!(
                "\x1b[38;5;141m│\x1b[36m{:<width$}\x1b[38;5;141m│\x1b[0m\n",
                truncate(&sline, inner),
                width = inner
            ));
        }
    }

    out.push_str(&format!("\x1b[38;5;141m├{}┤\x1b[0m\n", "─".repeat(inner)));
    if let Some(msg) = status_msg {
        let s = format!("  Status: {msg}");
        out.push_str(&format!(
            "\x1b[38;5;141m│\x1b[1;33m{:<width$}\x1b[38;5;141m│\x1b[0m\n",
            truncate(&s, inner),
            width = inner
        ));
    }
    let help =
        "  ↑/↓ Row   ←/→ Cycle   Tab/1-4 Section   Enter Edit/Run   r Disks   d Dry-Run   q Quit";
    out.push_str(&format!(
        "\x1b[38;5;141m│\x1b[2m{:<width$}\x1b[0m\x1b[38;5;141m│\x1b[0m\n",
        truncate(help, inner),
        width = inner
    ));
    out.push_str(&format!("\x1b[38;5;141m╰{}╯\x1b[0m\n", "─".repeat(inner)));

    print!("{out}");
    let _ = io::stdout().flush();
}

fn read_key() -> Result<Option<Key>, String> {
    let mut buf = [0u8; 1];
    let n = io::stdin().read(&mut buf).map_err(|e| e.to_string())?;
    if n == 0 {
        return Ok(Some(Key::Quit));
    }
    match buf[0] {
        3 | b'q' | b'Q' => Ok(Some(Key::Quit)),
        b'\n' | b'\r' => Ok(Some(Key::Enter)),
        b'\t' => Ok(Some(Key::Tab)),
        0x1b => {
            let mut seq = [0u8; 2];
            let r1 = io::stdin().read(&mut seq[..1]).unwrap_or(0);
            if r1 == 0 {
                return Ok(Some(Key::Quit));
            }
            if seq[0] == b'[' {
                let r2 = io::stdin().read(&mut seq[1..2]).unwrap_or(0);
                if r2 == 1 {
                    return Ok(match seq[1] {
                        b'A' => Some(Key::Up),
                        b'B' => Some(Key::Down),
                        b'C' => Some(Key::Right),
                        b'D' => Some(Key::Left),
                        _ => None,
                    });
                }
            }
            Ok(None)
        }
        b if b.is_ascii() => Ok(Some(Key::Char(b as char))),
        _ => Ok(None),
    }
}

fn terminal_cols() -> usize {
    Command::new("tput")
        .arg("cols")
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8_lossy(&o.stdout).trim().parse::<usize>().ok())
        .unwrap_or(84)
}

fn truncate(s: &str, max_chars: usize) -> String {
    let count = s.chars().count();
    if count <= max_chars {
        s.to_string()
    } else if max_chars <= 3 {
        s.chars().take(max_chars).collect()
    } else {
        let mut out: String = s.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}
