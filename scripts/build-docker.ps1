# Build Lanarch Linux bootable ISO(s) from Windows using Docker Desktop (Linux containers).
param(
    [ValidateSet("all", "hyprland", "gnome", "server", "server-xfce")]
    [string]$Edition = "all",

    [ValidateSet("all", "linux", "zen")]
    [string]$Kernel = "all",

    [ValidateSet("all", "amd-intel", "nvidia")]
    [string]$Gpu = "all"
)

$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path "$PSScriptRoot\..").Path
$OutDir = Join-Path $RootDir "out"
if (-not (Test-Path $OutDir)) {
    New-Item -ItemType Directory -Path $OutDir | Out-Null
}

Write-Host "==> Building Arch Linux + Rust ISO builder container..." -ForegroundColor Cyan
docker build -t lanarch-builder $RootDir

Write-Host "==> Building Lanarch edition '$Edition' (kernel '$Kernel', gpu '$Gpu') inside privileged container..." -ForegroundColor Cyan
docker run --rm --privileged `
    -e "EDITION=$Edition" `
    -e "KERNEL=$Kernel" `
    -e "GPU=$Gpu" `
    -v "${OutDir}:/lanarch/out" `
    lanarch-builder

Write-Host "==> Done! Check $OutDir for the generated .iso file(s)." -ForegroundColor Green
