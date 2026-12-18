#!/usr/bin/env bash
# Builds Betty's own FFmpeg: only what Betty needs to read rushes (camera
# codecs and containers) and to make the light preview, nothing else.
# A few MB instead of the ~80 MB of a full FFmpeg.
#
#   scripts/ffmpeg.sh mac       # universal binary (Apple Silicon + Intel), on a Mac
#   scripts/ffmpeg.sh windows   # cross-built from Linux (needs mingw-w64, nasm)
#   scripts/ffmpeg.sh linux     # for development
#
# Output: app/src-tauri/binaries/ffmpeg-<target> (what Tauri bundles next
# to Betty). Built once: delete the file to rebuild.
# Mac: H.264 preview with the Mac's hardware encoder (LGPL build).
# Windows: x264 (GPL, like Betty) since its hardware encoders vary.
set -euo pipefail

FFMPEG_VERSION=7.1.1
X264_REF=stable
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/app/src-tauri/binaries"
WORK="${BETTY_FFMPEG_WORK:-$HOME/.cache/betty-ffmpeg}"
JOBS="$(getconf _NPROCESSORS_ONLN 2>/dev/null || echo 4)"
mkdir -p "$OUT" "$WORK"

fetch() { # url file
  [ -s "$WORK/$2" ] || curl -fL --retry 3 -o "$WORK/$2" "$1"
}

source_dir() { # fresh FFmpeg source tree in $WORK/$1
  fetch "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz" ffmpeg.tar.xz
  rm -rf "$WORK/$1" && mkdir -p "$WORK/$1"
  tar -xJf "${FFMPEG_TARBALL:-$WORK/ffmpeg.tar.xz}" -C "$WORK/$1" --strip-components 1
}

# What Betty reads: camera video and sound, the usual containers.
COMMON=(
  --disable-everything --disable-autodetect --disable-doc --disable-debug
  --disable-ffplay --disable-ffprobe --disable-network --disable-avdevice --disable-postproc
  --enable-static --disable-shared --pkg-config-flags=--static
  --enable-protocol=file,pipe
  --enable-demuxer=mov,mxf,wav,w64,mp3,aac,ac3,eac3,flac,ogg,avi,matroska,mpegts,mpegps
  --enable-decoder=h264,hevc,prores,dnxhd,mjpeg,mpeg2video,mpeg4,vp9,aac,aac_latm,mp3,mp3float,ac3,eac3,alac,flac,opus,vorbis
  --enable-decoder=pcm_s16le,pcm_s16be,pcm_s24le,pcm_s24be,pcm_s32le,pcm_s32be,pcm_f32le,pcm_f32be,pcm_f64le,pcm_u8,pcm_alaw,pcm_mulaw
  --enable-parser=h264,hevc,aac,ac3,mpegaudio,mjpeg,mpeg4video,mpegvideo,dnxhd,vp9,flac,opus,vorbis
  --enable-encoder=aac,mjpeg,rawvideo
  --enable-muxer=mp4,mjpeg,rawvideo
  --enable-filter=scale,format,setsar,trim,hstack,aresample,aformat,anull,null,atrim,pan,amerge,transpose,hflip,vflip
  --enable-swscale --enable-swresample
)

mac() {
  local dst="$OUT/ffmpeg-universal-apple-darwin"
  [ -x "$dst" ] && { echo "already built: $dst"; return; }
  for arch in arm64 x86_64; do
    source_dir "mac-$arch"
    local extra=()
    # Intel slice cross-built without assembly: decoding goes to the
    # hardware anyway (VideoToolbox).
    [ "$arch" = x86_64 ] && extra=(--enable-cross-compile --disable-x86asm)
    (cd "$WORK/mac-$arch" && ./configure "${COMMON[@]}" "${extra[@]}" \
      --arch="$arch" --target-os=darwin --cc="clang -arch $arch" \
      --extra-cflags="-mmacosx-version-min=11.0" --extra-ldflags="-mmacosx-version-min=11.0" \
      --enable-videotoolbox --enable-encoder=h264_videotoolbox \
      --enable-hwaccel=h264_videotoolbox,hevc_videotoolbox,prores_videotoolbox \
      && make -j"$JOBS" ffmpeg)
  done
  lipo -create "$WORK/mac-arm64/ffmpeg" "$WORK/mac-x86_64/ffmpeg" -output "$dst"
  strip -x "$dst" || true
  # Plain builds (`cargo tauri build` without --target) look for these.
  cp "$dst" "$OUT/ffmpeg-aarch64-apple-darwin"
  cp "$dst" "$OUT/ffmpeg-x86_64-apple-darwin"
  ls -lh "$dst"
}

windows() {
  local dst="$OUT/ffmpeg-x86_64-pc-windows-msvc.exe"
  [ -x "$dst" ] && { echo "already built: $dst"; return; }
  local cross=x86_64-w64-mingw32- prefix="$WORK/win-prefix"
  fetch "https://code.videolan.org/videolan/x264/-/archive/$X264_REF/x264-$X264_REF.tar.bz2" x264.tar.bz2
  rm -rf "$WORK/x264" && mkdir -p "$WORK/x264"
  tar -xf "${X264_TARBALL:-$WORK/x264.tar.bz2}" -C "$WORK/x264" --strip-components 1
  (cd "$WORK/x264" && ./configure --host=x86_64-w64-mingw32 --cross-prefix=$cross --prefix="$prefix" \
    --enable-static --disable-cli --disable-opencl --bit-depth=8 --chroma-format=420 \
    && make -j"$JOBS" && make install)
  source_dir win
  (cd "$WORK/win" && PKG_CONFIG_PATH="$prefix/lib/pkgconfig" ./configure "${COMMON[@]}" \
    --arch=x86_64 --target-os=mingw32 --cross-prefix=$cross --enable-cross-compile --pkg-config=pkg-config \
    --enable-gpl --enable-libx264 --enable-encoder=libx264 \
    --enable-d3d11va --enable-dxva2 \
    --enable-hwaccel=h264_d3d11va,h264_d3d11va2,hevc_d3d11va,hevc_d3d11va2,h264_dxva2,hevc_dxva2 \
    --extra-cflags="-I$prefix/include" --extra-ldflags="-L$prefix/lib -static" \
    && make -j"$JOBS" ffmpeg.exe)
  cp "$WORK/win/ffmpeg.exe" "$dst"
  ${cross}strip "$dst" || true
  ls -lh "$dst"
}

linux() {
  local dst="$OUT/ffmpeg-$(uname -m)-unknown-linux-gnu"
  [ -x "$dst" ] && { echo "already built: $dst"; return; }
  source_dir linux
  (cd "$WORK/linux" && ./configure "${COMMON[@]}" && make -j"$JOBS" ffmpeg)
  cp "$WORK/linux/ffmpeg" "$dst" && strip "$dst"
  ls -lh "$dst"
}

case "${1:-}" in
  mac | windows | linux) "$1" ;;
  *) echo "usage: $0 mac|windows|linux" >&2; exit 1 ;;
esac
