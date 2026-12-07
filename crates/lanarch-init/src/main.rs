//! `lanarchd` — Lightweight Rust runtime telemetry and boot-health daemon for Lanarch Linux.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lanarch_core::info::{
    collect_metrics, read_current_edition, read_current_gpu, read_current_kernel, read_os_release,
    OsRelease, SystemMetrics,
};

const DEFAULT_STATE_DIR: &str = "/run/lanarch";
const DEFAULT_INTERVAL_SECS: u64 = 15;

struct Config {
    state_dir: PathBuf,
    interval_secs: u64,
    once: bool,
}

fn main() -> ExitCode {
    let cfg = match parse_args(env::args().skip(1)) {
        Ok(Some(c)) => c,
        Ok(None) => return ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lanarchd error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(err) = run_daemon(&cfg) {
        eprintln!("lanarchd fatal error: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn parse_args<I>(mut args: I) -> Result<Option<Config>, String>
where
    I: Iterator<Item = String>,
{
    let mut state_dir = PathBuf::from(DEFAULT_STATE_DIR);
    let mut interval_secs = DEFAULT_INTERVAL_SECS;
    let mut once = false;

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("USAGE: lanarchd [--once] [--state-dir DIR] [--interval SECS]");
                return Ok(None);
            }
            "--once" => once = true,
            "--state-dir" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--state-dir requires a path".to_string())?;
                state_dir = PathBuf::from(val);
            }
            "--interval" => {
                let val = args
                    .next()
                    .ok_or_else(|| "--interval requires a number of seconds".to_string())?;
                interval_secs = val
                    .parse::<u64>()
                    .map_err(|_| format!("invalid interval `{val}`"))?
                    .max(1);
            }
            other => return Err(format!("unknown argument `{other}`")),
        }
    }

    Ok(Some(Config {
        state_dir,
        interval_secs,
        once,
    }))
}

fn run_daemon(cfg: &Config) -> Result<(), String> {
    fs::create_dir_all(&cfg.state_dir)
        .map_err(|e| format!("failed to create {}: {e}", cfg.state_dir.display()))?;

    eprintln!(
        "lanarchd starting (state_dir={}, interval={}s, once={})",
        cfg.state_dir.display(),
        cfg.interval_secs,
        cfg.once
    );

    loop {
        let os = read_os_release();
        let metrics = collect_metrics();
        let edition = read_current_edition()
            .map(|e| e.id())
            .unwrap_or("unspecified");
        let kernel_flavor = read_current_kernel()
            .map(|k| k.id())
            .unwrap_or("unspecified");
        let gpu_profile = read_current_gpu()
            .map(|g| g.id())
            .unwrap_or("unspecified");
        let json = render_status_json(
            &os,
            edition,
            kernel_flavor,
            gpu_profile,
            &metrics,
            unix_timestamp(),
        );

        write_atomic(&cfg.state_dir.join("status.json"), &json)?;

        if cfg.once {
            break;
        }
        thread::sleep(Duration::from_secs(cfg.interval_secs));
    }

    Ok(())
}

fn write_atomic(target: &Path, content: &str) -> Result<(), String> {
    let tmp = target.with_extension("json.tmp");
    fs::write(&tmp, content).map_err(|e| format!("write {}: {e}", tmp.display()))?;
    fs::rename(&tmp, target).map_err(|e| format!("rename {}: {e}", target.display()))?;
    Ok(())
}

fn unix_timestamp() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn render_status_json(
    os: &OsRelease,
    edition: &str,
    kernel_flavor: &str,
    gpu_profile: &str,
    m: &SystemMetrics,
    timestamp: u64,
) -> String {
    format!(
        "{{\n  \"os_id\": \"{}\",\n  \"os_name\": \"{}\",\n  \"edition\": \"{}\",\n  \"kernel_flavor\": \"{}\",\n  \"gpu_profile\": \"{}\",\n  \"hostname\": \"{}\",\n  \"kernel\": \"{}\",\n  \"arch\": \"{}\",\n  \"uefi\": {},\n  \"cpu_cores\": {},\n  \"mem_total_kb\": {},\n  \"mem_available_kb\": {},\n  \"uptime_secs\": {},\n  \"load_avg\": \"{}\",\n  \"updated_unix\": {}\n}}\n",
        json_escape(&os.id),
        json_escape(&os.name),
        json_escape(edition),
        json_escape(kernel_flavor),
        json_escape(gpu_profile),
        json_escape(&m.hostname),
        json_escape(&m.kernel),
        json_escape(&m.arch),
        m.is_uefi,
        m.cpu_cores,
        m.mem_total_kb,
        m.mem_available_kb,
        m.uptime_secs,
        json_escape(&m.load_avg),
        timestamp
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_valid_status_json_fields() {
        let os = OsRelease::default();
        let m = SystemMetrics {
            hostname: "lanarch-box".into(),
            kernel: "6.12.0-arch1-1".into(),
            arch: "x86_64".into(),
            cpu_model: "Test CPU".into(),
            cpu_cores: 4,
            mem_total_kb: 8_388_608,
            mem_available_kb: 6_291_456,
            uptime_secs: 120,
            load_avg: "0.10 0.05 0.01".into(),
            is_uefi: true,
        };
        let json = render_status_json(&os, "hyprland", "zen", "nvidia", &m, 1_700_000_000);
        assert!(json.contains("\"os_id\": \"lanarch\""));
        assert!(json.contains("\"edition\": \"hyprland\""));
        assert!(json.contains("\"kernel_flavor\": \"zen\""));
        assert!(json.contains("\"gpu_profile\": \"nvidia\""));
        assert!(json.contains("\"hostname\": \"lanarch-box\""));
        assert!(json.contains("\"uefi\": true"));
    }
}
