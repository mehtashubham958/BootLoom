#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
RUSTUP_CACHE="${BOOTLOOM_LNX_RUSTUP_CACHE:-/tmp/bootloom-lnx-rustup}"
CARGO_BIN_CACHE="${BOOTLOOM_LNX_CARGO_CACHE:-/tmp/bootloom-lnx-cargo}"
BUNDLES="${BOOTLOOM_LNX_BUNDLES:-deb,appimage}"
mkdir -p "$RUSTUP_CACHE" "$CARGO_BIN_CACHE" "$HOME/.cargo/registry" "$HOME/.cargo/git"

echo "[BootLoom] Building Linux packages ($BUNDLES) + CLI via Docker (ubuntu:22.04)..."

docker run --rm -i \
  -e HOST_UID="$(id -u)" \
  -e HOST_GID="$(id -g)" \
  -e RUSTUP_HOME="/opt/rustup" \
  -e CARGO_HOME="/opt/cargo" \
  -e BUNDLES="$BUNDLES" \
  -v "$PROJECT_ROOT:/work" \
  -v "$RUSTUP_CACHE:/opt/rustup" \
  -v "$CARGO_BIN_CACHE:/opt/cargo" \
  -v "$HOME/.cargo/registry:/opt/cargo/registry" \
  -v "$HOME/.cargo/git:/opt/cargo/git" \
  -w /work \
  ubuntu:22.04 sh -s <<'EOF'
set -eu
export PATH="/opt/cargo/bin:$PATH"

apt-get update
DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  build-essential \
  pkg-config \
  libssl-dev \
  libwebkit2gtk-4.1-dev \
  libappindicator3-dev \
  librsvg2-dev \
  patchelf \
  squashfs-tools \
  rpm \
  file \
  curl \
  xz-utils \
  ca-certificates

if ! command -v node >/dev/null 2>&1 || [ "$(node -v | sed 's/^v//; s/\..*//')" -lt 20 ]; then
  curl -fsSL https://deb.nodesource.com/setup_20.x | bash -
  DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends nodejs
fi

if [ ! -x /opt/cargo/bin/rustup ]; then
  curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable
fi

npm ci --no-audit --no-fund
cargo build --release -p bootloom-cli
npm run tauri build -- --config src-tauri/tauri.linux.conf.json --bundles "$BUNDLES"

chown -R "${HOST_UID:-1000}:${HOST_GID:-1000}" /work/target /work/node_modules /work/dist 2>/dev/null || true
ls -lh /work/target/release/bootloom-cli \
       /work/target/release/bundle/deb/*.deb \
       /work/target/release/bundle/rpm/*.rpm \
       /work/target/release/bundle/appimage/*.AppImage 2>/dev/null || true
EOF
