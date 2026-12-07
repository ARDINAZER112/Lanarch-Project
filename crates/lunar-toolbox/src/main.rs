//! `lunar-toolbox` — Garuda-inspired system maintenance toolbox for Lanarch Linux.
//! Provides an interactive Terminal UI (TUI) for Server/TTY and CLI backend actions
//! for the Desktop GTK3 frontend (`lunar-toolbox-gui`).

mod actions;
mod tui;

use std::env;
use std::path::Path;
use std::process::{Command, ExitCode};

use actions::{
    execute_action, find_action, render_actions_json, render_info_json, Category, ACTIONS,
};
use lanarch_core::ui::print_banner;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    let dry_run = args.iter().any(|a| a == "--dry-run");
    let assume_yes = args.iter().any(|a| a == "--yes" || a == "--noconfirm");
    let filtered: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--dry-run" && *a != "--yes" && *a != "--noconfirm")
        .collect();

    let result = match filtered.first().copied() {
        None | Some("--tui") | Some("tui") => tui::run_tui(dry_run),
        Some("--gui") | Some("gui") => launch_gui(dry_run),
        Some("-h") | Some("--help") | Some("help") => {
            print_help();
            Ok(())
        }
        Some("list") => {
            if filtered.contains(&"--json") {
                println!("{}", render_actions_json());
            } else {
                print_actions_table();
            }
            Ok(())
        }
        Some("info-json") => {
            println!("{}", render_info_json());
            Ok(())
        }
        Some("run") => {
            let Some(id) = filtered.get(1).copied() else {
                eprintln!("lunar-toolbox error: `run` requires an action ID (see `lunar-toolbox list`).");
                return ExitCode::FAILURE;
            };
            match find_action(id) {
                Some(action) => execute_action(action, dry_run, assume_yes),
                None => Err(format!(
                    "unknown action `{id}`. Run `lunar-toolbox list` to see available IDs."
                )),
            }
        }
        Some(other) => Err(format!(
            "unknown option or command `{other}`. Run `lunar-toolbox --help`."
        )),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lunar-toolbox error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn launch_gui(dry_run: bool) -> Result<(), String> {
    let gui_bin = if Path::new("/usr/local/bin/lunar-toolbox-gui").exists() {
        "/usr/local/bin/lunar-toolbox-gui"
    } else {
        "lunar-toolbox-gui"
    };

    let mut cmd = Command::new(gui_bin);
    if dry_run {
        cmd.arg("--dry-run");
    }
    let status = cmd
        .status()
        .map_err(|e| format!("failed to launch `{gui_bin}` (is this a GUI edition?): {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("`{gui_bin}` exited with {status}"))
    }
}

fn print_actions_table() {
    for cat in Category::ALL {
        println!("\n[{}]", cat.label());
        for action in ACTIONS.iter().filter(|a| a.category == cat) {
            let scope = if action.needs_root { "root" } else { "user" };
            println!(
                "  {:<18} ({})  {} — {}",
                action.id, scope, action.title, action.command_preview
            );
        }
    }
}

fn print_help() {
    print_banner();
    println!("Lunar Toolbox — Garuda-inspired maintenance utility for Lanarch Linux\n");
    println!("USAGE:");
    println!("  lunar-toolbox [--tui] [--dry-run]     Launch interactive Terminal UI");
    println!("  lunar-toolbox --gui [--dry-run]       Launch GTK3 Desktop GUI (GUI editions)");
    println!("  lunar-toolbox list [--json]           List all available maintenance actions");
    println!("  lunar-toolbox info-json               Print system/edition metadata as JSON");
    println!("  lunar-toolbox run <ID> [--dry-run] [--yes]   Run a single maintenance action");
}
