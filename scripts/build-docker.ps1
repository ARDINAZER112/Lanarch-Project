# Build Lanarch Linux bootable ISO(s) from Windows using Docker Desktop (Linux containers).
param(
    [ValidateSet("all", "user", "user-amd-intel", "user-nvidia", "server", "server-xfce")]
    [string]$Iso = "all",

    [ValidateSet("linux", "zen")]
    [string]$Kernel = "linux"
)

$ErrorActionPreference = "Stop"

$RootDir = (Resolve-Path "$PSScriptRoot\..").Path
$OutDir = Join-Path $RootDir "out"
if (-not (Test-Path $OutDir)) {
    New-Item -ItemType Directory -Path $OutDir | Out-Null
}

Write-Host "==> Building Arch Linux + Rust ISO builder container..." -ForegroundColor Cyan
docker build -t lanarch-builder $RootDir

Write-Host "==> Building Lanarch ISO target '$Iso' (live kernel '$Kernel') inside privileged container..." -ForegroundColor Cyan
docker run --rm --privileged `
    -e "ISO_TARGET=$Iso" `
    -e "LIVE_KERNEL=$Kernel" `
    -v "${OutDir}:/lanarch/out" `
    lanarch-builder

Write-Host "==> Done! Check $OutDir for the generated .iso file(s)." -ForegroundColor Green
