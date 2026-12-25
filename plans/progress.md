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
