"""Tests for the release scripts; the CI runs them in the lint job:
python -m unittest discover -s .github/release -p "test_*.py"
"""
import importlib.util
import pathlib
import unittest

HERE = pathlib.Path(__file__).resolve().parent


def _load(name: str):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


bump_version = _load("bump_version")
release_notes = _load("release_notes")
check_changelog = _load("check_changelog")
updater_manifest = _load("updater_manifest")
whats_new = _load("whats_new")

MAIN = """# Changelog

Intro.

## [Unreleased]

### Added

- later
- feature

### Fixed

- bug

## [1.2.0] - 2026-01-02

### Added

- new
"""


class BumpVersionTests(unittest.TestCase):
    def test_next_version_skips_released_ones(self):
        self.assertEqual(bump_version.next_version("1.2.0", {"1.2.0"}), "1.2.1")
        self.assertEqual(bump_version.next_version("1.2.0", {"1.2.0", "1.2.1"}), "1.2.2")
        self.assertEqual(bump_version.next_version("1.2.1", {"1.2.0"}), "1.2.1")

    def test_first_release_takes_unreleased_without_a_bump(self):
        first = MAIN.replace("## [1.2.0] - 2026-01-02\n\n### Added\n\n- new\n", "")
        version, text = bump_version.next_changelog(first, "1.0.0", set(), "2026-02-03")
        self.assertEqual(version, "1.0.0")
        self.assertIn("## [Unreleased]\n\n## [1.0.0] - 2026-02-03\n\n### Added\n\n- later", text)

    def test_released_version_gets_the_next_patch(self):
        version, text = bump_version.next_changelog(MAIN, "1.2.0", {"1.2.0"}, "2026-02-03")
        self.assertEqual(version, "1.2.1")
        self.assertIn("## [1.2.1] - 2026-02-03", text)

    def test_replace_version_keeps_the_rest_of_the_line(self):
        package = '{\n  "name": "app",\n  "version": "1.2.0",\n  "dependencies": {\n    "x": {\n  "version": "9.9.9"\n'
        out = bump_version.replace_version(package, r'^  "version": "(?P<v>[^"]+)"', "1.2.1", 1)
        self.assertIn('  "version": "1.2.1",\n', out)
        self.assertIn('  "version": "9.9.9"', out)
        toml = '[package]\nversion = "1.2.0"\n\n[tool]\ntarget-version = "x"\n'
        self.assertEqual(bump_version.replace_version(toml, r'^version = "(?P<v>[^"]+)"$', "1.2.1"),
                         '[package]\nversion = "1.2.1"\n\n[tool]\ntarget-version = "x"\n')

    def test_replace_version_without_a_match_is_an_error(self):
        with self.assertRaises(ValueError):
            bump_version.replace_version("nothing", r'^version = "(?P<v>[^"]+)"$', "1.2.1")

    def test_version_files_are_filled_in(self):
        # the template ships with VERSION_FILES commented out; a set-up repo must have entries
        if not bump_version.VERSION_FILES:
            self.skipTest("VERSION_FILES still empty (template)")
        self.assertRegex(bump_version.current_version(), r"^\d+\.\d+\.\d+$")

    def test_unreleased_becomes_the_new_section(self):
        text = bump_version.release_unreleased(MAIN, "1.2.1", "2026-02-03")
        self.assertIn("## [Unreleased]\n\n## [1.2.1] - 2026-02-03\n\n### Added\n\n- later\n- feature\n\n"
                      "### Fixed\n\n- bug\n\n## [1.2.0] - 2026-01-02", text)
        self.assertTrue(text.startswith("# Changelog\n\nIntro.\n\n"))
        self.assertEqual(bump_version.release_unreleased(MAIN, "1.2.0", "2026-02-03"), MAIN)

    def test_empty_unreleased_is_an_error(self):
        empty = "# Changelog\n\n## [Unreleased]\n\n## [1.2.0] - 2026-01-02\n\n- new\n"
        with self.assertRaises(ValueError):
            bump_version.release_unreleased(empty, "1.2.1", "2026-02-03")

    def test_sync_moves_released_entries_out_of_unreleased(self):
        released = bump_version.release_unreleased(MAIN.replace("- later\n", ""), "1.2.1", "2026-02-03")
        text = bump_version.sync_released(MAIN, released, "1.2.1")
        self.assertIn("## [Unreleased]\n\n### Added\n\n- later\n\n## [1.2.1] - 2026-02-03\n\n"
                      "### Added\n\n- feature\n\n### Fixed\n\n- bug\n\n## [1.2.0]", text)
        self.assertEqual(bump_version.sync_released(text, released, "1.2.1"), text)
        full = bump_version.release_unreleased(MAIN, "1.2.1", "2026-02-03")
        self.assertEqual(bump_version.sync_released(MAIN, full, "1.2.1"), full)


class ReleaseNotesTests(unittest.TestCase):
    def test_section_and_downloads(self):
        text = release_notes.notes(MAIN, "1.2.0", "## Download\n\n`app-{version}.zip`\n")
        self.assertEqual(text, "## Added\n\n- new\n\n## Download\n\n`app-1.2.0.zip`")
        self.assertEqual(release_notes.notes(MAIN, "1.2.0"), "## Added\n\n- new")

    def test_a_release_candidate_names_its_files_after_the_tag(self):
        text = release_notes.notes(MAIN, "1.2.0", "`app-{version}.zip`\n", "1.2.0-rc.1")
        self.assertEqual(text, "## Added\n\n- new\n\n`app-1.2.0-rc.1.zip`")

    def test_missing_section_is_an_error(self):
        with self.assertRaises(ValueError):
            release_notes.notes(MAIN, "1.3.0")


class CheckChangelogTests(unittest.TestCase):
    def test_new_entry_under_unreleased_counts(self):
        head = MAIN.replace("- bug\n", "- bug\n- another bug\n")
        self.assertEqual(check_changelog.new_entries(MAIN, head), {"- another bug"})

    def test_no_change_or_change_elsewhere_does_not_count(self):
        self.assertEqual(check_changelog.new_entries(MAIN, MAIN), set())
        elsewhere = MAIN.replace("- new\n", "- new\n- old version edited\n")
        self.assertEqual(check_changelog.new_entries(MAIN, elsewhere), set())
        heading_only = MAIN.replace("### Fixed", "### Fixed\n\n### Changed")
        self.assertEqual(check_changelog.new_entries(MAIN, heading_only), set())

    def test_missing_unreleased_has_no_entries(self):
        self.assertEqual(check_changelog.unreleased_entries("# Changelog\n"), set())


def _pe(magic: int, cert: tuple[int, int]) -> bytes:
    """A minimal Windows program header with the given optional-header kind and certificate table."""
    import struct

    buf = bytearray(512)
    buf[:2] = b"MZ"
    struct.pack_into("<I", buf, 0x3C, 0x80)
    buf[0x80:0x84] = b"PE\0\0"
    opt = 0x80 + 24
    struct.pack_into("<H", buf, opt, magic)
    entry = opt + (96 if magic == 0x10B else 112) + 4 * 8
    struct.pack_into("<II", buf, entry, *cert)
    return bytes(buf)


class UpdaterManifestTests(unittest.TestCase):
    def test_a_signed_installer_is_told_from_the_ci_build(self):
        self.assertEqual(updater_manifest.authenticode_size(_pe(0x20B, (0x100, 0x2A0))), 0x2A0)
        self.assertEqual(updater_manifest.authenticode_size(_pe(0x10B, (0x100, 0x40))), 0x40)
        self.assertEqual(updater_manifest.authenticode_size(_pe(0x20B, (0, 0))), 0)
        with self.assertRaises(ValueError):
            updater_manifest.authenticode_size(b"not a program" * 10)

    def test_every_signed_package_gets_its_targets(self):
        sigs = {
            "PsyAudio-Setup-1.1.0.exe": "sig-win\n",
            "PsyAudio-1.1.0-macOS.app.tar.gz": "sig-mac",
            "PsyAudio-1.1.0-x86_64.AppImage": "sig-appimage",
            "psyaudio_1.1.0_amd64.deb": "sig-deb",
            "psyaudio-1.1.0-1.x86_64.rpm": "sig-rpm",
        }
        m = updater_manifest.manifest("1.1.0", "- New", "2026-12-06T12:00:00Z", "v1.1.0", sigs)
        self.assertEqual(m["version"], "1.1.0")
        self.assertEqual(m["notes"], "- New")
        p = m["platforms"]
        self.assertEqual(p["windows-x86_64"]["signature"], "sig-win")
        self.assertTrue(p["windows-x86_64"]["url"].endswith("/releases/download/v1.1.0/PsyAudio-Setup-1.1.0.exe"))
        self.assertEqual(p["darwin-aarch64"], p["darwin-x86_64"])
        self.assertEqual(p["linux-x86_64-deb"]["signature"], "sig-deb")
        self.assertEqual(p["linux-x86_64-rpm"]["signature"], "sig-rpm")
        self.assertEqual(p["linux-x86_64"], p["linux-x86_64-appimage"])

    def test_the_inno_setup_fits_the_updater(self):
        iss = (HERE.parents[1] / "packaging" / "psyaudio.iss").read_text(encoding="utf-8")
        # the file name latest.json points to
        self.assertIn("OutputBaseFilename=PsyAudio-Setup-{#AppVersion}", iss)
        self.assertIn("PsyAudio-Setup-1.1.0.exe", updater_manifest.packages("1.1.0"))
        # the updater adds /UPDATE: the setup starts PsyAudio again only then
        self.assertIn("Check: StartedByUpdater", iss)
        self.assertIn("'/UPDATE'", iss)
        # same folder as the NSIS install of 1.0, which is removed first and waited for
        self.assertIn(r"DefaultDirName={localappdata}\{#AppName}", iss)
        self.assertIn("'/S _?=' + Dir", iss)

    def test_psyaudio_started_by_the_setup_can_follow_folder_junctions(self):
        # Inno Setup 6.4 turns on RedirectionGuard and the program the setup starts inherits it:
        # a music folder that is a junction (Music -> D:\...) then fails with os error 448
        iss = (HERE.parents[1] / "packaging" / "psyaudio.iss").read_text(encoding="utf-8")
        self.assertIn("RedirectionGuard=no", iss)

    def test_psyaudio_does_not_start_from_half_copied_files(self):
        # the setup holds the mutex setup_guard.rs looks for, and starts PsyAudio with the switch
        # that lets it through once the files are in place
        iss = (HERE.parents[1] / "packaging" / "psyaudio.iss").read_text(encoding="utf-8")
        guard = (HERE.parents[1] / "crates" / "core" / "src" / "setup_guard.rs").read_text(encoding="utf-8")
        self.assertIn(r"SetupMutex=PsyAudioSetupRunning,Global\PsyAudioSetupRunning", iss)
        self.assertIn('pub const MUTEX: &str = "PsyAudioSetupRunning";', guard)
        self.assertIn('pub const AFTER_SETUP: &str = "--after-setup";', guard)
        runs = [l for l in iss.splitlines() if l.startswith('Filename: "{app}\{#AppExe}"')]
        self.assertEqual(len(runs), 2)
        for line in runs:
            self.assertIn('Parameters: "--after-setup"', line)

    def test_the_signed_setup_signs_ffmpeg_and_the_encoder_programs(self):
        # with /DSign every program in the setup carries the signature, not only PsyAudio.exe
        iss = (HERE.parents[1] / "packaging" / "psyaudio.iss").read_text(encoding="utf-8")
        signed = iss.split("#ifdef Sign", 2)[2].split("#else", 1)[0]
        self.assertIn(r'Source: "{#SourceDir}\ffmpeg\*.exe"; DestDir: "{app}\ffmpeg"; Flags: ignoreversion sign', signed)
        self.assertIn(r'Excludes: "\{#AppExe},\ffmpeg\*.exe"', signed)

    def test_the_dialog_shows_the_whats_new_section(self):
        news = "# What's New\n\n## [1.1.0]\n\n## Highlights\n\n### Drives\n\n- Several at once\n\n## [1.0.9]\n\n- old\n"
        text = updater_manifest.release_text(news, MAIN, "1.1.0")
        self.assertEqual(text, "## Highlights\n\n### Drives\n\n- Several at once")
        # a release from before WHATS_NEW.md: its changelog section
        self.assertEqual(updater_manifest.release_text("", MAIN, "1.2.0"), "### Added\n\n- new")

    def test_a_package_without_signature_is_left_out(self):
        m = updater_manifest.manifest("1.1.0", "", "", "v1.1.0", {"PsyAudio-Setup-1.1.0.exe": "s", "psyaudio_1.1.0_amd64.deb": " "})
        self.assertEqual(sorted(m["platforms"]), ["windows-x86_64"])


class WhatsNewTests(unittest.TestCase):
    NEWS = "# What's New\n\nPreamble.\n\n## [1.1.0]\n\n## Highlights\n\n- Drives\n\n## [1.0.9]\n\n- old\n"

    def test_a_release_needs_its_section(self):
        self.assertEqual(whats_new.check(self.NEWS, "1.1.0"), "## Highlights\n\n- Drives")
        # a release candidate reads its release's section
        self.assertEqual(whats_new.check(self.NEWS, "1.1.0-rc.2"), "## Highlights\n\n- Drives")
        with self.assertRaises(ValueError):
            whats_new.check(self.NEWS, "1.2.0")
        with self.assertRaises(ValueError):
            whats_new.check("## [1.2.0]\n\n## [1.1.0]\n- a\n", "1.2.0")

    def test_the_release_asset_is_the_section(self):
        import tempfile

        with tempfile.TemporaryDirectory() as tmp:
            news = pathlib.Path(tmp) / "WHATS_NEW.md"
            news.write_text(self.NEWS, encoding="utf-8")
            out = pathlib.Path(tmp) / "whats-new.md"
            old = whats_new.WHATS_NEW
            whats_new.WHATS_NEW = news
            try:
                self.assertEqual(whats_new.main(["whats_new.py", "1.1.0-rc.1", str(out)]), 0)
                self.assertEqual(out.read_text(encoding="utf-8"), "## Highlights\n\n- Drives\n")
                # no section: no file, and the release stops
                missing = pathlib.Path(tmp) / "none.md"
                self.assertEqual(whats_new.main(["whats_new.py", "1.2.0", str(missing)]), 1)
                self.assertFalse(missing.exists())
            finally:
                whats_new.WHATS_NEW = old

    def test_the_file_in_the_repository_reads(self):
        text = (HERE.parents[1] / "WHATS_NEW.md").read_text(encoding="utf-8")
        self.assertTrue(text.startswith("# What's New"))


if __name__ == "__main__":
    unittest.main()

