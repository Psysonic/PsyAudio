# What's New

What PsyAudio shows under "What's new" after an update, and in the update dialog before it. Plain
words for everyone who uses PsyAudio; the technical details and the reporters stay in
`CHANGELOG.md`.

Every release has a section `## [X.Y.Z]` here, written from its `CHANGELOG.md` section before the
release is built; a release without it is not built. The release carries the section as
`whats-new.md`, which the app fetches once per version; its own copy is the fallback.

Inside a section: `## Highlights` with one `###` block per new feature, most noticeable first;
then `## Improved` and `## Fixed` as short lists. No pull request numbers, no names, no links
needed.

## [1.3.0] - 2026-12-09

## Highlights

### Record vinyl and cassettes

The new page "Vinyl & cassette" turns a record or a tape into tracks of the album, side by side.
Choose the album, record a side, check the cuts, clean it and save it.

- Find the album by barcode, catalogue number or artist and album; its tracks are shown per side.
  A side can also be recorded without an album.
- Record from any input: line-in, a USB turntable or an audio interface, in 24 bit at 48 or
  96 kHz. A test run helps you set the level, and the recording stops by itself after the side.
- PsyAudio finds the pauses between the tracks, even with crackle and tape hiss, and fits them to
  the album. Check every cut on the waveform, listen to it and move it if needed.
- Remove clicks and lower the hiss with one setting, and compare a short sample before and after.
- The tracks are saved like a CD rip: same format, folder, naming and cover, with A1, A2 or 01, 02
  in the file names.

### See every Discogs release before you take one

"Search Discogs …" now opens a results window. It lists every release with year, country, format
and number of tracks, and shows the tracks of the one you select beside the disc's lengths.

- "Use this release", or a double click, takes its track info.
- A release with more or fewer tracks can be taken as well; you then check the titles in the list.
- "Open on Discogs" shows the release's page.

### Split an album into tracks

An album that is one long file with a CUE file now becomes single tracks. Choose "Open" and
"CUE file …" in the converter, or drop the folder on the window.

- Titles, artists and numbers come from the CUE file, the cover from the folder.
- MP3, FLAC and other lossless files can stay as they are, with no loss of quality. Or convert the
  tracks to any format.
- Your original file stays untouched.

### Choose a cover on COV

Click the cover on the CD page to choose a picture of your own or to search COV, which looks
through many shops and services at once. Click a cover there to take it; the caption says where it
comes from.

## Improved

- PsyAudio looks for a new version at every start, so a version released today is offered right away.
- The version number is now in Settings › Updates.
- All buttons in a row have the same height.

## Fixed

- Two discs of one album ripped at once now go into the same album folder.
- A Discogs search that finds nothing tells you why instead of closing.
- A Discogs release whose track lengths differ a little from the disc is no longer left out.
- On Windows, PsyAudio no longer starts while an update is still being installed.

## [1.2.0] - 2026-12-07

## Highlights

### APE, Musepack and DSD work right away

PsyAudio now comes with the programs for Monkey's Audio (APE), Musepack and DSD, just like it
comes with FFmpeg. These formats work right after installing, on Windows, macOS and Linux, with
nothing else to install.

- Settings › Encoder programs shows them as "bundled".
- A program of your own still wins when you set its path there.

### Find any release on Discogs

"Search Discogs …" on the CD page now also takes the address of a release from discogs.com. Paste
it when the album's name is too common to be found, such as a "Jazz Christmas" by "Various
Artists".

- A master page works too: PsyAudio takes its main release.
- When Discogs has an album only on vinyl or cassette with the same tracks, those releases are
  offered as well, marked "Vinyl" or "Cassette".

## Fixed

- When a CD has several matches and you pick another one, its own cover now goes into the files,
  not the cover of the first match.

## [1.1.0] - 2026-12-06

## Highlights

### Rip with several CD drives at once

With two or more drives, the CD page shows one tab per drive. Each tab has its own disc, titles,
cover and progress, so you can read the next CD while another is still ripping.

- "Rip all" starts every drive that has a disc ready.
- The sidebar counts the rips that are running.
- Two rips of the same album never overwrite each other: each one gets its own folder.
- With a single drive the CD page looks just as before.

### More places to find track info

Besides MusicBrainz, PsyAudio now also asks gnudb (the free CDDB) and Discogs for the titles of
a CD. Set the order under Settings › Sources for track info; the first source that knows the disc
fills in the titles.

- gnudb finds a disc by its ID. It needs your e-mail address, which goes only to gnudb.
- Discogs is searched by name and brings the label and catalog number. It needs a free token from
  your Discogs account, with a button to check it.
- On the CD page every match names its source, "Ask first" picks the source for this disc, and
  "Search Discogs …" searches by artist and album by hand.
- If a source was left out because its address or token is missing, the CD page tells you and
  leads you to the settings.

### Updates from inside the app

PsyAudio looks for a new version once a day and offers it together with what is new. "Update now"
downloads it, checks it, installs it and restarts PsyAudio.

- A running rip or conversion is never interrupted: the update waits until it is done.
- "Skip this version" and "Later" leave it for now.
- Settings › Updates turns the daily check off or looks for an update right away.

### Choose the cover yourself

Click the cover on the CD page, or drop a picture on the page, to use your own JPEG or PNG. It
wins over the cover from MusicBrainz, goes into every file and, if you like, into the album
folder. Discs without a match get a cover this way too.

### What's new after an update

After an update, a hint above the version in the sidebar opens this page. Settings › Updates
opens it at any time or turns the hint off.

## Improved

- The catalog number of a release now goes into the tags.
- New app icon and a new wordmark in the sidebar.
- The Windows installer no longer needs administrator rights and updates an installed PsyAudio in
  place; your settings and the Explorer menu stay.

## Fixed

- On Linux with the proprietary NVIDIA driver, the window no longer stays empty.
