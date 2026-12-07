FROM archlinux:latest

RUN pacman -Syu --noconfirm && \
    pacman -S --noconfirm --needed \
      archiso \
      rust \
      git \
      squashfs-tools \
      libisoburn \
      dosfstools \
      mtools \
      syslinux \
      edk2-ovmf && \
    pacman -Scc --noconfirm

WORKDIR /lanarch
COPY . .

CMD ["/bin/bash", "-c", "/lanarch/scripts/build-iso.sh \"${EDITION:-all}\" \"${KERNEL:-all}\" \"${GPU:-all}\""]
