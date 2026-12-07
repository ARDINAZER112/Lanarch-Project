//! Garuda-inspired Terminal UI (TUI) for Lunar Toolbox, built with pure Rust `std`.

use std::io::{self, IsTerminal, Read, Write};
use std::process::{Command, Stdio};

use lanarch_core::info::{read_current_edition, read_current_gpu, read_current_kernel};

use crate::actions::{actions_for_category, execute_action, is_root, ActionSpec, Category};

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
            .map_err(|e| format!("failed to configure terminal raw mode (`stty`): {e}"))?;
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

pub fn run_tui(initial_dry_run: bool) -> Result<(), String> {
    if !io::stdin().is_terminal() || !io::stdout().is_terminal() {
        return Err(
            "Lunar Toolbox TUI requires an interactive terminal (use `lunar-toolbox list` or `lunar-toolbox run <id>` for non-interactive mode)."
                .into(),
        );
    }

    let mut cat_idx: usize = 0;
    let mut act_idx: usize = 0;
    let mut dry_run = initial_dry_run;
    let mut status_msg: Option<String> = None;

    let mut guard = Some(TermGuard::enter()?);

    loop {
        let category = Category::ALL[cat_idx];
        let items = actions_for_category(category);
        if act_idx >= items.len() {
            act_idx = items.len().saturating_sub(1);
        }

        render_screen(cat_idx, act_idx, &items, dry_run, status_msg.as_deref());

        let Some(key) = read_key()? else {
            continue;
        };

        status_msg = None;
        match key {
            Key::Quit => break,
            Key::Up | Key::Char('k') => {
                if !items.is_empty() {
                    act_idx = if act_idx == 0 { items.len() - 1 } else { act_idx - 1 };
                }
            }
            Key::Down | Key::Char('j') => {
                if !items.is_empty() {
                    act_idx = (act_idx + 1) % items.len();
                }
            }
            Key::Left | Key::Char('h') => {
                cat_idx = if cat_idx == 0 {
                    Category::ALL.len() - 1
                } else {
                    cat_idx - 1
                };
                act_idx = 0;
            }
            Key::Right | Key::Tab | Key::Char('l') => {
                cat_idx = (cat_idx + 1) % Category::ALL.len();
                act_idx = 0;
            }
            Key::Char('1') => {
                cat_idx = 0;
                act_idx = 0;
            }
            Key::Char('2') => {
                cat_idx = 1;
                act_idx = 0;
            }
            Key::Char('3') => {
                cat_idx = 2;
                act_idx = 0;
            }
            Key::Char('4') => {
                cat_idx = 3;
                act_idx = 0;
            }
            Key::Char('5') => {
                cat_idx = 4;
                act_idx = 0;
            }
            Key::Char('d') | Key::Char('D') => {
                dry_run = !dry_run;
                status_msg = Some(if dry_run {
                    "Dry-run mode enabled (commands will only be previewed).".into()
                } else {
                    "Live execution mode enabled.".into()
                });
            }
            Key::Enter | Key::Char(' ') => {
                if let Some(action) = items.get(act_idx).copied() {
                    drop(guard.take());
                    let outcome = run_action_in_cooked_terminal(action, dry_run);
                    status_msg = Some(outcome);
                    guard = Some(TermGuard::enter()?);
                }
            }
            Key::Char(_) => {}
        }
    }

    drop(guard.take());
    Ok(())
}

fn run_action_in_cooked_terminal(action: &ActionSpec, dry_run: bool) -> String {
    println!("\x1b[38;5;141m============================================================\x1b[0m");
    println!("\x1b[1;36m  ☾ Lunar Toolbox\x1b[0m  ::  \x1b[1;37m{}\x1b[0m", action.title);
    println!("  Command: \x1b[33m{}\x1b[0m", action.command_preview);
    println!("\x1b[38;5;141m============================================================\x1b[0m\n");

    if action.confirm && !dry_run {
        print!("Proceed with `{}`? [y/N]: ", action.title);
        let _ = io::stdout().flush();
        let mut ans = String::new();
        if io::stdin().read_line(&mut ans).is_err() {
            return format!("Cancelled `{}`.", action.title);
        }
        let lower = ans.trim().to_ascii_lowercase();
        if lower != "y" && lower != "yes" {
            return format!("Cancelled `{}`.", action.title);
        }
        println!();
    }

    let result = execute_action(action, dry_run, false);
    println!();
    let msg = match result {
        Ok(()) => {
            println!("\x1b[1;32m[OK]\x1b[0m Finished `{}`.", action.title);
            format!("Completed `{}`.", action.title)
        }
        Err(err) => {
            eprintln!("\x1b[1;31m[ERROR]\x1b[0m {err}");
            format!("Failed `{}`: {err}", action.title)
        }
    };

    print!("\nPress Enter to return to Lunar Toolbox...");
    let _ = io::stdout().flush();
    let mut pause = String::new();
    let _ = io::stdin().read_line(&mut pause);
    msg
}

fn render_screen(
    cat_idx: usize,
    act_idx: usize,
    items: &[&ActionSpec],
    dry_run: bool,
    status_msg: Option<&str>,
) {
    let width = terminal_cols().clamp(72, 110);
    let inner = width - 2;

    let edition = read_current_edition()
        .map(|e| e.display_name())
        .unwrap_or("Base / Unknown");
    let kernel = read_current_kernel()
        .map(|k| k.display_name())
        .unwrap_or("Linux");
    let gpu = read_current_gpu()
        .map(|g| g.label_code())
        .unwrap_or("AUTO");
    let mode_badge = if dry_run {
        "\x1b[1;33m[DRY-RUN]\x1b[0m"
    } else {
        "\x1b[1;32m[LIVE]\x1b[0m"
    };
    let priv_badge = if is_root() { "root" } else { "user (sudo)" };

    let mut out = String::with_capacity(4096);
    out.push_str("\x1b[H\x1b[2J");

    // Top border
    out.push_str(&format!("\x1b[38;5;141m╭{}╮\x1b[0m\n", "─".repeat(inner)));

    // Header title
    let title = format!("  ☾ LUNAR TOOLBOX  •  Lanarch {edition}  •  {kernel}  •  {gpu}");
    out.push_str(&format!(
        "\x1b[38;5;141m│\x1b[1;36m{:<width$}\x1b[38;5;141m│\x1b[0m\n",
        truncate(&title, inner),
        width = inner
    ));
    let sub = format!("  Session: {priv_badge}   |   Lunar System Maintenance Suite");
    let mode_plain_len = if dry_run { 9 } else { 6 };
    let pad = inner.saturating_sub(sub.chars().count() + mode_plain_len + 2);
    out.push_str(&format!(
        "\x1b[38;5;141m│\x1b[2m{sub}\x1b[0m{}{mode_badge}  \x1b[38;5;141m│\x1b[0m\n",
        " ".repeat(pad)
    ));

    // Category tabs divider
    out.push_str(&format!("\x1b[38;5;141m├{}┤\x1b[0m\n", "─".repeat(inner)));

    let mut tabs_line = String::from(" ");
    let mut tabs_plain_len = 1usize;
    for (idx, cat) in Category::ALL.iter().enumerate() {
        let label = format!(" [{}] {} ", idx + 1, cat.label());
        tabs_plain_len += label.chars().count() + 1;
        if idx == cat_idx {
            tabs_line.push_str(&format!("\x1b[1;37;48;5;62m{label}\x1b[0m "));
        } else {
            tabs_line.push_str(&format!("\x1b[37m{label}\x1b[0m "));
        }
    }
    let tabs_pad = inner.saturating_sub(tabs_plain_len);
    out.push_str(&format!(
        "\x1b[38;5;141m│\x1b[0m{tabs_line}{}\x1b[38;5;141m│\x1b[0m\n",
        " ".repeat(tabs_pad)
    ));
    out.push_str(&format!("\x1b[38;5;141m├{}┤\x1b[0m\n", "─".repeat(inner)));

    // Action rows
    for (idx, action) in items.iter().enumerate() {
        let selected = idx == act_idx;
        let pointer = if selected { "▶" } else { " " };
        let scope = if action.needs_root { "[ROOT]" } else { "[USER]" };
        let left = format!(" {pointer} {:<30}", truncate(action.title, 30));
        let right = format!("{scope} ");
        let mid_space = inner.saturating_sub(left.chars().count() + right.chars().count());

        if selected {
            out.push_str(&format!(
                "\x1b[38;5;141m│\x1b[1;37;48;5;24m{left}{}{right}\x1b[0m\x1b[38;5;141m│\x1b[0m\n",
                " ".repeat(mid_space)
            ));
        } else {
            let scope_colored = if action.needs_root {
                "\x1b[33m[ROOT]\x1b[0m "
            } else {
                "\x1b[32m[USER]\x1b[0m "
            };
            out.push_str(&format!(
                "\x1b[38;5;141m│\x1b[0m{left}{}{scope_colored}\x1b[38;5;141m│\x1b[0m\n",
                " ".repeat(mid_space)
            ));
        }
    }

    // Selected action details
    out.push_str(&format!("\x1b[38;5;141m├{}┤\x1b[0m\n", "─".repeat(inner)));
    if let Some(sel) = items.get(act_idx) {
        let desc = format!("  {}", sel.description);
        let cmd = format!("  $ {}", sel.command_preview);
        out.push_str(&format!(
            "\x1b[38;5;141m│\x1b[0m{:<width$}\x1b[38;5;141m│\x1b[0m\n",
            truncate(&desc, inner),
            width = inner
        ));
        out.push_str(&format!(
            "\x1b[38;5;141m│\x1b[36m{:<width$}\x1b[38;5;141m│\x1b[0m\n",
            truncate(&cmd, inner),
            width = inner
        ));
    }

    if let Some(msg) = status_msg {
        let s = format!("  Status: {msg}");
        out.push_str(&format!(
            "\x1b[38;5;141m│\x1b[1;33m{:<width$}\x1b[38;5;141m│\x1b[0m\n",
            truncate(&s, inner),
            width = inner
        ));
    }

    // Footer keybindings
    out.push_str(&format!("\x1b[38;5;141m├{}┤\x1b[0m\n", "─".repeat(inner)));
    let help = "  ↑/↓ Select   ←/→/Tab Category   1-5 Jump   Enter Run   d Dry-Run   q Quit";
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
            // Check for CSI escape sequence (`ESC [ A/B/C/D`).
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
