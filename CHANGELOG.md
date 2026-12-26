# Changelog

## Unreleased

## 1.0.0-rc.1

The first pre-release. Bale compresses, extracts and looks inside archives.

- Open ZIP, 7z, TAR (gz, zst, xz, bz2), single compressed files and RAR (read only, split sets included) without extracting them.
- Browse, sort and filter the list; preview pictures and text; open one file in the sprout that handles it.
- Extract all or a selection, with a choice for files that exist, and test an archive.
- Compress files and folders, leaving out what `.gitignore` names, with a password for ZIP and 7z.
- Locked archives, with passwords remembered in Croft's secrets store if you ask.
- Archives opened from Croft's file tree, and a Bale menu with keys.
- Extraction never writes outside the chosen folder.

Not in this release: editing an archive in place, making split sets, and RAR creation (never).
