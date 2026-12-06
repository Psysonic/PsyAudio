#!/usr/bin/env bash
# Builds the encoder programs that ship with PsyAudio beside FFmpeg, for the formats FFmpeg can't
# write: mac (Monkey's Audio, APE), mpcenc (Musepack) and sox (sox_ng, DSD).
# Usage: build_encoders.sh linux|windows|macos OUTPUT_FOLDER
# Like build_ffmpeg.sh: macos builds on a Mac for its own architecture; linux and windows
# (mingw-w64) build on Linux. Run it after build_ffmpeg.sh with the same OUTPUT_FOLDER.
# Result: OUTPUT_FOLDER/bin/mac, mpcenc and sox (.exe on Windows), their licenses in
# OUTPUT_FOLDER/licenses/ and the checked source archives in OUTPUT_FOLDER/sources/.
set -euo pipefail

MAC=1351
MAC_SHA256=0b00d993181bf75be0c279e9532c038680ad70b737f8ca19c5825762ef1b1705
MPC=r475
MPC_SHA256=a4b1742f997f83e1056142d556a8c20845ba764b70365ff9ccf2e3f81c427b2b
SOX=14.9.0.1
SOX_SHA256=0e17171b4a4963f431419c234ea81612bb4c5d2d44d934954abc0e4498d8863b

MAC_URL=https://monkeysaudio.com/files/MAC_${MAC}_SDK.zip
MPC_URL=https://files.musepack.net/source/musepack_src_$MPC.tar.gz
SOX_URL=https://codeberg.org/sox_ng/sox_ng/releases/download/sox_ng-$SOX/sox_ng-$SOX.tar.gz

target=${1:?linux, windows or macos}
mkdir -p "${2:?output folder}"
output=$(cd "$2" && pwd)
here=$(cd "$(dirname "$0")" && pwd)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
jobs=$(getconf _NPROCESSORS_ONLN)

exe=
cmake_platform=()
host=()
case "$target" in
    linux)
        export LDFLAGS="-static-libgcc -static-libstdc++"
        ;;
    windows)
        exe=.exe
        host=(--host=x86_64-w64-mingw32)
        # the posix variant of mingw-w64: Monkey's Audio uses std::thread, which the default
        # (win32 threads) of Ubuntu's mingw-w64 lacks; -static links winpthread in
        cmake_platform=(-DCMAKE_SYSTEM_NAME=Windows
            -DCMAKE_C_COMPILER=x86_64-w64-mingw32-gcc-posix -DCMAKE_CXX_COMPILER=x86_64-w64-mingw32-g++-posix
            -DCMAKE_RC_COMPILER=x86_64-w64-mingw32-windres)
        export LDFLAGS="-static"
        ;;
    macos)
        export MACOSX_DEPLOYMENT_TARGET=13.0
        export CFLAGS="-O2 -mmacosx-version-min=13.0"
        export CXXFLAGS="-O2 -mmacosx-version-min=13.0"
        export LDFLAGS="-mmacosx-version-min=13.0"
        ;;
    *) echo "unknown target: $target" >&2; exit 1 ;;
esac

# fetch URL SHA256: downloads and checks into the work folder, keeps a copy for the release
fetch() {
    local file
    file=$work/$(basename "$1")
    curl -fsSL --retry 3 -o "$file" "$1"
    echo "$2  $file" | shasum -a 256 -c -
    mkdir -p "$output/sources"
    cp "$file" "$output/sources/"
}

fetch "$MAC_URL" "$MAC_SHA256"
fetch "$MPC_URL" "$MPC_SHA256"
fetch "$SOX_URL" "$SOX_SHA256"
mkdir -p "$output/bin" "$output/licenses"

# Monkey's Audio: its own CMake project, only the command line program, linked statically
mkdir -p "$work/mac"
(cd "$work/mac" && unzip -q "$work/MAC_${MAC}_SDK.zip")
mac_includes=
if [ "$target" = windows ]; then
    # the SDK includes Windows headers in MSVC's spelling (Windows.h); mingw's are lower case and
    # Linux tells the two apart: links in the other spelling
    mingw=$(dirname "$(x86_64-w64-mingw32-gcc -print-file-name=include/windows.h)")
    [ -f "$mingw/windows.h" ] || mingw=/usr/x86_64-w64-mingw32/include
    mkdir -p "$work/mac-headers"
    grep -rhoE '#include *<[A-Za-z0-9_]+\.h>' "$work/mac/Source" "$work/mac/Shared" | sed -E 's/.*<(.*)>/\1/' | sort -u |
        while read -r h; do
            low=$(tr '[:upper:]' '[:lower:]' <<<"$h")
            if [ "$h" != "$low" ] && [ -f "$mingw/$low" ]; then
                ln -sf "$mingw/$low" "$work/mac-headers/$h"
                echo "header link: $h -> $low"
            fi
        done
    mac_includes="-I$work/mac-headers"
fi
cmake -S "$work/mac" -B "$work/mac-build" -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED=OFF -DBUILD_UTIL=ON \
    ${cmake_platform[@]+"${cmake_platform[@]}"} -DCMAKE_EXE_LINKER_FLAGS="${LDFLAGS:-}" \
    -DCMAKE_CXX_FLAGS="${CXXFLAGS:-} $mac_includes" -DCMAKE_C_FLAGS="${CFLAGS:-} $mac_includes"
cmake --build "$work/mac-build" --parallel "$jobs"
cp "$(find "$work/mac-build" -type f \( -name "mac$exe" -o -name "MAC$exe" \) | head -n 1)" "$output/bin/mac$exe"
cp "$work/mac/License.txt" "$output/licenses/MonkeysAudio-BSD.txt"

# Musepack: only mpcenc, with the CMake file in packaging/tools/mpcenc
tar -xzf "$work/musepack_src_$MPC.tar.gz" -C "$work"
cmake -S "$here/tools/mpcenc" -B "$work/mpc-build" -DCMAKE_BUILD_TYPE=Release -DMPC_SRC="$work/musepack_src_$MPC" \
    ${cmake_platform[@]+"${cmake_platform[@]}"} -DCMAKE_EXE_LINKER_FLAGS="${LDFLAGS:-}"
cmake --build "$work/mpc-build" --parallel "$jobs"
cp "$work/mpc-build/mpcenc$exe" "$output/bin/mpcenc$exe"
# mpcenc and its libraries are LGPL 2.1, as the headers of their sources say; the archive has no
# license file, so the header and the LGPL text that build_ffmpeg.sh put there go out with it
sed -n '1,/\*\//p' "$work/musepack_src_$MPC/mpcenc/mpcenc.c" > "$output/licenses/Musepack-LGPL-2.1.txt"
cat "$output/licenses/FFmpeg-LGPL-2.1.txt" >> "$output/licenses/Musepack-LGPL-2.1.txt"

# sox_ng: WAV in, DSF out with its sdm effect; no format libraries, no plugins
tar -xzf "$work/sox_ng-$SOX.tar.gz" -C "$work"
without=(oggvorbis opus flac amrwb amrnb wavpack sndio coreaudio alsa ao pulseaudio waveaudio sndfile oss
    sunaudio mp3 gsm lpc10 magic png ladspa id3tag lame mad twolame fftw speexdsp curl ffmpeg dolbyb)
(cd "$work/sox_ng-$SOX" && ./configure ${host[@]+"${host[@]}"} --disable-shared --enable-static --disable-dl \
    --disable-stack-protector "${without[@]/#/--without-}" \
    && make -j"$jobs" ${LDFLAGS:+LDFLAGS="-all-static $LDFLAGS"})
[ "$target" = windows ] && soxbin=$work/sox_ng-$SOX/src/sox_ng.exe || soxbin=$work/sox_ng-$SOX/src/sox_ng
cp "$soxbin" "$output/bin/sox$exe"
cp "$work/sox_ng-$SOX/COPYING" "$output/licenses/SoX-GPL-2.txt"

cat >> "$output/licenses/SOURCES.txt" <<EOF

The encoder programs beside FFmpeg are built from these sources with packaging/build_encoders.sh;
their archives are part of the same source download.

Monkey's Audio $MAC (mac)  $MAC_URL
Musepack $MPC (mpcenc)     $MPC_URL
sox_ng $SOX (sox)          $SOX_URL
EOF
