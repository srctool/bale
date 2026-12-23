# After M0: requirements added by Wiki on 2026-12-23

The vault is the source of truth and agents never edit it. Until Wiki adds these to
`projects/bale/01`, `03`, `04` and `06`, this file holds them.

## R1. Remember passwords of locked archives — M1 (1.0), extends FR-8

- After a correct password, Bale keeps it with Croft's `secrets` API (OS keychain). Never in a file, setting, storage, log or event.
- The prompt (A6) has **Remember password**, ticked by default (Ruling in the ledger).
- Secret name: a hash of the archive's URI (a name cannot hold `/`). A moved or renamed archive asks once more.
- A kept password that no longer works is deleted and asked again. A **Forget password** action removes it.
- Croft keys secrets per field and per sprout, so another field asks once.
- Needs `secrets = true` on the `browse` part. Croft 0.8 already serves `secrets.get/set/delete`.
- Tests: `fr8_remembered_password_opens_without_asking`, `fr8_wrong_kept_password_is_forgotten`, `nfr5_password_never_in_logs_or_files`.

## R2. Create password-locked archives — M1 (1.0), FR-12 (already designed)

- Core is done in M0: ZIP (AES-256) and 7z round-trip with a password. M1-8 adds the New archive field.
- TAR and single-file formats cannot hold a password; the field is disabled there and says why.
- A locked ZIP still shows file names and sizes to anyone; a locked 7z hides them. The builder says so.

## R3. Look inside without extracting — M1 (1.0), FR-1 to FR-3, AC-1 (already designed)

- No change. M0's `Reader::entries` and `visit` are the base.

## R4. Bloom opens an archive like a folder — milestone M5 (Bale 1.4), FR-17 (new)

Sprouts never call each other directly. Croft carries the call.

**In Croft today (0.8):** `providers.call` and `providers.available`; `archive` is a host-known interface;
a sprout `provides` it and the caller lists it in `recommends`; openers hand a sprout a URI.
**Missing:** an answer is JSON of at most 1 MiB, only the provider's sidecar is called, and there is no
way to give the caller a stream or a readable file. Thumbnails can be chunked through that; video cannot.

**Croft must add first** (then bump the API):
1. A way for a provider to hand the caller entry bytes: preferably `archive://` URIs that `fs.list`,
   `fs.stat` and `fs.streamUrl` route to the provider, so a caller treats an archive as a folder.
2. The provider must be able to read an archive that only the caller was granted (a file opened from
   outside the project). Today the provider answers with its own permissions.
3. Progress and cancel for a slow provider call (solid 7z, compressed TAR).

**Then Bale:** `provides = ["archive"]`, `archive.open/list/read/close` backed by `bale-core`,
a bounded entry cache, passwords from R1, the FR-16 safety rules on every path.

**Then Bloom** (its own repository and session): `recommends = ["archive"]`, an opener for archive
extensions ranked below Bale's, the gallery reading through the new URIs, a password prompt state,
and "install Bale" text when `providers.available` is false.

## Also to check before planning M1

- "Per-job write grants" (Roadmap, M1) were not found in Croft 0.8's manifest. Extracting outside the project needs them.
- The 100× expansion warning also fires on tiny repetitive files (a 4 KB file of zeros). M1 may want a size floor.

## R5. Add and remove inside a ZIP or 7z without unpacking it — M2 (Bale 1.1), extends FR-9 and FR-10

Nothing is extracted to disk. Both libraries can copy entries across still compressed.

**ZIP**
- Only adding: append in place (BA-3). The old central directory is saved first and put back on cancel or failure, so AC-5's "left byte-identical" still holds.
- Removing or replacing: a new archive, kept entries copied with `ZipWriter::raw_copy_file` (no decompression, no decryption), then swapped in.
- Locked ZIP: the password is checked against an existing entry **before** anything is added, then new entries use it with AES-256. Kept entries keep their bytes. Never a second password, never an unencrypted addition.
- The reader merges duplicate names, so a rewrite of an archive that has them is refused.

**7z**
- Untouched blocks are copied with `ArchiveWriter::push_raw_block`; added files become a new block.
- Removing from a solid block re-encodes **that block only** (in memory and streams, not to disk). A single-block solid archive is then a full repack, shown as a job with progress and an estimate.
- Locked 7z: set the AES options with the same password before writing. Without them `push_raw_block` leaves the file names in clear. Test it: `fr10_locked_sevenz_keeps_names_hidden`.

Tests: `ac5_add_and_remove_zip`, `ac5_add_and_remove_sevenz`, `fr10_untouched_entries_are_byte_identical`, `fr10_locked_zip_keeps_its_password`, `fr10_wrong_password_changes_nothing`, `ac5_cancel_leaves_original_identical`.

## R6. Read macOS `.sparsebundle` disk images — milestones M6 and M7, FR-18 (new), read-only

A sparsebundle is a folder (`Info.plist`, `bands/`, `token`) holding a whole disk with its own file system.
It is opened from the file tree with **Open in Bale** on the folder. Whether Croft's openers accept a folder is not checked.

| Platform | Unencrypted | Encrypted | How |
|---|---|---|---|
| macOS | yes (M6) | yes (M6), with the remembered password (R1) | `hdiutil attach -readonly -nobrowse -plist -stdinpass -mountrandom <dir>`, then `detach` |
| Windows, Linux | M7 | M7 | Bale reads the bands and the file system itself |

**M6, macOS (Bale 1.5)**
- The password goes to `hdiutil` on standard input only, never in arguments or logs.
- Detach on tab close and on exit, and clean up mounts left by a crash at start.
- While attached, other programs of the user can read the volume, and macOS's own file system driver reads an image that may be untrusted. The tab says it is mounted.
- Needs `process = ["hdiutil"]` on a new `diskimage` part: **a manifest permission, so it needs Wiki's yes.**

**M7, Windows and Linux (Bale 1.6), starts with a spike**

| Piece | Candidate | Licence | Note |
|---|---|---|---|
| Bands | `atlas-sparsebundle`, or our own (small) | MPL-2.0 | no encryption |
| Decryption (`encrcdsa` v2, header in `token`) | adapt `dsk-dmg`'s `crypto` code | MIT | handles `.dmg`, not bundles; the bundle part is ours to write |
| HFS+ | `atlas-hfsplus` or `hfsplus` | MPL-2.0 / MIT | |
| APFS | `atlas-apfs`, `apfs` or `apfs-core` | MPL-2.0 / MIT / Apache-2.0 | |
| Ruled out | apfs-fuse, libfsapfs, libfshfs | GPL / LGPL | not allowed |

These crates are weeks old with under 1,000 downloads each (checked for the two sparsebundle/dmg ones), so the spike reads real images made on a Mac before anything is promised.
Out of scope on every platform: writing, APFS snapshots and FileVault volumes inside the image, Time Machine history.
