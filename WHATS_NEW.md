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
