"""Checks that WHATS_NEW.md has the section of a version: no release is built without it.

    python .github/release/whats_new.py VERSION [OUT]

With OUT, the section is also written there: the release workflow attaches it to the release as
whats-new.md, which the app shows under "What's new" (as Psysonic does).

WHATS_NEW.md holds what PsyAudio shows under "What's new" and in the update dialog, in plain
words; it is written from the CHANGELOG.md section before a release. A release candidate
("1.2.0-rc.1") needs the section of its release ("1.2.0"). Exits with 1 if it is missing or empty.
"""
import importlib.util
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
WHATS_NEW = ROOT / "WHATS_NEW.md"


def _release_notes():
    spec = importlib.util.spec_from_file_location("release_notes", HERE / "release_notes.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def section(text: str, version: str) -> str:
    """The section of version (or of the release a candidate belongs to); empty if there is none."""
    return _release_notes().section(text, version.split("-")[0])


def check(text: str, version: str) -> str:
    body = section(text, version)
    if not body:
        raise ValueError(
            f"WHATS_NEW.md has no section for {version.split('-')[0]}: write it from the "
            "CHANGELOG.md section before the release"
        )
    return body


def main(argv: list[str]) -> int:
    if len(argv) not in (2, 3):
        print(__doc__, file=sys.stderr)
        return 2
    try:
        body = check(WHATS_NEW.read_text(encoding="utf-8") if WHATS_NEW.exists() else "", argv[1])
    except ValueError as e:
        print(f"::error::{e}", file=sys.stderr)
        return 1
    if len(argv) == 3:
        pathlib.Path(argv[2]).write_text(body + "\n", encoding="utf-8")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
