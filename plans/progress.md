# Progress

- 2026-12-23 Project instructions, PM helper and `M0.md` written; waiting for Wiki's review. No repository yet.

## Rulings

- Ruling: task PRs are squash-merged into the milestone branch on green CI without asking (autopilot) — Wiki, 2026-12-23 — cost if wrong: a revert on the milestone branch.
- Ruling: xz is read and written with `lzma-rust2` — `zip` and `sevenz-rust2` already use it, and it is pure Rust — cost if wrong: swap the codec in one module.
- Ruling: error codes follow Bale's Protocol note, not the Conventions form — the sprout's note is specific and Bloom does the same — cost if wrong: rename before 1.0.
