//! Terminal formatting, ANSI styling, and Lanarch branding output.

use std::env;
use std::io::{self, Write};

const LOGO: &str = r#"
   __                                __
  / /   ____ _____  ____ ___________/ /_
 / /   / __ `/ __ \/ __ `/ ___/ ___/ __ \
/ /___/ /_/ / / / / /_/ / /  / /__/ / / /
/_____/\__,_/_/ /_/\__,_/_/   \___/_/ /_/
"#;

/// Returns whether ANSI colors should be emitted.
pub fn color_enabled() -> bool {
    env::var_os("NO_COLOR").is_none()
}

/// Wraps text in an ANSI color code when color output is enabled.
pub fn style(code: &str, text: &str) -> String {
    if color_enabled() {
        format!("\x1b[{code}m{text}\x1b[0m")
    } else {
        text.to_string()
    }
}

/// Prints the Lanarch ASCII banner and tagline.
pub fn print_banner() {
    println!("{}", style("1;36", LOGO.trim_matches('\n')));
    println!(
        "  {} — {}\n",
        style("1;37", crate::OS_NAME),
        style("36", crate::OS_TAGLINE)
    );
}

/// Prints a section heading.
pub fn section(title: &str) {
    println!("\n{}", style("1;34", &format!("==> {title}")));
}

/// Prints an aligned key-value pair.
pub fn print_kv(key: &str, value: &str) {
    println!("  {:<16} {}", style("1;37", key), value);
}

/// Prints a status line (`OK`, `WARN`, or `FAIL`).
pub fn status_line(ok: bool, label: &str, detail: &str) {
    let badge = if ok {
        style("1;32", "[ OK ]")
    } else {
        style("1;33", "[WARN]")
    };
    println!("  {badge} {label:<22} {detail}");
}

/// Prompts the user for explicit yes/no confirmation.
pub fn confirm(prompt: &str) -> io::Result<bool> {
    print!("{prompt} [y/N]: ");
    io::stdout().flush()?;
    let mut input = String::new();
    io::stdin().read_line(&mut input)?;
    let answer = input.trim().to_ascii_lowercase();
    Ok(answer == "y" || answer == "yes")
}
