#!/usr/bin/env bash
# shellcheck disable=SC2034

iso_name="lanarch"
iso_label="LANARCH_$(date --date="@${SOURCE_DATE_EPOCH:-$(date +%s)}" +%Y%m)"
iso_publisher="Lanarch Project <https://lanarch.local>"
iso_application="Lanarch Linux Live/Install Media"
iso_version="$(date --date="@${SOURCE_DATE_EPOCH:-$(date +%s)}" +%Y.%m.%d)"
install_dir="arch"
buildmodes=('iso')
bootmodes=(
    'bios.syslinux.mbr'
    'bios.syslinux.eltorito'
    'uefi-x64.systemd-boot.esp'
    'uefi-x64.systemd-boot.eltorito'
)
arch="x86_64"
pacman_conf="pacman.conf"
airootfs_image_type="squashfs"
airootfs_image_tool_options=('-comp' 'xz' '-Xbcj' 'x86' '-b' '1M')
bootstrap_tarball_compression=('zstd' '-c' '-T0' '--auto-threads=logical' '--long' '-19')

file_permissions=(
    ["/etc/sudoers.d/wheel"]="0:0:440"
    ["/root"]="0:0:750"
    ["/usr/local/bin/lanarch-live-setup"]="0:0:755"
    ["/usr/local/bin/lanarchctl"]="0:0:755"
    ["/usr/local/bin/lanarch-install"]="0:0:755"
    ["/usr/local/bin/lanarchd"]="0:0:755"
    ["/usr/local/bin/lunar-toolbox"]="0:0:755"
)
