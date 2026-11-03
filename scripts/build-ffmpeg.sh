#!/bin/sh
# Build the trimmed ffmpeg that Handoff bundles for its video overview (docs/plan-video.md):
# raw RGBA frames in on a pipe, H.264 (x264) in an MP4 out, and nothing else. No network
# protocols, no hardware or system libraries, statically linked.
#
#   scripts/build-ffmpeg.sh [target...]
#
# Targets (Tauri's sidecar names): aarch64-apple-darwin, x86_64-apple-darwin,
# x86_64-pc-windows-msvc (built with MinGW), x86_64-unknown-linux-gnu (built in Docker).
# Without targets, all four. Built on a Mac with Homebrew's nasm, pkgconf and mingw-w64, and
# Docker Desktop for Linux.
#
# Writes to $HANDOFF_FFMPEG_OUT (default /Volumes/Globx/handoff-ffmpeg/out): one binary per
# target, the source archives, the licences and SHA256SUMS. Upload them to the release
# ffmpeg-<version> of LikeClockworkOrg/handoff-ffmpeg and update scripts/fetch-ffmpeg.sh's sums;
# CI then downloads them.
set -eu
cd "$(dirname "$0")/.."
repo=$(pwd)

FFMPEG_VERSION=9.0.2
FFMPEG_SHA256=8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e
# FFmpeg's release signing key; the archive's signature is checked against it.
FFMPEG_KEY=FCF986EA15E6E293A5644F10B4322F04D67658D8
X264_COMMIT=b35605ace3ddf7c1a5d67a2eb553f034aef41d55
X264_SHA256=6eeb82934e69fd51e043bd8c5b0d152839638d1ce7aa4eea65a3fedcf83ff224

work=${HANDOFF_FFMPEG_WORK:-/Volumes/Globx/handoff-ffmpeg}
out=${HANDOFF_FFMPEG_OUT:-$work/out}
dl=$work/downloads
mkdir -p "$dl" "$out"

ffmpeg_tar=ffmpeg-$FFMPEG_VERSION.tar.xz
x264_tar=x264-$X264_COMMIT.tar.bz2

fetch() { # url file sha256
  [ -f "$dl/$2" ] || curl -fsSL -o "$dl/$2" "$1"
  echo "$3  $dl/$2" | shasum -a 256 -c - >/dev/null || { echo "error: $2 does not match its checksum" >&2; exit 1; }
}
fetch "https://ffmpeg.org/releases/$ffmpeg_tar" "$ffmpeg_tar" "$FFMPEG_SHA256"
fetch "https://code.videolan.org/videolan/x264/-/archive/$X264_COMMIT/$x264_tar" "$x264_tar" "$X264_SHA256"
[ -f "$dl/$ffmpeg_tar.asc" ] || curl -fsSL -o "$dl/$ffmpeg_tar.asc" "https://ffmpeg.org/releases/$ffmpeg_tar.asc"
gnupg=$(mktemp -d)
trap 'rm -rf "$gnupg"' EXIT
curl -fsSL https://ffmpeg.org/ffmpeg-devel.asc | GNUPGHOME=$gnupg gpg --quiet --import 2>/dev/null
GNUPGHOME=$gnupg gpg --status-fd 1 --verify "$dl/$ffmpeg_tar.asc" "$dl/$ffmpeg_tar" 2>/dev/null \
  | grep -q "VALIDSIG $FFMPEG_KEY" || { echo "error: $ffmpeg_tar is not signed by FFmpeg's release key" >&2; exit 1; }

# What ffmpeg is built with. Anything else stays out, the network included.
FFMPEG_FLAGS="--disable-everything --disable-autodetect --disable-network --disable-doc
  --disable-debug --disable-ffplay --disable-ffprobe --enable-ffmpeg --enable-small
  --enable-static --disable-shared --enable-gpl --enable-libx264 --enable-encoder=libx264
  --enable-decoder=rawvideo --enable-demuxer=rawvideo --enable-muxer=mp4
  --enable-protocol=file,pipe,fd --enable-filter=buffer,buffersink,format,scale,null
  --enable-swscale --pkg-config-flags=--static"

# Unpack fresh sources into $1.
unpack() {
  rm -rf "$1" && mkdir -p "$1"
  tar -xJf "$dl/$ffmpeg_tar" -C "$1"
  tar -xjf "$dl/$x264_tar" -C "$1"
  mv "$1/x264-$X264_COMMIT" "$1/x264"
  mv "$1/ffmpeg-$FFMPEG_VERSION" "$1/ffmpeg"
}

build_mac() { # aarch64|x86_64
  arch=$1
  target=$arch-apple-darwin
  dir=$work/build/$target
  prefix=$dir/prefix
  unpack "$dir"
  flags="-arch $([ "$arch" = aarch64 ] && echo arm64 || echo x86_64) -mmacosx-version-min=12.0"
  cross=""
  [ "$(uname -m)" = arm64 ] && [ "$arch" = x86_64 ] && cross="--enable-cross-compile"
  (cd "$dir/x264" && CC=clang ./configure --prefix="$prefix" --host="$target" --enable-static \
    --disable-cli --enable-pic --extra-cflags="$flags" --extra-ldflags="$flags" && make -j8 && make install)
  # shellcheck disable=SC2086
  (cd "$dir/ffmpeg" && PKG_CONFIG_PATH=$prefix/lib/pkgconfig ./configure --prefix="$prefix" \
    --cc=clang --arch="$arch" --target-os=darwin $cross $FFMPEG_FLAGS \
    --extra-cflags="$flags -I$prefix/include" --extra-ldflags="$flags -L$prefix/lib" \
    && make -j8 && make install)
  cp "$prefix/bin/ffmpeg" "$out/ffmpeg-$target"
  strip "$out/ffmpeg-$target"
}

build_windows() {
  target=x86_64-pc-windows-msvc
  dir=$work/build/$target
  prefix=$dir/prefix
  unpack "$dir"
  (cd "$dir/x264" && ./configure --prefix="$prefix" --host=x86_64-w64-mingw32 \
    --cross-prefix=x86_64-w64-mingw32- --enable-static --disable-cli --enable-pic \
    && make -j8 && make install)
  # shellcheck disable=SC2086
  (cd "$dir/ffmpeg" && PKG_CONFIG_PATH=$prefix/lib/pkgconfig ./configure --prefix="$prefix" \
    --enable-cross-compile --arch=x86_64 --target-os=mingw32 --cross-prefix=x86_64-w64-mingw32- \
    --pkg-config=pkg-config $FFMPEG_FLAGS --extra-cflags="-I$prefix/include" \
    --extra-ldflags="-L$prefix/lib -static" && make -j8 && make install)
  cp "$prefix/bin/ffmpeg.exe" "$out/ffmpeg-$target.exe"
  x86_64-w64-mingw32-strip "$out/ffmpeg-$target.exe"
}

build_linux() {
  target=x86_64-unknown-linux-gnu
  # Built on the same Ubuntu as the Linux release, so it needs no newer C library than the app.
  docker run --rm --platform linux/amd64 \
    -v "$dl:/dl:ro" -v "$out:/out" -v "$repo/scripts/build-ffmpeg.sh:/build-ffmpeg.sh:ro" \
    -e HANDOFF_FFMPEG_IN_DOCKER=1 -e FFMPEG_FLAGS="$FFMPEG_FLAGS" ubuntu:24.04 sh -c '
      set -eu
      apt-get update -qq && apt-get install -y -qq build-essential nasm pkg-config xz-utils bzip2 >/dev/null
      mkdir -p /w && cd /w
      tar -xJf /dl/'"$ffmpeg_tar"' && tar -xjf /dl/'"$x264_tar"'
      p=/w/prefix
      (cd x264-'"$X264_COMMIT"' && ./configure --prefix=$p --enable-static --disable-cli --enable-pic && make -j8 && make install)
      (cd ffmpeg-'"$FFMPEG_VERSION"' && PKG_CONFIG_PATH=$p/lib/pkgconfig ./configure --prefix=$p $FFMPEG_FLAGS \
        --extra-cflags=-I$p/include --extra-ldflags=-L$p/lib && make -j8 && make install)
      cp $p/bin/ffmpeg /out/ffmpeg-'"$target"' && strip /out/ffmpeg-'"$target"''
}

targets=${*:-aarch64-apple-darwin x86_64-apple-darwin x86_64-pc-windows-msvc x86_64-unknown-linux-gnu}
for t in $targets; do
  echo "== $t"
  case $t in
    aarch64-apple-darwin) build_mac aarch64 ;;
    x86_64-apple-darwin) build_mac x86_64 ;;
    x86_64-pc-windows-msvc) build_windows ;;
    x86_64-unknown-linux-gnu) build_linux ;;
    *) echo "error: unknown target $t" >&2; exit 1 ;;
  esac
done

# The GPL asks for the exact source and the licences beside the binaries.
cp "$dl/$ffmpeg_tar" "$dl/$x264_tar" "$out/"
tar -xJOf "$dl/$ffmpeg_tar" "ffmpeg-$FFMPEG_VERSION/COPYING.GPLv2" > "$out/LICENSE-ffmpeg-GPLv2.txt"
tar -xjOf "$dl/$x264_tar" "x264-$X264_COMMIT/COPYING" > "$out/LICENSE-x264.txt"
cat > "$out/README.txt" <<EOF
ffmpeg $FFMPEG_VERSION with x264 (commit $X264_COMMIT), built for Handoff by
scripts/build-ffmpeg.sh from the source archives here. Licensed under the GNU GPL version 2 or
later (LICENSE-ffmpeg-GPLv2.txt, LICENSE-x264.txt).
Configured with: $(echo $FFMPEG_FLAGS)
EOF
(cd "$out" && shasum -a 256 ffmpeg-* x264-* LICENSE-* README.txt > SHA256SUMS && cat SHA256SUMS)
