#!/usr/bin/env bash
# Checks that the shipped encoder programs write what PsyAudio asks of them, with the arguments
# PsyAudio passes (crates/core/src/encode.rs), and that FFmpeg reads the result back.
# Usage: check_encoders.sh FOLDER  (holds ffmpeg, mac, mpcenc and sox, .exe on Windows)
set -euo pipefail

dir=${1:?folder with the programs}
exe=
[ -f "$dir/ffmpeg.exe" ] && exe=.exe
ff=$dir/ffmpeg$exe
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

fail() { echo "::error::$*" >&2; exit 1; }
# the decoded audio as one checksum
pcm_md5() { "$ff" -hide_banner -loglevel error -i "$1" -map 0:a -f s16le -acodec pcm_s16le - | shasum -a 256 | cut -d' ' -f1; }

# the shipped FFmpeg has no test sources (lavfi): SoX makes the tone
"$dir/sox$exe" -n -r 44100 -c 2 -b 16 "$work/in.wav" synth 3 sine 440 || fail "sox could not make a test tone"

# APE is lossless: the decoded audio must be the same
"$dir/mac$exe" "$work/in.wav" "$work/out.ape" -c2000 >/dev/null 2>&1 || fail "mac could not compress"
[ "$(pcm_md5 "$work/in.wav")" = "$(pcm_md5 "$work/out.ape")" ] || fail "mac: the APE file does not decode to the original"

"$dir/mpcenc$exe" --standard --overwrite "$work/in.wav" "$work/out.mpc" >/dev/null 2>&1 || fail "mpcenc could not encode"
"$ff" -hide_banner -loglevel error -i "$work/out.mpc" -f s16le -acodec pcm_s16le - >/dev/null || fail "mpcenc: FFmpeg cannot read the Musepack file"

"$dir/sox$exe" "$work/in.wav" --no-glob -t dsf "$work/out.dsf" rate -v 2822400 sdm >/dev/null 2>&1 || fail "sox could not write DSD"
"$ff" -hide_banner -loglevel error -i "$work/out.dsf" -f s16le -acodec pcm_s16le - >/dev/null || fail "sox: FFmpeg cannot read the DSF file"

for p in mac mpcenc sox; do ls -l "$dir/$p$exe"; done
echo "mac, mpcenc and sox work"
