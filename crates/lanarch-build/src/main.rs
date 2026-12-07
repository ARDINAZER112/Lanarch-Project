//! `lanarch-build` — Compiles Lanarch Rust tools, merges `archiso/` with edition overlays
//! (`editions/hyprland`, `editions/gnome`, `editions/server`, `editions/server-xfce`),
//! kernel flavors (`linux`, `linux-zen`), and GPU profiles (`amd-intel`, `nvidia`),
//! then invokes `mkarchiso` for each selected target.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use lanarch_core::exec::{command_exists, Runner};
use lanarch_core::info::{DesktopEdition, GpuProfile, KernelFlavor};
use lanarch_core::ui::{print_banner, print_kv, section};

enum EditionTarget {
    Single(DesktopEdition),
    All,
}

impl EditionTarget {
    fn parse(raw: &str) -> Result<Self, String> {
        if raw.eq_ignore_ascii_case("all") {
            return Ok(Self::All);
        }
        DesktopEdition::parse(raw).map(Self::Single).ok_or_else(|| {
            format!(
                "unknown edition `{raw}` (expected `hyprland`, `gnome`, `server`, `server-xfce`, or `all`)"
            )
        })
    }

    fn editions(&self) -> Vec<DesktopEdition> {
        match self {
            Self::Single(ed) => vec![*ed],
            Self::All => DesktopEdition::ALL.to_vec(),
        }
    }
}

enum KernelTarget {
    Single(KernelFlavor),
    All,
}

impl KernelTarget {
    fn parse(raw: &str) -> Result<Self, String> {
        if raw.eq_ignore_ascii_case("all") {
            return Ok(Self::All);
        }
        KernelFlavor::parse(raw)
            .map(Self::Single)
            .ok_or_else(|| format!("unknown kernel `{raw}` (expected `linux`, `zen`, or `all`)"))
    }

    fn kernels(&self) -> Vec<KernelFlavor> {
        match self {
            Self::Single(k) => vec![*k],
            Self::All => KernelFlavor::ALL.to_vec(),
        }
    }
}

enum GpuTarget {
    Single(GpuProfile),
    All,
}

impl GpuTarget {
    fn parse(raw: &str) -> Result<Self, String> {
        if raw.eq_ignore_ascii_case("all") {
            return Ok(Self::All);
        }
        GpuProfile::parse(raw).map(Self::Single).ok_or_else(|| {
            format!("unknown GPU profile `{raw}` (expected `amd-intel`, `nvidia`, or `all`)")
        })
    }

    fn profiles(&self) -> Vec<GpuProfile> {
        match self {
            Self::Single(g) => vec![*g],
            Self::All => GpuProfile::ALL.to_vec(),
        }
    }
}

struct BuildConfig {
    root: PathBuf,
    work_dir: PathBuf,
    out_dir: PathBuf,
    edition: EditionTarget,
    kernel: KernelTarget,
    gpu: GpuTarget,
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
        edition: EditionTarget::All,
        kernel: KernelTarget::All,
        gpu: GpuTarget::All,
        target: None,
        stage_only: false,
        dry_run: false,
    };

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "-h" | "--help" => {
                println!("USAGE: lanarch-build [OPTIONS]");
                println!("  --edition NAME    Edition: hyprland | gnome | server | server-xfce | all (default: all)");
                println!("  --kernel NAME     Kernel: linux | zen | all (default: all)");
                println!("  --gpu NAME        GPU profile: amd-intel | nvidia | all (default: all)");
                println!("  --root PATH       Workspace root (default: current directory)");
                println!("  --work DIR        mkarchiso work directory (default: ./work)");
                println!("  --out DIR         Output directory for .iso (default: ./out)");
                println!("  --target TRIPLE   Optional Rust target triple");
                println!("  --stage-only      Build & stage edition profiles without running mkarchiso");
                println!("  --dry-run         Preview all build commands");
                return Ok(None);
            }
            "--edition" => {
                cfg.edition = EditionTarget::parse(&next_val(&mut args, "--edition")?)?;
            }
            "--kernel" => {
                cfg.kernel = KernelTarget::parse(&next_val(&mut args, "--kernel")?)?;
            }
            "--gpu" => {
                cfg.gpu = GpuTarget::parse(&next_val(&mut args, "--gpu")?)?;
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

    let editions = cfg.edition.editions();
    let kernels = cfg.kernel.kernels();
    let gpus = cfg.gpu.profiles();
    let mut variants = Vec::with_capacity(editions.len() * kernels.len() * gpus.len());
    for ed in &editions {
        for kern in &kernels {
            for gpu in &gpus {
                variants.push((*ed, *kern, *gpu));
            }
        }
    }

    let edition_names: Vec<&str> = editions.iter().map(|e| e.id()).collect();
    let kernel_names: Vec<&str> = kernels.iter().map(|k| k.package_name()).collect();
    let gpu_names: Vec<&str> = gpus.iter().map(|g| g.id()).collect();

    section("Build Configuration");
    print_kv("Workspace:", &cfg.root.display().to_string());
    print_kv("Editions:", &edition_names.join(", "));
    print_kv("Kernels:", &kernel_names.join(", "));
    print_kv("GPU Profiles:", &gpu_names.join(", "));
    print_kv("ISO Targets:", &variants.len().to_string());
    print_kv("Output:", &cfg.out_dir.display().to_string());

    let runner = Runner::new(cfg.dry_run);

    section("1/3 Building Lanarch Rust Userland");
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

    for (edition, kernel, gpu) in variants {
        build_variant(cfg, &runner, &base_archiso, &bin_src_dir, edition, kernel, gpu)?;
    }

    Ok(())
}

fn build_variant(
    cfg: &BuildConfig,
    runner: &Runner,
    base_archiso: &Path,
    bin_src_dir: &Path,
    edition: DesktopEdition,
    kernel: KernelFlavor,
    gpu: GpuProfile,
) -> Result<(), String> {
    let ed_id = edition.id();
    let kern_id = kernel.id();
    let gpu_id = gpu.id();
    let variant_slug = format!("{ed_id}-{kern_id}-{gpu_id}");
    let variant_label = format!(
        "{} + {} + {}",
        edition.display_name(),
        kernel.display_name(),
        gpu.display_name()
    );

    let edition_dir = cfg.root.join("editions").join(ed_id);
    if !edition_dir.join("packages.x86_64").exists() {
        return Err(format!(
            "missing edition overlay `{}`",
            edition_dir.display()
        ));
    }

    let staged_profile = cfg.work_dir.join(format!("profile-{variant_slug}"));
    let ed_work = cfg.work_dir.join(format!("mkarchiso-{variant_slug}"));

    section(&format!("2/3 Staging {variant_label} Profile"));

    if cfg.dry_run {
        println!(
            "[dry-run] merge {} + {} (kernel: {}, gpu: {}) -> {}",
            base_archiso.display(),
            edition_dir.display(),
            kernel.package_name(),
            gpu.id(),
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
        let merged_pkgs = render_packages(&base_pkgs, &ed_pkgs, edition, kernel, gpu);
        fs::write(staged_profile.join("packages.x86_64"), merged_pkgs)
            .map_err(|e| e.to_string())?;

        patch_profiledef(&staged_profile.join("profiledef.sh"), edition, kernel, gpu)?;
        patch_variant_files(&staged_profile, edition, kernel, gpu)?;

        let bin_dst_dir = staged_profile
            .join("airootfs")
            .join("usr")
            .join("local")
            .join("bin");
        fs::create_dir_all(&bin_dst_dir).map_err(|e| e.to_string())?;
        for bin in ["lanarchctl", "lanarch-install", "lanarchd", "lunar-toolbox"] {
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

        if !edition.is_headless() {
            stage_lunar_gui_assets(&cfg.root, &staged_profile)?;
        }

        wire_systemd_units(&staged_profile, edition, gpu)?;
    }

    if cfg.stage_only {
        println!(
            "  staged {variant_label} profile at {}",
            staged_profile.display()
        );
        return Ok(());
    }

    section(&format!("3/3 Building {variant_label} ISO with mkarchiso"));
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
    edition: DesktopEdition,
    kernel: KernelFlavor,
    gpu: GpuProfile,
) -> String {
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
        if !trimmed.is_empty() {
            lines.push(trimmed.to_string());
        }
    }
    for pkg in gpu.packages(edition.is_headless()) {
        if !lines.iter().any(|existing| existing.trim() == *pkg) {
            lines.push((*pkg).to_string());
        }
    }
    format!("{}\n", lines.join("\n").trim_end())
}

fn patch_variant_files(
    staged_profile: &Path,
    edition: DesktopEdition,
    kernel: KernelFlavor,
    gpu: GpuProfile,
) -> Result<(), String> {
    let airootfs = staged_profile.join("airootfs");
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
        let pretty = format!(
            "PRETTY_NAME=\"Lanarch Linux {} ({}, {})\"",
            edition.display_name(),
            kernel.display_name(),
            gpu.display_name()
        );
        let updated = os_release.replace(
            "PRETTY_NAME=\"Lanarch Linux (Rust-Powered Arch Derivative)\"",
            &pretty,
        );
        fs::write(&os_release_path, updated).map_err(|e| e.to_string())?;
    }

    // Update mkinitcpio preset for the chosen kernel flavor.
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

    // Configure NVIDIA DRM modeset / fbdev & Hyprland hybrid env when targeting NVIDIA.
    let extra_kargs = if gpu == GpuProfile::Nvidia {
        let modprobe_dir = airootfs.join("etc/modprobe.d");
        fs::create_dir_all(&modprobe_dir).map_err(|e| e.to_string())?;
        fs::write(
            modprobe_dir.join("lanarch-nvidia.conf"),
            "options nvidia_drm modeset=1 fbdev=1\n",
        )
        .map_err(|e| e.to_string())?;

        if edition == DesktopEdition::Hyprland {
            let hypr_conf = airootfs.join("etc/skel/.config/hypr/hyprland.conf");
            if hypr_conf.exists() {
                let mut content = fs::read_to_string(&hypr_conf).map_err(|e| e.to_string())?;
                content.push_str(
                    "\n# Lanarch NVIDIA / Dual-GPU Wayland defaults\nenv = LIBVA_DRIVER_NAME,nvidia\nenv = NVD_BACKEND,direct\n# Uncomment below only on single-GPU NVIDIA desktops (keep commented on dual-GPU laptops):\n# env = __GLX_VENDOR_LIBRARY_NAME,nvidia\n",
                );
                fs::write(&hypr_conf, content).map_err(|e| e.to_string())?;
            }
        }
        " nvidia_drm.modeset=1 nvidia_drm.fbdev=1"
    } else {
        ""
    };

    // Update UEFI systemd-boot entry.
    let efi_entry = staged_profile.join("efiboot/loader/entries/01-archiso-x86_64-linux.conf");
    if efi_entry.exists() {
        let raw = fs::read_to_string(&efi_entry).map_err(|e| e.to_string())?;
        let mut updated = raw
            .replace(
                "title   Lanarch Linux (x86_64, UEFI)",
                &format!(
                    "title   Lanarch Linux {} ({}, {}, x86_64, UEFI)",
                    edition.display_name(),
                    kernel.package_name(),
                    gpu.id()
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

    // Update BIOS syslinux entry.
    let syslinux_entry = staged_profile.join("syslinux/archiso_sys-linux.cfg");
    if syslinux_entry.exists() {
        let raw = fs::read_to_string(&syslinux_entry).map_err(|e| e.to_string())?;
        let mut updated = raw
            .replace(
                "MENU LABEL Lanarch Linux (x86_64, BIOS)",
                &format!(
                    "MENU LABEL Lanarch Linux {} ({}, {}, x86_64, BIOS)",
                    edition.display_name(),
                    kernel.package_name(),
                    gpu.id()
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

#[cfg(unix)]
fn wire_systemd_units(
    staged_profile: &Path,
    edition: DesktopEdition,
    gpu: GpuProfile,
) -> Result<(), String> {
    use std::os::unix::fs::symlink;

    let sys_dir = staged_profile.join("airootfs/etc/systemd/system");
    let wants_dir = sys_dir.join("multi-user.target.wants");
    fs::create_dir_all(&wants_dir).map_err(|e| e.to_string())?;

    let target_unit = format!("/usr/lib/systemd/system/{}", edition.default_target());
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

    if gpu == GpuProfile::Nvidia && !edition.is_headless() {
        links.push((
            "/usr/lib/systemd/system/switcheroo-control.service".to_string(),
            wants_dir.join("switcheroo-control.service"),
        ));
    }

    let dm_link = sys_dir.join("display-manager.service");
    if let Some(dm_service) = edition.display_manager_service() {
        links.push((format!("/usr/lib/systemd/system/{dm_service}"), dm_link));
    } else if dm_link.exists() || fs::symlink_metadata(&dm_link).is_ok() {
        fs::remove_file(&dm_link).map_err(|e| e.to_string())?;
    }

    // For headless server Live ISO, enable root autologin on tty1 (no display manager).
    let tty1_dir = sys_dir.join("getty@tty1.service.d");
    if edition.is_headless() {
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
fn wire_systemd_units(
    _staged_profile: &Path,
    _edition: DesktopEdition,
    _gpu: GpuProfile,
) -> Result<(), String> {
    Ok(())
}

fn stage_lunar_gui_assets(root: &Path, staged_profile: &Path) -> Result<(), String> {
    let assets_dir = root.join("crates/lunar-toolbox/assets");
    let airootfs = staged_profile.join("airootfs");

    let gui_src = assets_dir.join("lunar-toolbox-gui");
    let gui_dst = airootfs.join("usr/local/bin/lunar-toolbox-gui");
    fs::create_dir_all(gui_dst.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::copy(&gui_src, &gui_dst)
        .map_err(|e| format!("failed to stage `{}`: {e}", gui_src.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&gui_dst, fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
    }

    let desktop_src = assets_dir.join("lunar-toolbox.desktop");
    let desktop_dst = airootfs.join("usr/share/applications/lunar-toolbox.desktop");
    fs::create_dir_all(desktop_dst.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::copy(&desktop_src, &desktop_dst)
        .map_err(|e| format!("failed to stage `{}`: {e}", desktop_src.display()))?;

    let polkit_src = assets_dir.join("org.lanarch.lunartoolbox.policy");
    let polkit_dst = airootfs.join("usr/share/polkit-1/actions/org.lanarch.lunartoolbox.policy");
    fs::create_dir_all(polkit_dst.parent().unwrap()).map_err(|e| e.to_string())?;
    fs::copy(&polkit_src, &polkit_dst)
        .map_err(|e| format!("failed to stage `{}`: {e}", polkit_src.display()))?;

    Ok(())
}

fn patch_profiledef(
    path: &Path,
    edition: DesktopEdition,
    kernel: KernelFlavor,
    gpu: GpuProfile,
) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    let updated = patch_profiledef_str(&raw, edition, kernel, gpu);
    fs::write(path, updated).map_err(|e| e.to_string())
}

fn patch_profiledef_str(
    raw: &str,
    edition: DesktopEdition,
    kernel: KernelFlavor,
    gpu: GpuProfile,
) -> String {
    let ed_id = edition.id();
    let kern_id = kernel.id();
    let gpu_id = gpu.id();
    let ed_code = edition.label_code();
    let kern_code = kernel.label_code();
    let gpu_code = gpu.label_code();
    let mut updated = raw
        .replace(
            "iso_name=\"lanarch\"",
            &format!("iso_name=\"lanarch-{ed_id}-{kern_id}-{gpu_id}\""),
        )
        .replace(
            "iso_label=\"LANARCH_",
            &format!("iso_label=\"LANARCH_{ed_code}_{kern_code}_{gpu_code}_"),
        )
        .replace(
            "iso_application=\"Lanarch Linux Live/Install Media\"",
            &format!(
                "iso_application=\"Lanarch Linux {} ({}, {}) Live/Install Media\"",
                edition.display_name(),
                kernel.package_name(),
                gpu.display_name()
            ),
        );
    if !edition.is_headless() {
        updated = updated.replace(
            "[\"/usr/local/bin/lunar-toolbox\"]=\"0:0:755\"",
            "[\"/usr/local/bin/lunar-toolbox\"]=\"0:0:755\"\n    [\"/usr/local/bin/lunar-toolbox-gui\"]=\"0:0:755\"",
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
    fn renders_packages_for_kernels_and_gpus() {
        let base = "base\nlinux\nlinux-firmware\n";
        let ed = "hyprland\nwaybar\n";

        let amd_linux = render_packages(
            base,
            ed,
            DesktopEdition::Hyprland,
            KernelFlavor::Linux,
            GpuProfile::AmdIntel,
        );
        assert!(amd_linux.contains("\nlinux\n"));
        assert!(amd_linux.contains("vulkan-radeon"));
        assert!(!amd_linux.contains("nvidia-dkms"));

        let nv_zen = render_packages(
            base,
            ed,
            DesktopEdition::Hyprland,
            KernelFlavor::Zen,
            GpuProfile::Nvidia,
        );
        assert!(nv_zen.contains("\nlinux-zen\n"));
        assert!(nv_zen.contains("linux-zen-headers"));
        assert!(nv_zen.contains("nvidia-dkms"));
        assert!(nv_zen.contains("nvidia-prime"));
        assert!(nv_zen.contains("vulkan-intel"));
        assert!(!nv_zen.lines().any(|l| l == "linux"));
    }

    #[test]
    fn patches_profiledef_within_iso9660_label_limit() {
        let sample = "iso_name=\"lanarch\"\niso_label=\"LANARCH_202612\"\niso_application=\"Lanarch Linux Live/Install Media\"\n";
        for ed in DesktopEdition::ALL {
            for kern in KernelFlavor::ALL {
                for gpu in GpuProfile::ALL {
                    let patched = patch_profiledef_str(sample, ed, kern, gpu);
                    let expected_name =
                        format!("iso_name=\"lanarch-{}-{}-{}\"", ed.id(), kern.id(), gpu.id());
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
    }
}
