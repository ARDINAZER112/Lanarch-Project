//! `lanarch-build` — Compiles Lanarch & Lunar tools, stages the 4 primary ISO flavors
//! (`user-amd-intel`, `user-nvidia`, `server`, `server-xfce`), bundles target presets,
//! and invokes `mkarchiso`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lanarch_core::exec::{command_exists, Runner};
use lanarch_core::info::{GpuProfile, IsoFlavor, KernelFlavor};
use lanarch_core::ui::{print_banner, print_kv, section};

enum IsoTarget {
    Single(IsoFlavor),
    UserBoth,
    All,
}

impl IsoTarget {
    fn parse(raw: &str) -> Result<Self, String> {
        let lower = raw.trim().to_ascii_lowercase();
        if lower == "all" {
            return Ok(Self::All);
        }
        if lower == "user" {
            return Ok(Self::UserBoth);
        }
        IsoFlavor::parse(raw).map(Self::Single).ok_or_else(|| {
            format!(
                "unknown target `{raw}` (expected `user-amd-intel`, `user-nvidia`, `user`, `server`, `server-xfce`, or `all`)"
            )
        })
    }

    fn flavors(&self) -> Vec<IsoFlavor> {
        match self {
            Self::Single(f) => vec![*f],
            Self::UserBoth => vec![IsoFlavor::UserAmdIntel, IsoFlavor::UserNvidia],
            Self::All => IsoFlavor::ALL.to_vec(),
        }
    }
}

struct BuildConfig {
    root: PathBuf,
    work_dir: PathBuf,
    out_dir: PathBuf,
    iso: IsoTarget,
    live_kernel: KernelFlavor,
    target: Option<String>,
    stage_only: bool,
    dry_run: bool,
}

fn main() -> ExitCode {
    let cfg = match parse_args(env::args().skip(1)) {
        Ok(Some(c)) => c,
        Ok(None) => return ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("lanarch-build error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(err) = run_build(&cfg) {
        eprintln!("lanarch-build failed: {err}");
        return ExitCode::FAILURE;
    }

    ExitCode::SUCCESS
}

fn parse_args<I>(mut args: I) -> Result<Option<BuildConfig>, String>
where
    I: Iterator<Item = String>,
{
    let cwd = env::current_dir().map_err(|e| e.to_string())?;
    let mut cfg = BuildConfig {
        work_dir: cwd.join("work"),
        out_dir: cwd.join("out"),
        root: cwd,
        iso: IsoTarget::All,
        live_kernel: KernelFlavor::Linux,
        target: None,
        stage_only: false,
        dry_run: false,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("USAGE: lanarch-build [OPTIONS]");
                println!("  --iso NAME        ISO flavor: user-amd-intel | user-nvidia | user | server | server-xfce | all (default: all)");
                println!("  --edition NAME    Alias for --iso");
                println!("  --kernel NAME     Live ISO kernel: linux | zen (default: linux)");
                println!("  --root PATH       Workspace root (default: current directory)");
                println!("  --work DIR        mkarchiso work directory (default: ./work)");
                println!("  --out DIR         Output directory for .iso (default: ./out)");
                println!("  --target TRIPLE   Optional Rust target triple");
                println!("  --stage-only      Build & stage ISO profiles without running mkarchiso");
                println!("  --dry-run         Preview all build commands");
                return Ok(None);
            }
            "--iso" | "--edition" => {
                cfg.iso = IsoTarget::parse(&next_val(&mut args, &arg)?)?;
            }
            "--kernel" => {
                let raw = next_val(&mut args, "--kernel")?;
                cfg.live_kernel = KernelFlavor::parse(&raw)
                    .ok_or_else(|| format!("unknown kernel `{raw}` (expected `linux` or `zen`)"))?;
            }
            "--root" => {
                let p = PathBuf::from(next_val(&mut args, "--root")?);
                cfg.work_dir = p.join("work");
                cfg.out_dir = p.join("out");
                cfg.root = p;
            }
            "--work" => cfg.work_dir = PathBuf::from(next_val(&mut args, "--work")?),
            "--out" => cfg.out_dir = PathBuf::from(next_val(&mut args, "--out")?),
            "--target" => cfg.target = Some(next_val(&mut args, "--target")?),
            "--stage-only" => cfg.stage_only = true,
            "--dry-run" => cfg.dry_run = true,
            other => return Err(format!("unknown flag `{other}`")),
        }
    }

    Ok(Some(cfg))
}

fn next_val<I>(args: &mut I, flag: &str) -> Result<String, String>
where
    I: Iterator<Item = String>,
{
    args.next()
        .ok_or_else(|| format!("{flag} requires a value"))
}

fn run_build(cfg: &BuildConfig) -> Result<(), String> {
    print_banner();
    let base_archiso = cfg.root.join("archiso");
    if !base_archiso.join("profiledef.sh").exists() {
        return Err(format!(
            "cannot find `archiso/profiledef.sh` under {}",
            cfg.root.display()
        ));
    }

    let flavors = cfg.iso.flavors();
    let flavor_names: Vec<&str> = flavors.iter().map(|f| f.id()).collect();

    section("Build Configuration");
    print_kv("Workspace:", &cfg.root.display().to_string());
    print_kv("ISO Flavors:", &flavor_names.join(", "));
    print_kv("Live Kernel:", cfg.live_kernel.package_name());
    print_kv("ISO Targets:", &flavors.len().to_string());
    print_kv("Output:", &cfg.out_dir.display().to_string());

    let runner = Runner::new(cfg.dry_run);

    section("1/3 Building Lanarch & Lunar Rust Userland");
    let manifest_path = cfg.root.join("Cargo.toml").display().to_string();
    let mut cargo_args = vec![
        "build",
        "--release",
        "--manifest-path",
        manifest_path.as_str(),
        "-p",
        "lanarch-ctl",
        "-p",
        "lanarch-install",
        "-p",
        "lanarch-init",
        "-p",
        "lunar-toolbox",
    ];
    if let Some(ref triple) = cfg.target {
        cargo_args.push("--target");
        cargo_args.push(triple.as_str());
    }
    runner.run("cargo", &cargo_args).map_err(|e| e.to_string())?;

    let bin_src_dir = match &cfg.target {
        Some(triple) => cfg.root.join("target").join(triple).join("release"),
        None => cfg.root.join("target").join("release"),
    };

    for flavor in flavors {
        build_iso_flavor(cfg, &runner, &base_archiso, &bin_src_dir, flavor)?;
    }

    Ok(())
}

fn build_iso_flavor(
    cfg: &BuildConfig,
    runner: &Runner,
    base_archiso: &Path,
    bin_src_dir: &Path,
    flavor: IsoFlavor,
) -> Result<(), String> {
    let iso_id = flavor.id();
    let edition_dir = cfg.root.join("editions").join(flavor.edition_dir_name());
    if !edition_dir.join("packages.x86_64").exists() {
        return Err(format!(
            "missing edition overlay `{}`",
            edition_dir.display()
        ));
    }

    let staged_profile = cfg.work_dir.join(format!("profile-{iso_id}"));
    let ed_work = cfg.work_dir.join(format!("mkarchiso-{iso_id}"));
    let kernel = cfg.live_kernel;
    let gpu = flavor.gpu_profile();

    section(&format!("2/3 Staging {} Profile", flavor.display_name()));

    if cfg.dry_run {
        println!(
            "[dry-run] merge {} + {} (gpu: {}, kernel: {}) -> {}",
            base_archiso.display(),
            edition_dir.display(),
            gpu.id(),
            kernel.package_name(),
            staged_profile.display()
        );
    } else {
        if staged_profile.exists() {
            fs::remove_dir_all(&staged_profile).map_err(|e| e.to_string())?;
        }
        copy_dir_all(base_archiso, &staged_profile)?;

        let ed_airootfs = edition_dir.join("airootfs");
        if ed_airootfs.exists() {
            copy_dir_all(&ed_airootfs, &staged_profile.join("airootfs"))?;
        }

        let base_pkgs =
            fs::read_to_string(base_archiso.join("packages.x86_64")).map_err(|e| e.to_string())?;
        let ed_pkgs =
            fs::read_to_string(edition_dir.join("packages.x86_64")).map_err(|e| e.to_string())?;
        let merged_pkgs = render_packages(&base_pkgs, &ed_pkgs, flavor, kernel);
        fs::write(staged_profile.join("packages.x86_64"), merged_pkgs)
            .map_err(|e| e.to_string())?;

        patch_profiledef(&staged_profile.join("profiledef.sh"), flavor)?;
        patch_variant_files(&staged_profile, flavor, kernel)?;
        stage_edition_presets(&cfg.root, &staged_profile)?;

        let bin_dst_dir = staged_profile
            .join("airootfs")
            .join("usr")
            .join("local")
            .join("bin");
        fs::create_dir_all(&bin_dst_dir).map_err(|e| e.to_string())?;
        for bin in ["lanarchctl", "lunar-install", "lanarchd", "lunar-toolbox"] {
            let src = bin_src_dir.join(bin);
            let dst = bin_dst_dir.join(bin);
            fs::copy(&src, &dst).map_err(|e| {
                format!(
                    "failed to stage `{}` -> `{}`: {e}",
                    src.display(),
                    dst.display()
                )
            })?;
        }
        #[cfg(unix)]
        {
            let compat = bin_dst_dir.join("lanarch-install");
            if compat.exists() || fs::symlink_metadata(&compat).is_ok() {
                fs::remove_file(&compat).map_err(|e| e.to_string())?;
            }
            std::os::unix::fs::symlink("lunar-install", &compat).map_err(|e| e.to_string())?;
        }

        if !flavor.is_headless() {
            stage_lunar_gui_assets(&cfg.root, &staged_profile)?;
        }

        wire_systemd_units(&staged_profile, flavor)?;
    }

    if cfg.stage_only {
        println!(
            "  staged {} profile at {}",
            flavor.display_name(),
            staged_profile.display()
        );
        return Ok(());
    }

    section(&format!("3/3 Building {} ISO with mkarchiso", flavor.display_name()));
    if !cfg.dry_run && !command_exists("mkarchiso") {
        return Err(
            "`mkarchiso` not found. Run on Arch Linux (or via `Dockerfile` / `scripts/build-docker.ps1`)."
                .into(),
        );
    }

    let work_s = ed_work.display().to_string();
    let out_s = cfg.out_dir.display().to_string();
    let profile_s = staged_profile.display().to_string();
    runner
        .run("mkarchiso", &["-v", "-w", &work_s, "-o", &out_s, &profile_s])
        .map_err(|e| e.to_string())?;

    Ok(())
}

fn render_packages(
    base_pkgs: &str,
    edition_pkgs: &str,
    flavor: IsoFlavor,
    kernel: KernelFlavor,
) -> String {
    let gpu = flavor.gpu_profile();
    let mut lines = Vec::new();
    let mut replaced_kernel = false;
    for line in base_pkgs.lines() {
        if line.trim() == "linux" {
            lines.push(kernel.package_name().to_string());
            if gpu == GpuProfile::Nvidia {
                lines.push(kernel.headers_package_name().to_string());
            }
            replaced_kernel = true;
        } else {
            lines.push(line.to_string());
        }
    }
    if !replaced_kernel {
        lines.push(kernel.package_name().to_string());
        if gpu == GpuProfile::Nvidia {
            lines.push(kernel.headers_package_name().to_string());
        }
    }
    for line in edition_pkgs.lines() {
        let trimmed = line.trim();
        if !trimmed.is_empty() && !lines.iter().any(|existing| existing.trim() == trimmed) {
            lines.push(trimmed.to_string());
        }
    }
    for pkg in gpu.packages(flavor.is_headless()) {
        if !lines.iter().any(|existing| existing.trim() == *pkg) {
            lines.push((*pkg).to_string());
        }
    }
    format!("{}\n", lines.join("\n").trim_end())
}

fn patch_variant_files(
    staged_profile: &Path,
    flavor: IsoFlavor,
    kernel: KernelFlavor,
) -> Result<(), String> {
    let gpu = flavor.gpu_profile();
    let airootfs = staged_profile.join("airootfs");
    fs::write(airootfs.join("etc/lanarch-iso"), format!("{}\n", flavor.id()))
        .map_err(|e| e.to_string())?;
    fs::write(
        airootfs.join("etc/lanarch-kernel"),
        format!("{}\n", kernel.id()),
    )
    .map_err(|e| e.to_string())?;
    fs::write(airootfs.join("etc/lanarch-gpu"), format!("{}\n", gpu.id()))
        .map_err(|e| e.to_string())?;

    let os_release_path = airootfs.join("etc/os-release");
    if os_release_path.exists() {
        let os_release = fs::read_to_string(&os_release_path).map_err(|e| e.to_string())?;
        let pretty = format!("PRETTY_NAME=\"Lanarch Linux {}\"", flavor.display_name());
        let updated = os_release.replace(
            "PRETTY_NAME=\"Lanarch Linux (Rust-Powered Arch Derivative)\"",
            &pretty,
        );
        fs::write(&os_release_path, updated).map_err(|e| e.to_string())?;
    }

    let mkinit_dir = airootfs.join("etc/mkinitcpio.d");
    fs::create_dir_all(&mkinit_dir).map_err(|e| e.to_string())?;
    if kernel != KernelFlavor::Linux {
        let default_preset = mkinit_dir.join("linux.preset");
        if default_preset.exists() {
            fs::remove_file(&default_preset).map_err(|e| e.to_string())?;
        }
    }
    let preset_content = format!(
        "ALL_config=\"/etc/mkinitcpio.conf\"\nALL_kver=\"/boot/{}\"\n\nPRESETS=('default')\n\ndefault_image=\"/boot/{}\"\n",
        kernel.vmlinuz_name(),
        kernel.initramfs_name()
    );
    fs::write(
        mkinit_dir.join(kernel.mkinitcpio_preset_name()),
        preset_content,
    )
    .map_err(|e| e.to_string())?;

    let extra_kargs = if gpu == GpuProfile::Nvidia {
        let modprobe_dir = airootfs.join("etc/modprobe.d");
        fs::create_dir_all(&modprobe_dir).map_err(|e| e.to_string())?;
        fs::write(
            modprobe_dir.join("lanarch-nvidia.conf"),
            "options nvidia_drm modeset=1 fbdev=1\n",
        )
        .map_err(|e| e.to_string())?;
        " nvidia_drm.modeset=1 nvidia_drm.fbdev=1"
    } else {
        ""
    };

    let efi_entry = staged_profile.join("efiboot/loader/entries/01-archiso-x86_64-linux.conf");
    if efi_entry.exists() {
        let raw = fs::read_to_string(&efi_entry).map_err(|e| e.to_string())?;
        let mut updated = raw
            .replace(
                "title   Lanarch Linux (x86_64, UEFI)",
                &format!(
                    "title   Lanarch Linux {} (x86_64, UEFI)",
                    flavor.display_name()
                ),
            )
            .replace("vmlinuz-linux", kernel.vmlinuz_name())
            .replace("initramfs-linux.img", kernel.initramfs_name());
        if !extra_kargs.is_empty() {
            updated = updated.replace(
                "archisosearchuuid=%ARCHISO_UUID%",
                &format!("archisosearchuuid=%ARCHISO_UUID%{extra_kargs}"),
            );
        }
        fs::write(&efi_entry, updated).map_err(|e| e.to_string())?;
    }

    let syslinux_entry = staged_profile.join("syslinux/archiso_sys-linux.cfg");
    if syslinux_entry.exists() {
        let raw = fs::read_to_string(&syslinux_entry).map_err(|e| e.to_string())?;
        let mut updated = raw
            .replace(
                "MENU LABEL Lanarch Linux (x86_64, BIOS)",
                &format!(
                    "MENU LABEL Lanarch Linux {} (x86_64, BIOS)",
                    flavor.display_name()
                ),
            )
            .replace("vmlinuz-linux", kernel.vmlinuz_name())
            .replace("initramfs-linux.img", kernel.initramfs_name());
        if !extra_kargs.is_empty() {
            updated = updated.replace(
                "archisosearchuuid=%ARCHISO_UUID%",
                &format!("archisosearchuuid=%ARCHISO_UUID%{extra_kargs}"),
            );
        }
        fs::write(&syslinux_entry, updated).map_err(|e| e.to_string())?;
    }

    Ok(())
}

/// Bundles starter configuration presets for all target desktop/server editions
/// inside `/usr/share/lanarch/presets/` so LunarInstall can deploy any chosen DE offline.
fn stage_edition_presets(root: &Path, staged_profile: &Path) -> Result<(), String> {
    let presets_root = staged_profile.join("airootfs/usr/share/lanarch/presets");

    let hypr_skel = root.join("editions/hyprland/airootfs/etc/skel");
    if hypr_skel.exists() {
        copy_dir_all(&hypr_skel, &presets_root.join("hyprland/skel"))?;
    }

    let gnome_dconf = root.join("editions/gnome/airootfs/etc/dconf");
    if gnome_dconf.exists() {
        copy_dir_all(&gnome_dconf, &presets_root.join("gnome/dconf"))?;
    }

    let xfce_lightdm = root.join("editions/server-xfce/airootfs/etc/lightdm");
    if xfce_lightdm.exists() {
        copy_dir_all(&xfce_lightdm, &presets_root.join("server-xfce/lightdm"))?;
    }

    let user_skel = root.join("editions/user/airootfs/etc/skel");
    if user_skel.exists() {
        copy_dir_all(&user_skel, &presets_root.join("xfce/skel"))?;
    }
    let user_lightdm = root.join("editions/user/airootfs/etc/lightdm");
    if user_lightdm.exists() {
        copy_dir_all(&user_lightdm, &presets_root.join("xfce/lightdm"))?;
    }
    let xfce_autostart = root.join("editions/user/airootfs/etc/xdg/autostart/lanarch-xfce-lunar.desktop");
    if xfce_autostart.exists() {
        let dst = presets_root.join("xfce/autostart/lanarch-xfce-lunar.desktop");
        fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::copy(&xfce_autostart, &dst).map_err(|e| e.to_string())?;
    }
    let xfce_apply = root.join("editions/user/airootfs/usr/local/bin/lanarch-xfce-lunar-apply");
    if xfce_apply.exists() {
        let dst = presets_root.join("xfce/bin/lanarch-xfce-lunar-apply");
        fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::copy(&xfce_apply, &dst).map_err(|e| e.to_string())?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dst, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

#[cfg(unix)]
fn wire_systemd_units(staged_profile: &Path, flavor: IsoFlavor) -> Result<(), String> {
    use std::os::unix::fs::symlink;

    let sys_dir = staged_profile.join("airootfs/etc/systemd/system");
    let wants_dir = sys_dir.join("multi-user.target.wants");
    fs::create_dir_all(&wants_dir).map_err(|e| e.to_string())?;

    let target_unit = format!("/usr/lib/systemd/system/{}", flavor.default_target());
    let mut links = vec![
        (
            "/etc/systemd/system/lanarchd.service".to_string(),
            wants_dir.join("lanarchd.service"),
        ),
        (
            "/usr/lib/systemd/system/NetworkManager.service".to_string(),
            wants_dir.join("NetworkManager.service"),
        ),
        (
            "/usr/lib/systemd/system/sshd.service".to_string(),
            wants_dir.join("sshd.service"),
        ),
        (target_unit, sys_dir.join("default.target")),
    ];

    if flavor.gpu_profile() == GpuProfile::Nvidia && !flavor.is_headless() {
        links.push((
            "/usr/lib/systemd/system/switcheroo-control.service".to_string(),
            wants_dir.join("switcheroo-control.service"),
        ));
    }

    let dm_link = sys_dir.join("display-manager.service");
    if let Some(dm_service) = flavor.display_manager_service() {
        links.push((format!("/usr/lib/systemd/system/{dm_service}"), dm_link));
    } else if dm_link.exists() || fs::symlink_metadata(&dm_link).is_ok() {
        fs::remove_file(&dm_link).map_err(|e| e.to_string())?;
    }

    let tty1_dir = sys_dir.join("getty@tty1.service.d");
    if flavor.is_headless() {
        fs::create_dir_all(&tty1_dir).map_err(|e| e.to_string())?;
        fs::write(
            tty1_dir.join("autologin.conf"),
            "[Service]\nExecStart=\nExecStart=-/sbin/agetty -o '-p -f -- \\\\u' --noclear --autologin root %I $TERM\n",
        )
        .map_err(|e| e.to_string())?;
    } else if tty1_dir.exists() {
        fs::remove_dir_all(&tty1_dir).map_err(|e| e.to_string())?;
    }

    let live_setup_unit = sys_dir.join("lanarch-live-setup.service");
    if live_setup_unit.exists() {
        links.push((
            "/etc/systemd/system/lanarch-live-setup.service".to_string(),
            wants_dir.join("lanarch-live-setup.service"),
        ));
    }

    for (target, link_path) in links {
        if link_path.exists() || fs::symlink_metadata(&link_path).is_ok() {
            fs::remove_file(&link_path).map_err(|e| e.to_string())?;
        }
        symlink(&target, &link_path)
            .map_err(|e| format!("symlink {} -> {target}: {e}", link_path.display()))?;
    }
    Ok(())
}

#[cfg(not(unix))]
fn wire_systemd_units(_staged_profile: &Path, _flavor: IsoFlavor) -> Result<(), String> {
    Ok(())
}

fn stage_lunar_gui_assets(root: &Path, staged_profile: &Path) -> Result<(), String> {
    let airootfs = staged_profile.join("airootfs");
    let toolbox_assets = root.join("crates/lunar-toolbox/assets");
    let install_assets = root.join("crates/lanarch-install/assets");

    let copies = [
        (
            toolbox_assets.join("lunar-toolbox-gui"),
            airootfs.join("usr/local/bin/lunar-toolbox-gui"),
            true,
        ),
        (
            install_assets.join("lunar-install-gui"),
            airootfs.join("usr/local/bin/lunar-install-gui"),
            true,
        ),
        (
            toolbox_assets.join("lunar-toolbox.desktop"),
            airootfs.join("usr/share/applications/lunar-toolbox.desktop"),
            false,
        ),
        (
            install_assets.join("lunar-install.desktop"),
            airootfs.join("usr/share/applications/lunar-install.desktop"),
            false,
        ),
        (
            toolbox_assets.join("lunar-toolbox.desktop"),
            airootfs.join("etc/skel/Desktop/lunar-toolbox.desktop"),
            true,
        ),
        (
            install_assets.join("lunar-install.desktop"),
            airootfs.join("etc/skel/Desktop/lunar-install.desktop"),
            true,
        ),
        (
            toolbox_assets.join("org.lanarch.lunartoolbox.policy"),
            airootfs.join("usr/share/polkit-1/actions/org.lanarch.lunartoolbox.policy"),
            false,
        ),
        (
            install_assets.join("org.lanarch.lunarinstall.policy"),
            airootfs.join("usr/share/polkit-1/actions/org.lanarch.lunarinstall.policy"),
            false,
        ),
    ];

    for (src, dst, exec) in copies {
        fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
        fs::copy(&src, &dst)
            .map_err(|e| format!("failed to stage `{}` -> `{}`: {e}", src.display(), dst.display()))?;
        #[cfg(unix)]
        if exec {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&dst, fs::Permissions::from_mode(0o755))
                .map_err(|e| e.to_string())?;
        }
    }

    Ok(())
}

fn patch_profiledef(path: &Path, flavor: IsoFlavor) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let updated = patch_profiledef_str(&raw, flavor);
    fs::write(path, updated).map_err(|e| e.to_string())
}

fn patch_profiledef_str(raw: &str, flavor: IsoFlavor) -> String {
    let iso_id = flavor.id();
    let label_code = flavor.label_code();
    let mut updated = raw
        .replace(
            "iso_name=\"lanarch\"",
            &format!("iso_name=\"lanarch-{iso_id}\""),
        )
        .replace(
            "iso_label=\"LANARCH_",
            &format!("iso_label=\"LANARCH_{label_code}_"),
        )
        .replace(
            "iso_application=\"Lanarch Linux Live/Install Media\"",
            &format!(
                "iso_application=\"Lanarch Linux {} Live/Install Media\"",
                flavor.display_name()
            ),
        );
    if !flavor.is_headless() {
        let mut extra_perms = String::from(
            "[\"/usr/local/bin/lunar-toolbox\"]=\"0:0:755\"\n    [\"/usr/local/bin/lunar-toolbox-gui\"]=\"0:0:755\"\n    [\"/usr/local/bin/lunar-install-gui\"]=\"0:0:755\"",
        );
        if matches!(flavor, IsoFlavor::UserAmdIntel | IsoFlavor::UserNvidia) {
            extra_perms.push_str("\n    [\"/usr/local/bin/lanarch-xfce-lunar-apply\"]=\"0:0:755\"");
        }
        updated = updated.replace(
            "[\"/usr/local/bin/lunar-toolbox\"]=\"0:0:755\"",
            &extra_perms,
        );
    }
    updated
}

fn copy_dir_all(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("mkdir {}: {e}", dst.display()))?;
    for entry in fs::read_dir(src).map_err(|e| format!("readdir {}: {e}", src.display()))? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        let target = dst.join(entry.file_name());
        if file_type.is_dir() {
            copy_dir_all(&entry.path(), &target)?;
        } else if file_type.is_symlink() {
            #[cfg(unix)]
            {
                let link_target = fs::read_link(entry.path()).map_err(|e| e.to_string())?;
                if target.exists() || fs::symlink_metadata(&target).is_ok() {
                    fs::remove_file(&target).map_err(|e| e.to_string())?;
                }
                std::os::unix::fs::symlink(&link_target, &target)
                    .map_err(|e| format!("symlink {}: {e}", target.display()))?;
            }
            #[cfg(not(unix))]
            {
                fs::copy(entry.path(), &target).map_err(|e| e.to_string())?;
            }
        } else {
            fs::copy(entry.path(), &target).map_err(|e| {
                format!(
                    "copy {} -> {}: {e}",
                    entry.path().display(),
                    target.display()
                )
            })?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn renders_packages_for_user_and_server_flavors() {
        let base = "base\nlinux\nlinux-firmware\n";
        let ed = "xfwm4\nlightdm\n";

        let user_nv = render_packages(base, ed, IsoFlavor::UserNvidia, KernelFlavor::Linux);
        assert!(user_nv.contains("linux-headers"));
        assert!(user_nv.contains("nvidia-dkms"));
        assert!(user_nv.contains("nvidia-prime"));
        assert!(user_nv.contains("vulkan-radeon"));

        let srv = render_packages(base, "tmux\n", IsoFlavor::Server, KernelFlavor::Linux);
        assert!(!srv.contains("nvidia-dkms"));
        assert!(srv.contains("tmux"));
    }

    #[test]
    fn patches_profiledef_within_iso9660_label_limit() {
        let sample = "iso_name=\"lanarch\"\niso_label=\"LANARCH_202612\"\niso_application=\"Lanarch Linux Live/Install Media\"\n";
        for flavor in IsoFlavor::ALL {
            let patched = patch_profiledef_str(sample, flavor);
            let expected_name = format!("iso_name=\"lanarch-{}\"", flavor.id());
            assert!(patched.contains(&expected_name));

            let label_line = patched
                .lines()
                .find(|l| l.starts_with("iso_label="))
                .unwrap();
            let label_val = label_line
                .trim_start_matches("iso_label=\"")
                .trim_end_matches('"');
            assert!(
                label_val.len() <= 32,
                "label `{label_val}` exceeds 32 chars"
            );
        }
    }
}
