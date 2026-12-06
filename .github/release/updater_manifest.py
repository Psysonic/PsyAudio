"""Writes latest.json for the in-app updater once a release is published.

    python .github/release/updater_manifest.py TAG

The Windows installer that ships is code-signed on a PC and replaces the CI build on the draft,
so its updater signature has to be made over that very file: this script downloads it, refuses
an installer without an Authenticode signature (that is the unsigned CI build), signs it with the
updater key (`tauri signer sign`) and uploads the .sig. The other systems' .sig files come from
the CI build. Then it writes latest.json (version, the WHATS_NEW.md section as notes, which the update
dialog shows; one entry per package) and uploads it; the apps read it at .../releases/latest/download/latest.json.

Needs gh, npx (npm ci first), GH_TOKEN, TAURI_SIGNING_PRIVATE_KEY and
TAURI_SIGNING_PRIVATE_KEY_PASSWORD. Safe to run again: every upload replaces the file.
"""
import datetime
import importlib.util
import json
import os
import pathlib
import struct
import subprocess
import sys
import tempfile

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
REPO = os.environ.get("GITHUB_REPOSITORY", "Psysonic/PsyAudio")


def _release_notes():
    spec = importlib.util.spec_from_file_location("release_notes", HERE / "release_notes.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def authenticode_size(buf: bytes) -> int:
    """Size of the Authenticode certificate table of a Windows executable, 0 when unsigned
    (PE format: e_lfanew at 0x3c, "PE\\0\\0", 20-byte COFF header, then the optional header whose
    data directories start 96 (PE32) or 112 (PE32+) bytes in; the certificate table is entry 4)."""
    if len(buf) < 0x40 or buf[:2] != b"MZ":
        raise ValueError("not a Windows program (no MZ header)")
    pe = struct.unpack_from("<I", buf, 0x3C)[0]
    if pe + 24 > len(buf) or buf[pe:pe + 4] != b"PE\0\0":
        raise ValueError("not a Windows program (no PE signature)")
    opt = pe + 24
    magic = struct.unpack_from("<H", buf, opt)[0]
    dirs = {0x10B: 96, 0x20B: 112}.get(magic)
    if dirs is None:
        raise ValueError(f"unknown PE optional header 0x{magic:x}")
    entry = opt + dirs + 4 * 8
    if entry + 8 > len(buf):
        raise ValueError("PE optional header cut short")
    offset, size = struct.unpack_from("<II", buf, entry)
    return size if offset and size else 0


def packages(version: str) -> dict[str, list[str]]:
    """Release file → the updater targets it serves. A target with the bundle type wins over the
    plain one; the macOS app is universal, so it serves both processors."""
    return {
        f"PsyAudio-Setup-{version}.exe": ["windows-x86_64"],
        f"PsyAudio-{version}-macOS.app.tar.gz": ["darwin-x86_64", "darwin-aarch64"],
        f"PsyAudio-{version}-x86_64.AppImage": ["linux-x86_64-appimage", "linux-x86_64"],
        f"psyaudio_{version}_amd64.deb": ["linux-x86_64-deb"],
        f"psyaudio-{version}-1.x86_64.rpm": ["linux-x86_64-rpm"],
    }


def _read(path: pathlib.Path) -> str:
    return path.read_text(encoding="utf-8") if path.exists() else ""


def release_text(whats_new: str, changelog: str, version: str) -> str:
    """What the update dialog shows: the plain-words section of WHATS_NEW.md, which every
    release has (whats_new.py); the CHANGELOG.md section only for a release from before it."""
    rn = _release_notes()
    return rn.section(whats_new, version) or rn.section(changelog, version)


def manifest(version: str, notes: str, pub_date: str, tag: str, signatures: dict[str, str]) -> dict:
    """latest.json: an entry for every package whose signature is there (an entry without one
    would make the updater reject the whole file)."""
    platforms = {}
    for name, targets in packages(version).items():
        sig = signatures.get(name, "").strip()
        if not sig:
            continue
        url = f"https://github.com/{REPO}/releases/download/{tag}/{name}"
        for target in targets:
            platforms[target] = {"signature": sig, "url": url}
    return {"version": version, "notes": notes, "pub_date": pub_date, "platforms": platforms}


def _run(*cmd: str) -> None:
    # npx is npx.cmd on Windows: a shell finds it there
    subprocess.run(cmd, check=True, shell=os.name == "nt")


def main(argv: list[str]) -> int:
    if len(argv) != 2 or not argv[1].startswith("v"):
        print(__doc__, file=sys.stderr)
        return 2
    tag = argv[1]
    version = tag[1:]
    for var in ("TAURI_SIGNING_PRIVATE_KEY", "TAURI_SIGNING_PRIVATE_KEY_PASSWORD"):
        if var not in os.environ:
            print(f"{var} is not set", file=sys.stderr)
            return 1
    work = pathlib.Path(tempfile.mkdtemp(prefix="psyaudio-updater-"))
    setup = f"PsyAudio-Setup-{version}.exe"
    _run("gh", "release", "download", tag, "--repo", REPO, "--dir", str(work), "--clobber",
         "--pattern", setup, "--pattern", "*.sig")
    exe = work / setup
    if not exe.exists():
        print(f"{setup} is not attached to {tag}", file=sys.stderr)
        return 1
    if authenticode_size(exe.read_bytes()) == 0:
        print(f"{setup} on {tag} has no Authenticode signature: that is the unsigned CI build. "
              "Upload the signed installer, then run this again.", file=sys.stderr)
        return 1
    _run("npx", "tauri", "signer", "sign", str(exe))
    _run("gh", "release", "upload", tag, "--repo", REPO, "--clobber", str(exe) + ".sig")

    signatures = {}
    for name in packages(version):
        sig = work / f"{name}.sig"
        if sig.exists():
            signatures[name] = sig.read_text(encoding="utf-8")
        else:
            print(f"::warning::{name}.sig is missing: that package gets no in-app update")
    notes = release_text(_read(ROOT / "WHATS_NEW.md"), _read(ROOT / "CHANGELOG.md"), version)
    now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    out = work / "latest.json"
    out.write_text(json.dumps(manifest(version, notes, now, tag, signatures), indent=2) + "\n", encoding="utf-8")
    _run("gh", "release", "upload", tag, "--repo", REPO, "--clobber", str(out))
    print(out.read_text(encoding="utf-8"))
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
