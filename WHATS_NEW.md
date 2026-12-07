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
