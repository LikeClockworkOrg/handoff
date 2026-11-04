#!/bin/bash
# Build the Windows installer on this Mac, without GitHub Actions: Handoff_<version>_x64-setup.exe
# (NSIS), as .github/workflows/release.yml makes it on windows-latest, for the same target
# (x86_64-pc-windows-msvc). Cross-compiled with cargo-xwin, which downloads Microsoft's C runtime
# and Windows SDK headers and libraries once (to ~/Library/Caches/cargo-xwin) and builds with
# clang-cl and lld-link. A few minutes once the cache is warm.
#
#   scripts/windows-release.sh      installer in target/x86_64-pc-windows-msvc/release/bundle/nsis/
#
# Needs, once: brew install nsis llvm lld ninja, and cargo install --locked cargo-xwin.
# Not made here: the .msi (WiX runs only on Windows). The installer is not code-signed, as on CI.

set -eu
cd "$(dirname "$0")/.."
ROOT=$(pwd)
for tool in makensis ninja cargo-xwin; do
  command -v "$tool" >/dev/null || { echo "missing: $tool (see the top of this script)" >&2; exit 1; }
done
LLVM=$(brew --prefix llvm)/bin
LLD=$(brew --prefix lld)/bin
[ -x "$LLVM/clang-cl" ] && [ -x "$LLD/lld-link" ] || { echo "missing: brew install llvm lld" >&2; exit 1; }
export PATH="$LLVM:$LLD:$PATH"

# whisper-rs-sys 0.15 decides what to link by the computer building it, not the target: built on a
# Mac it asks for its Mac-only BLAS library (ggml-blas) and leaves out advapi32. An empty
# ggml-blas archive in Windows' format satisfies the first; advapi32 is passed by hand (lld-link
# drops it when nothing uses it). The third thing it skips, the /utf-8 flag, is clang-cl's default.
SHIM=$ROOT/target/xwin-shim
mkdir -p "$SHIM"
[ -f "$SHIM/ggml-blas.lib" ] || "$LLVM/llvm-ar" --format=coff rcs "$SHIM/ggml-blas.lib"
export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUSTFLAGS="-L native=$SHIM -l advapi32"

# Tauri bundles the video encoder for the target being built.
scripts/fetch-ffmpeg.sh x86_64-pc-windows-msvc >/dev/null
npx tauri build --runner cargo-xwin --target x86_64-pc-windows-msvc --bundles nsis
ls -l target/x86_64-pc-windows-msvc/release/bundle/nsis/*.exe
