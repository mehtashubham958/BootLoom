#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJECT_ROOT="$(cd "$SCRIPT_DIR/.." && pwd)"
RUSTUP_CACHE="${BOOTLOOM_WIN_RUSTUP_CACHE:-/tmp/bootloom-win-rustup}"
CARGO_BIN_CACHE="${BOOTLOOM_WIN_CARGO_CACHE:-/tmp/bootloom-win-cargo}"
mkdir -p "$RUSTUP_CACHE" "$CARGO_BIN_CACHE" "$HOME/.cargo/registry" "$HOME/.cargo/git"

echo "[BootLoom] Building Windows x86_64 (.exe + NSIS installer) via Docker..."

docker run --rm -i \
  -e HOST_UID="$(id -u)" \
  -e HOST_GID="$(id -g)" \
  -e RUSTUP_HOME="/opt/rustup" \
  -e CARGO_HOME="/opt/cargo" \
  -e CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER="x86_64-w64-mingw32-gcc" \
  -e CC_x86_64_pc_windows_gnu="x86_64-w64-mingw32-gcc" \
  -e CXX_x86_64_pc_windows_gnu="x86_64-w64-mingw32-g++" \
  -v "$PROJECT_ROOT:/work" \
  -v "$RUSTUP_CACHE:/opt/rustup" \
  -v "$CARGO_BIN_CACHE:/opt/cargo" \
  -v "$HOME/.cargo/registry:/opt/cargo/registry" \
  -v "$HOME/.cargo/git:/opt/cargo/git" \
  -w /work \
  debian:trixie-slim sh -s <<'EOF'
set -eu
export PATH="/opt/cargo/bin:$PATH"

apt-get update
DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
  mingw-w64 \
  nsis \
  nodejs \
  npm \
  curl \
  ca-certificates \
  pkg-config \
  libssl-dev

if [ ! -x /opt/cargo/bin/rustup ]; then
  curl -fsSL https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain stable
fi
rustup target add x86_64-pc-windows-gnu

npm ci --no-audit --no-fund
cargo build --release --target x86_64-pc-windows-gnu -p bootloom-cli
npm run tauri build -- --target x86_64-pc-windows-gnu --bundles nsis

chown -R "${HOST_UID:-1000}:${HOST_GID:-1000}" /work/target/x86_64-pc-windows-gnu /work/node_modules /work/dist 2>/dev/null || true
ls -lh /work/target/x86_64-pc-windows-gnu/release/bootloom-app.exe \
       /work/target/x86_64-pc-windows-gnu/release/bootloom-cli.exe \
       /work/target/x86_64-pc-windows-gnu/release/bundle/nsis/*.exe
EOF
