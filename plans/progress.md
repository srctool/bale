# Progress

- 2026-12-23 Project instructions, PM helper and `M0.md` written; waiting for Wiki's review. No repository yet.

## Rulings

- Ruling: task PRs are squash-merged into the milestone branch on green CI without asking (autopilot) — Wiki, 2026-12-23 — cost if wrong: a revert on the milestone branch.
- Ruling: xz is read and written with `lzma-rust2` — `zip` and `sevenz-rust2` already use it, and it is pure Rust — cost if wrong: swap the codec in one module.
- Ruling: error codes follow Bale's Protocol note, not the Conventions form — the sprout's note is specific and Bloom does the same — cost if wrong: rename before 1.0.
- Ruling: M0 tasks share one worktree and one commit — there is no remote yet, so later tasks could not build on a merged one — cost if wrong: one PR covers six tasks.
- Ruling: PPMd is not supported — its crate is CC0/MIT-0 — cost if wrong: an exception in `deny.toml`.
- Ruling: `libbz2-rs-sys` is excepted for `bzip2-1.0.6`, a permissive licence, for that crate only — bzip2 is a required format — cost if wrong: swap to another bzip2 backend. Confirmed by Wiki, 2026-12-24.
- Ruling: a zeros-only stream is a TAR only if its name says so — disk images start with zeros — cost if wrong: an oddly named empty TAR opens as one file.
- Ruling: **Remember password** is ticked by default — Wiki asked for locked files to open without retyping — cost if wrong: one default.
- 2026-12-23 M0 built in `.worktree/m0-setup` (results in `M0-results.md`); Wiki's requirements in `later.md`.
- 2026-12-23 Wiki added two requirements (ZIP/7z editing, sparsebundle); in `later.md` as R5 (M2) and R6.
- 2026-12-23 Wiki: sparsebundle dropped; Bloom reads archives through `archive://` folders served by Bale; create `srctool/bale` (public), its board, and the M0 pull request.
- 2026-12-24 PR #8 squash-merged into `milestone/m0` (#2 to #6).
- 2026-12-24 M0-6 done: RAR builds on three OSes; Windows needs an explicit `advapi32` link (`M0-results.md`).
- 2026-12-24 Wiki: anything that needs his hand check is built and published as a GitHub release (pre-release fine) first.
- 2026-12-24 Pre-release `m0-samples` published for Wiki's 7z check.
- 2026-12-24 Wiki: merge `milestone/m0` into `develop` (merge commit, no `main`, no tag), then M1.
- Ruling: one-time DCO exception for the squash commits 927431d, 52cbe2f and d776a7d (Wiki, 2026-12-25) — squash merges now keep `Signed-off-by` — cost if wrong: three commits without a trailer in history.
- 2026-12-25 M0 merged into `develop` (9bf0673, #11). Wiki approved `M1.md`.
- Ruling: saved passwords live in one secret, `archive-passwords` (a map), not one per archive — Croft only allows secrets listed by exact name — cost if wrong: the oldest passwords are dropped when the value outgrows the Windows limit of about 2.5 KB.
- Ruling: M1-0's end-to-end test uses its own small host, not `sprout dev --browser` — the fake host gives a sidecar paths with no file behind them — cost if wrong: drop the test host once Croft's can do it.
- Ruling: M1-0 ships only `views/home`; `archive` and `new-archive` come with their tasks, Camouflage with M1-2 — nothing to put in them yet — cost if wrong: a later task adds the folders.
- 2026-12-25 M1-0 built: sidecar (`bale.open`, `bale.close`), Home view, pnpm workspace, CI.
- Ruling: release packages are built by `scripts/pack-sprout.py` (copied from Farmhand) — Croft's CLI cannot pack yet — cost if wrong: replace with `sprout pack`.
- 2026-12-25 Release workflow (#28, Wiki: Windows and Linux builds beside macOS): tags `v*` make a draft release; unsigned.
- Ruling: RAR uses `unrar_sys` directly from a new crate, `bale-rar`, the only one allowed `unsafe` — the `unrar` crate returns each entry whole in memory (NFR-3) or writes it to disk itself, and hides link entries — cost if wrong: swap the crate behind the same `Reader`.
- Ruling: Bale declares UnRAR's header struct itself — `unrar_sys` 0.5.8 lays it out unpacked, which crashed on a link entry and lost dates — cost if wrong: check on each `unrar_sys` update.
- Ruling: tests build stored-only RAR 5 volumes from the published format note, with no UnRAR code — nothing here can create RAR, and no tool is installed to make fixtures — cost if wrong: replace with fixtures made by WinRAR.
- Ruling: one RAR is read at a time in a process — UnRAR keeps global error state — cost if wrong: previews wait behind a long RAR extraction.
- 2026-12-25 M1-1 built: RAR listing and reading, split sets, NFR-1 (50,000-entry ZIP listed in 0.2 s, debug build, macOS arm64).
- Ruling: `extract` takes `&Limits` as well as the plan's arguments, and the question callback returns `Reply { answer, apply_to_all }` — the ratio limit is a setting, and "apply to all" has to travel back — cost if wrong: one signature.
- Ruling: overwrite questions come after unpacking and before anything moves — cancel then leaves every old file untouched — cost if wrong: the question arrives late on a large job.
- Ruling: a folder in the target is never replaced by a file or link, even on Replace; it is reported as skipped — one click must not delete a tree — cost if wrong: add a confirmed folder replace.
- Ruling: the expansion ratio is ignored below 1 MiB unpacked — small runs of zeros pass 100x without being a bomb — cost if wrong: one default.
- Ruling: selected entries keep their full path inside the archive — the plan does not say — cost if wrong: strip the current folder in `extract`.
- 2026-12-25 M1-5 built in `.worktree/m1-5-extract`.
- Ruling: compressed TAR is read to the end of its codec stream, past the TAR end marker — otherwise the gzip or zstd checksum is never checked — cost if wrong: junk appended after the marker is also decompressed, which cancel does not reach.
- Ruling: `.tar.zst` and `.zst` written by Bale carry a checksum — without one damage is silent — cost if wrong: four bytes a file.
- 2026-12-25 M1-6 built in `.worktree/m1-6-test`.
