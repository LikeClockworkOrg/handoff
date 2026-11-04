# The Linux CI job's machine, for scripts/linux-check.sh: Ubuntu 24.04 with the packages
# .github/workflows/ci.yml installs, Rust stable and Node 22. Also the image
# scripts/linux-release.sh builds the installers in (file and xdg-utils are for the AppImage).
FROM ubuntu:24.04
ENV DEBIAN_FRONTEND=noninteractive
RUN apt-get update && apt-get install -y --no-install-recommends \
      build-essential curl ca-certificates git pkg-config rsync file xdg-utils \
      libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf \
      libxcb1-dev libxrandr-dev libdbus-1-dev libpipewire-0.3-dev \
      libx11-dev libxtst-dev libxi-dev libxdo-dev \
      libasound2-dev libclang-dev cmake libgbm-dev \
    && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL https://deb.nodesource.com/setup_22.x | bash - && apt-get install -y nodejs && rm -rf /var/lib/apt/lists/*
ENV RUSTUP_HOME=/usr/local/rustup CARGO_HOME=/usr/local/cargo PATH=/usr/local/cargo/bin:$PATH
RUN curl -fsSL https://sh.rustup.rs | sh -s -- -y --profile minimal --default-toolchain stable
