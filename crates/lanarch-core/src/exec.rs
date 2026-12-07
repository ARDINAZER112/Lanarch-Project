//! Safe subprocess runner with dry-run support and diagnostic formatting.

use std::env;
use std::fmt;
use std::path::Path;
use std::process::{Command, ExitStatus, Stdio};

/// Error returned when a system command fails to spawn or exits non-zero.
#[derive(Debug)]
pub struct ExecError {
    pub command: String,
    pub detail: String,
}

impl fmt::Display for ExecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "command `{}` failed: {}", self.command, self.detail)
    }
}

impl std::error::Error for ExecError {}

/// Executes external tools, optionally logging without side effects in dry-run mode.
#[derive(Debug, Clone, Copy)]
pub struct Runner {
    pub dry_run: bool,
}

impl Runner {
    /// Creates a new runner.
    pub fn new(dry_run: bool) -> Self {
        Self { dry_run }
    }

    /// Runs a command inheriting stdin/stdout/stderr.
    pub fn run(&self, program: &str, args: &[&str]) -> Result<(), ExecError> {
        let display = format_command(program, args);
        if self.dry_run {
            println!("[dry-run] {display}");
            return Ok(());
        }

        let status = Command::new(program)
            .args(args)
            .status()
            .map_err(|err| ExecError {
                command: display.clone(),
                detail: err.to_string(),
            })?;

        check_status(&display, status)
    }

    /// Runs a command while writing `stdin_data` to its standard input.
    pub fn run_with_stdin(
        &self,
        program: &str,
        args: &[&str],
        stdin_data: &str,
    ) -> Result<(), ExecError> {
        use std::io::Write;

        let display = format_command(program, args);
        if self.dry_run {
            println!("[dry-run] {display} <<STDIN");
            return Ok(());
        }

        let mut child = Command::new(program)
            .args(args)
            .stdin(Stdio::piped())
            .spawn()
            .map_err(|err| ExecError {
                command: display.clone(),
                detail: err.to_string(),
            })?;

        if let Some(mut stdin) = child.stdin.take() {
            stdin.write_all(stdin_data.as_bytes()).map_err(|err| ExecError {
                command: display.clone(),
                detail: err.to_string(),
            })?;
        }

        let status = child.wait().map_err(|err| ExecError {
            command: display.clone(),
            detail: err.to_string(),
        })?;

        check_status(&display, status)
    }

    /// Runs a command and returns its trimmed stdout on success.
    pub fn capture(&self, program: &str, args: &[&str]) -> Result<String, ExecError> {
        let display = format_command(program, args);
        if self.dry_run {
            return Ok(format!("[dry-run] {display}"));
        }

        let output = Command::new(program)
            .args(args)
            .stderr(Stdio::piped())
            .output()
            .map_err(|err| ExecError {
                command: display.clone(),
                detail: err.to_string(),
            })?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
            return Err(ExecError {
                command: display,
                detail: if stderr.is_empty() {
                    format!("exit status {}", output.status)
                } else {
                    stderr
                },
            });
        }

        Ok(String::from_utf8_lossy(&output.stdout).trim().to_string())
    }
}

fn check_status(display: &str, status: ExitStatus) -> Result<(), ExecError> {
    if status.success() {
        Ok(())
    } else {
        Err(ExecError {
            command: display.to_string(),
            detail: format!("exited with {status}"),
        })
    }
}

/// Checks whether an executable exists on `PATH`.
pub fn command_exists(program: &str) -> bool {
    if Path::new(program).components().count() > 1 {
        return Path::new(program).is_file();
    }

    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };

    let exe_suffix = env::consts::EXE_SUFFIX;
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(program);
        if candidate.is_file() {
            return true;
        }
        if !exe_suffix.is_empty() {
            let with_ext = dir.join(format!("{program}{exe_suffix}"));
            if with_ext.is_file() {
                return true;
            }
        }
    }
    false
}

/// Formats a command and arguments for human display.
pub fn format_command(program: &str, args: &[&str]) -> String {
    let mut parts = Vec::with_capacity(args.len() + 1);
    parts.push(shell_quote(program));
    for arg in args {
        parts.push(shell_quote(arg));
    }
    parts.join(" ")
}

fn shell_quote(s: &str) -> String {
    if !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_./:=@".contains(&b))
    {
        s.to_string()
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_and_quotes_commands() {
        assert_eq!(
            format_command("pacman", &["-Syu", "--noconfirm"]),
            "pacman -Syu --noconfirm"
        );
        assert_eq!(
            format_command("echo", &["hello world"]),
            "echo 'hello world'"
        );
    }

    #[test]
    fn dry_run_skips_execution() {
        let runner = Runner::new(true);
        assert!(runner
            .run("definitely-nonexistent-binary", &["--flag"])
            .is_ok());
    }
}
