#!/bin/bash
# Type-check the whole app for Windows on this Mac, for when CI cannot run and to try Windows
# changes before pushing. It compiles nothing that runs: CI's Windows job builds and tests.
#
#   scripts/windows-check.sh
#
# Needs MinGW (brew install mingw-w64) and the target (rustup target add x86_64-pc-windows-gnu).
# The GNU target stands in for MSVC: the Rust code is the same; only the C toolchain differs.

set -eu
cd "$(dirname "$0")/.."
command -v x86_64-w64-mingw32-gcc >/dev/null || { echo "missing: brew install mingw-w64"; exit 1; }
# Whisper's bindings are generated against the C headers, which come from MinGW here.
INC=$(dirname "$(find "$(brew --prefix mingw-w64)/" -path "*x86_64-w64-mingw32/include/stdio.h" | head -n 1)")
export BINDGEN_EXTRA_CLANG_ARGS_x86_64_pc_windows_gnu="--target=x86_64-w64-mingw32 -I$INC"
# Tauri checks the bundled ffmpeg is there, under the name of the target being built.
scripts/fetch-ffmpeg.sh x86_64-pc-windows-msvc >/dev/null
cp src-tauri/binaries/handoff-ffmpeg-x86_64-pc-windows-msvc.exe src-tauri/binaries/handoff-ffmpeg-x86_64-pc-windows-gnu.exe
cargo check --target x86_64-pc-windows-gnu --workspace --tests "$@"
