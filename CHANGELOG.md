# Changelog

Every version has its own section. The section of a version becomes the text of its release draft; the download table is added automatically. Changes that are not released yet collect under `## [Unreleased]`; every pull request adds an entry there, the CI checks it. The main → next workflow turns `[Unreleased]` into the next version's section and raises the version number once the current one is released; after the release, main gets that section through a pull request.

## [Unreleased]

### Added

- "Search Discogs …" shows what it found in a results window, as in PsyTags: every release with year, country, format and track count, and for the chosen one its tracks beside the disc's lengths. "Use this release" (or a double click) takes its track info; a release with another number of tracks is listed with the reason instead of left out, and "Open on Discogs" shows its page (reported by Lincoln on Discord).

- Groundwork for recording vinyl and cassette, not visible yet: a recorded side is split into its tracks. The pauses are found despite crackle and tape hiss; the cuts are chosen so that the track lengths fit the album, allowing for a turntable or deck that runs a little fast or slow, a missing or wrong length, and a quiet spot inside a track. Without an album every clear pause becomes a cut. Tested on artificially aged sides.

- Recording vinyl and cassette, second part, not visible in released builds yet: a side is recorded from an input of the computer (line-in, USB turntable, audio interface) as a 24-bit WAV. A test run sets the level first: two meters with the zones “good”, “loud” and “too loud” in words, the held peak as a number, and clipping said with how often and where. The side ends by itself after the silence that follows the music, and a recording that clipped can be recorded again. A side recorded elsewhere (WAV, FLAC or AIFF) can be taken instead. On macOS PsyAudio asks for the microphone permission.

- Recording vinyl and cassette, third part, not visible in released builds yet: the album is chosen first. One search field takes a barcode, a catalogue number or artist and album and asks MusicBrainz and (with a token) Discogs, for vinyl, cassette or both. Every hit shows whether all track lengths are known; the chosen one shows its tracks per side, from the side letters of the positions, or split by running time and marked for checking where the source has none. The sides to record follow the album (A, B, C …); recording without an album stays possible.

- Recording vinyl and cassette, fourth part, not visible in released builds yet: the cuts of a recorded side are checked. The side is shown as a waveform with an overview and a magnifier around the cut chosen; every cut says whether the track before it has its album length, or by how much it is off. A cut is moved with the mouse (it snaps to a pause unless Alt is held), by 0.1 s with buttons or Shift and the arrow keys, or put into the pause where both tracks beside it fit. A few seconds around a cut can be listened to. The list of cuts opens at the first one that does not fit; taking the cuts goes on to the next side.

- Recording vinyl and cassette, fifth part, not visible in released builds yet: a side recorded without an album lists every place a track could begin. Clear pauses are cut at by themselves, quiet spots are only offered, and a tick in the list (or "Cut here" and Enter under the magnifier) switches a cut on or off. A double-click into the waveform, or N, sets a cut of one's own where two tracks run into each other without a pause. The other cuts are now shown under the magnifier too.

- Recording vinyl and cassette, sixth part, not visible in released builds yet: a side is cleaned and saved. One strength (off, mild, medium, strong) removes clicks and lowers the hiss; a ten-second sample at the spot with the most clicks plays in a loop, before and after, with the cleaned waveform drawn over the original, and "Another spot" moves on. Under "Advanced" clicks and hiss are set on their own, and a track can be left uncleaned. Saving uses the CD ripper's format, folder, naming and cover; the file names number the tracks as on the record (A1, A2) or counted through (01, 02), and all sides of an album go into one folder with a short text file on how each side was recorded. The recording goes to the recycle bin once every track is saved, unless it is kept; then the next side follows (reported by Lincoln on Discord).

- Recording vinyl and cassette, not visible in released builds yet: the page remembers its input, the format of the recording, the cleaning strength, how file names number the tracks and whether recordings are kept, for the next start. An input that is no longer there falls back to the system's default.

- Recording vinyl and cassette on Linux, not visible in released builds yet: PsyAudio records through the sound server where one runs (PipeWire or PulseAudio), so the inputs carry the names the system shows; without one it records through ALSA as before.

- "Choose cover on COV …" on the CD page, as in PsyTags: a click or right-click on the cover tile opens a menu with "Choose picture …" and COV (covers.musichoarders.xyz), which searches many shops and services at once. The browser shows COV with the disc's artist and album; a click on a cover takes it, and the caption names where it comes from, e.g. "From COV (Amazon Music)". A cover smaller than 500 × 500 or not a JPEG or PNG is refused on COV's page. COV is only ever asked by this click, never during a lookup.

### Changed

- The suite motto “Unleash Your Music” stands under the wordmark on the welcome step of the setup and above the version in Settings › Updates. It stays in English in every language.

- This release is 1.3.0, not 1.2.1: it brings new features, so the minor version rises.
- In the Discogs results window, a release with another number of tracks than the disc (another edition, a track more or fewer) can be taken all the same: "Use this release" takes its titles in order and the window says to check them in the track list (reported by Lincoln on Discord).
- All buttons have the same height; the main button differs only in colour, so a row of buttons is even.
- PsyAudio looks for a new version at every start instead of at most once a day, so a version released the same day is offered at the next start.
- The version number moved from the bottom of the sidebar to Settings › Updates ("Version 1.3.0"), as in Psysonic; beside "FFmpeg ready" it looked like FFmpeg's version. A new version is offered by the update dialog at the start, as before; the dot beside the version is gone.

### Fixed

- A Discogs search by hand that finds nothing or fails says why in its window, which stays open; before, it closed and only "Track info not reachable" was left, the reason hidden in a tooltip. A release whose track lengths differ a little from the disc is no longer left out of that search (reported by Lincoln on Discord).
- Two discs of one album ripped at once (in two drives, with "Rip all" or one after the other) go into the same album folder instead of "Album" and "Album (2)". Only a rip that would write a file of the same name (the same disc twice, or a naming scheme without the disc number) still gets a folder of its own; with several discs the log and CUE file carry the disc number, "Album (CD 2).log" (reported by Lincoln on Discord).
- On Windows, PsyAudio started while the installer is still copying its files (an update, a new install) quits at once instead of starting from half-copied files; the installer starts it when it is done.

## [1.2.0] - 2026-12-07

### Added

- APE, Musepack and DSD work right after installing, on Windows, macOS and Linux: Monkey's Audio (`mac`), `mpcenc` and SoX (sox_ng) now ship with PsyAudio beside FFmpeg, signed on Windows and macOS. A program set in Settings › Encoder programs still wins; the settings name each shipped one "bundled", and a missing program is named the same way on every system instead of as a Windows file (reported by moldavia on Discord).
- "Search Discogs …" takes the address of a release or master page from discogs.com (or its number) besides artist and album, for albums with a name too common to find. When Discogs has an album only on vinyl or cassette with the same tracks, those releases are offered too, marked "Vinyl" or "Cassette" in the list of matches (reported by Lincoln on Discord).

### Changed

- This release is 1.2.0, not 1.1.1: it brings new features, so the minor version rises.

### Fixed

- Choosing another match on the CD page brings that release's cover; the rip wrote the first match's cover under the chosen album, and a release without a cover kept it too (reported by Lincoln on Discord).
- PsyAudio started by the new Windows installer (after installing or after an in-app update) can write into a music folder that is a link to another drive (a junction); it stopped with "os error 448".

## [1.1.0] - 2026-12-06

### Changed

- This release is 1.1.0, not 1.0.1: it brings new features, so the minor version rises.
- The key that signs in-app updates is new; versions from 1.1.0 on check updates against it.

- The README links all four other Psy Suite apps and shows the wordmark as its heading, like the other apps.
- New app icon.
- The Windows installer is made with Inno Setup, like Psysonic's: it installs for the current user without administrator rights and replaces an installed PsyAudio 1.0 in place; settings and the Explorer menu stay.
- New wordmark in the sidebar and the README, in the accent gradient.
- A NOTICE.md asks forks and redistributions to keep the copyright and credit the original project (GPLv3 section 7(b)); the README points to it.
- PsyAudio introduces itself to MusicBrainz, the Cover Art Archive and the CUETools database with its real version and the project address, as MusicBrainz asks of every application.
- The README opens with links to the other apps of the Psy Suite: Psysonic, Psysonic Mobile and PsyTags.

### Added

- Choose the cover in the CD ripper: click the cover tile (or press Enter on it) to pick a JPEG or PNG, or drop a picture on the CD page; the × removes it. Your own picture wins over the one from MusicBrainz and goes into every file and, if wanted, into the album folder as folder.jpg or cover.jpg (a PNG keeps .png). Discs without a match get a cover this way too (reported by Lincoln on Discord).
- Updates from inside the app: at the start PsyAudio looks for a new version at most once a day and offers it with what is new. "Update now" downloads it, checks its signature, installs it and restarts PsyAudio; "Skip this version" and "Later" leave it for now. A running rip or conversion is never interrupted: the update waits for its end. Settings › Updates switches the daily look off and looks on request.
- Rip with several CD drives at once: with two or more drives the CD page shows one tab per drive, each with its own disc, titles, cover and progress; "Rip all" starts every drive with a disc ready, and the sidebar counts the running rips. With one drive the page stays as before. Two rips that would write into the same album folder at once get a folder each ("Album (2)"), and a rip never replaces an existing log, CUE file or folder image: a different one is kept and the new one gets a number (reported by Lincoln on Discord).

- "What's new" after an update, as in Psysonic: a hint above the version in the sidebar opens a page with the highlights of the new version in plain words and its changelog; the × hides the hint until the next version. The update dialog shows the same highlights before updating, with a link to the full changelog on GitHub. Settings › Updates switches the hint off and opens the page at any time. A fresh install shows no hint. The highlights come with every release and are kept per version; without a connection PsyAudio shows the copy built into it.
- Track info from gnudb (the free CDDB) and Discogs besides MusicBrainz, as in PsyTags: Settings › Sources for track info sets the order, and the first source that knows the disc gives the titles. gnudb looks a disc up by its ID and needs your e-mail address; Discogs is searched by name, offers only releases with as many tracks of the same lengths as the disc, brings the label and catalog number and needs a free token, with a button to check it. On the CD page the matches name their source, "Ask first" picks the source for this disc, and "Search Discogs …" searches by artist and album by hand. When nothing is found and a source was left out because its e-mail address or token is missing, the CD page says so and leads to the settings. The catalog number now goes into the tags too (reported by Lincoln on Discord).

### Fixed

- On Linux with the proprietary NVIDIA driver the window no longer stays empty: PsyAudio detects that setup and turns off the WebKit renderer that fails there; other graphics cards keep GPU acceleration. `PSYAUDIO_WEBKIT_GPU_ACCEL=1` keeps the GPU path on NVIDIA as well (reported by moldavia on Discord).

## [1.0.0] - 2026-11-17

The first release of PsyAudio: a bit-perfect CD ripper, a converter and a batch converter in one window.

### Changed

- PsyAudio speaks sixteen languages: English, German, Spanish, French, Norwegian Bokmål, Dutch, Romanian, Russian, Chinese, Japanese, Hungarian, Polish, Bulgarian, Italian, Ukrainian and Greek. It follows the system language until another one is chosen in the settings; counts use each language's plural forms.
- Every language is one file in `locales/`, keyed by the English text, so translators can improve a language or add one without touching code; `npm run i18n:report` shows what is missing.
- The effects are cleared out: Reverse, Loop, Karaoke, Speed, Band-pass, Minimum and Maximum length, Insert silence, Write metadata file, CPU throttle and Delete output on error are gone. Saved profiles that used them keep everything else; "CPU throttle" becomes the "Low priority" setting.
- Every effect explains itself: what it does, when to use it and an example, with plain labels and sensible defaults (the compressor now starts at 3:1 instead of doing nothing at 1:1).
- Tag processing numbers tracks by itself (per folder, in list order), can take other tags into a value (`<artist>`, `<album>` …) and offers only combinations that make sense.
- Converted files always get an album artist: the artist when the whole album has one, "Various Artists" for a compilation.
- "Delete source file" moves the source to the recycle bin.
- PsyAudio lives in the Psysonic organization on GitHub; links point there. Old links still lead to the right page.
- Issues start from a template: bug report, CD rip problem (with drive, offset and extraction log) or feature request; security problems are reported privately.
- CONTRIBUTING.md explains how to report bugs, translate and send pull requests, and that only maintainers merge; a pull request template asks for the same checks as the CI.
- The macOS disk image is built again when Apple's timestamp service does not answer while signing, instead of failing the release.
- Pull requests and main are tested on Linux only; Windows and macOS run their tests when a release is built. A release started right after a merge waits for the CI of main instead of failing.
- A release can be built straight from main, without a release candidate: the new “main → release” workflow raises the version the same way and creates the draft.
- The README opens with the PsyAudio wordmark, white on GitHub's dark theme and black on the light one.
- The README shows what PsyAudio does on Windows, Linux and macOS in one table, lists the downloads, and keeps the developer notes in fold-out sections.

### Added

- **Bit-perfect CD rips**, every track checked against the CUETools database (CTDB). A confirmed track is identical, sample for sample, to other people's rips of the same disc.
- **Drive offset measured per drive**, once with any bought audio CD that is in the database, or on its own the first time PsyAudio reads one.
- **Secure reading that stays fast**: one pass when the database confirms a track, otherwise a second pass and re-reads past the drive's buffer until two reads agree.
- **Log, CUE sheet, cover art and tags** from MusicBrainz and the Cover Art Archive in every album folder.
- **Converter and batch converter** for MP3, FLAC, AAC, ALAC, Opus, Vorbis, WavPack, WMA, Speex, WAV, AIFF, Monkey's Audio, Musepack and DSD, with about 35 effects, ReplayGain and EBU R128 loudness, and file and folder names built from tags.
- **"Convert with PsyAudio"** in the right-click menu of the Explorer (Windows) and Dolphin (Linux).
- **Setup on first start** in five steps: look, programs, file manager menu, rips and CD drive.
- Catppuccin Mocha (dark) and Latte (light).
- Downloads for Windows (installer), Linux (AppImage, deb, rpm) and macOS (disk image for Apple Silicon and Intel).
- **CD ripping on macOS**, with the same database check, drive offset and buffer measurement as on Windows and Linux.
- **Finder integration on macOS**: a "Convert with PsyAudio" quick action (switched on in the settings), Open With and dropping files on the Dock icon. Audio formats macOS does not know, like Opus, APE and WavPack, count as audio files.
- **The macOS disk image is signed and notarized**, so it opens without a Gatekeeper warning.
- **On macOS, ripping and converting keep the Mac awake**, ⌘Q asks like the close button while work runs, and FFmpeg and the other programs are also found when PsyAudio is started from the Finder.
- **FFmpeg ships with every package**: MP3, FLAC, AAC, ALAC, Opus, Vorbis, WavPack, WMA, Speex and HDCD work right after installing. An FFmpeg already on the computer is still preferred; the shipped one steps in for anything it lacks. The source code of the shipped FFmpeg and its libraries comes with every release.

### Fixed

- On Linux the tray opens after a rip and with the eject button also when the drive locked it; USB drives answered the eject command but stayed shut. A failed eject now shows in the rip log.
- "Run external program" works on Linux and macOS (it called the Windows shell), with paths quoted for the system's shell.
- "Play a sound when done" sounds on Linux and macOS too.
- The files of a release candidate carry its number, for example `PsyAudio-1.0.0-rc.1-x86_64.AppImage`, so they can't be mixed up with the release.
- The AppImage shows its own icon in the Wayland taskbar; it no longer took the entry it carries inside for an installed package.
- The Dolphin menu follows PsyAudio when its AppImage is moved, for example by Gear Lever; it is set to the program's current file on every start.
- While converting, the window title shows the same percentage as the progress bar; it could run a few percent ahead.
- In the AppImage, “Open output folder” and the links to the CUETools database and the FFmpeg download open again. Programs started from the AppImage, the system's FFmpeg included, no longer pick up its bundled libraries.

