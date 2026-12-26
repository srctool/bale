# Bale: instructions for coding agents

Bale is Croft's **archive sprout**: it compresses, extracts, opens archives without extracting them, edits them in place, and makes and reads split sets. Lit views (Camouflage Web) plus a Rust sidecar speaking JSON-RPC over stdio. Repository: `srctool/bale`, MPL-2.0 (Croft ADR-56).

These instructions apply to every agent (Claude Code, Cursor, Copilot, …) and to people.

## 1. Design docs are the source of truth

The design is written **before** code, in the author's notes (the Obsidian vault "Software Engineer", `projects/bale/`). Until a mirror exists in this repository, **read the vault; never edit it**. If a note is missing or out of date, say so and stop.

Before any task, read:
1. `00 - Overview.md`: scope and Done-when.
2. `07 - Decisions.md`: Bale's ADRs (BA-n). **Accepted ones are binding.**
3. `06 - Roadmap.md`: the current milestone and its work items.
4. `01 - Requirements.md` (US, FR, NFR, AC ids), `02 - Architecture.md`, `03 - Protocol.md`, `04 - UI Specification.md`, `05 - Development.md`.
5. Croft's shared rules for every sprout: `projects/croft/04 - Sprout Development/`.

Rules:
- **Docs win over code.** If code disagrees with a note, the note is right unless you have found a real problem in it.
- **Gaps:** small ones become a *Ruling* in the ledger (§3); anything that changes the protocol, a BA decision or the manifest's permissions: stop and ask.
- **Don't build ahead.** Only the current milestone's plan.

## 2. Architecture rules

| Rule | Source |
|---|---|
| Views never touch the OS; they go through the plugin API. No network in views | Croft ADR-18 |
| One `Reader` and `Writer` interface over every format; RAR is `Reader` only | BA-1 |
| Extraction writes into a staging folder inside the target, then moves into place | BA-2 |
| Edits build a new archive and swap; ZIP appends in place when only adding | BA-3 |
| Nested archives are never extracted automatically | BA-4 |
| No write outside the chosen target or save location; passwords never logged | NFR-5 |
| `bale-core` is a plain library: no protocol, no async runtime | Repository Template |

## 3. How work is executed

Croft's git model applies to every sprout.

1. **One plan per milestone** in `plans/<milestone>.md`, from the Roadmap's work items. A plan is reviewed before coding.
2. **One task at a time:** read its notes, write tests first, implement, run the checks (§5), update `plans/progress.md`, hand over to the Project Manager, then **stop and report** (what changed, real test output, rulings, the PR link, what's next).
3. **Ledger** `plans/progress.md`: one line per state change, plus `Ruling:` lines (`what — why — cost if wrong`).
4. **Worktrees:** every task runs in its **own git worktree** inside the repository: `git worktree add -b <type>/<task-id>-<slug> .worktree/<task-id>-<slug> origin/milestone/m<n>`. Nothing is edited or committed in the main checkout, or committed directly to `milestone/*`, `develop` or `main`.
5. **Commits:** Conventional Commits, `git commit -s`, one per task unless asked otherwise.
6. **Pull requests** go to the milestone branch: what changed, real test output, rulings, `Closes #<issue>`. When CI is green it is **squash-merged**, with `Signed-off-by` kept in the squash message, without asking (autopilot, Wiki 2026-12-23).
7. **Branches:** `milestone/m<n>` is where work happens, `develop` is where it is tested (default branch), `main` changes only when a release is published. Milestone → `develop` and `develop` → `main` are merge commits, only on the user's go-ahead. **`develop` is never deleted**: with "delete branch on merge" on, make sure a `develop` → `main` merge does not remove it.
8. **Roles:** Developers implement and test, and do **no git**. Git and GitHub work is done by the project-manager helper (`.claude/agents/project-manager.md`). Autopilot covers task PRs into `milestone/*` only: anything into `develop` or `main`, releases, tags, force-push and review-comment fixes need Wiki's own yes.
9. **Hand checks:** anything Wiki has to check by hand is built and published as a GitHub release (pre-release is fine) first.

## 4. Testing rules

- Tests named after the requirement they cover (`fr16_refuses_parent_paths`).
- No network in unit tests; temp directories for anything on disk; generated files, never personal ones.
- Safety tests check that the target's parent is untouched.

## 5. Commands

| Task | Command |
|---|---|
| Rust checks | `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` |
| Views | `pnpm check` (Biome, build, tests; builds the sidecar) |
| Sidecar for a local install | `node scripts/build-sidecar.mjs` |
| Licences | `cargo deny check licenses bans sources` |

## 6. Code conventions

- Every source file starts with `SPDX-License-Identifier: MPL-2.0` and `Copyright (C) <year> Bale contributors`.
- Rust: edition 2024, rustfmt defaults, clippy clean, `thiserror` for errors, no `unwrap` outside tests.
- TypeScript: strict, Biome; Lit components named `bale-<thing>`; Event → Action → State + Effect.
- Dependencies: Apache-2.0, MIT, BSD, ISC, MPL-2.0 only; say why in the PR. Exceptions are named per crate in `deny.toml` with a Ruling.
- Comments explain *why*.

## 7. Current state

| | |
|---|---|
| Milestone | **M1 Browse, extract, compress**: `plans/M1.md` (approved). M0 is in `develop` |
| Next | 1.0.0-rc.1 is out for Wiki's hand check (`plans/release-checks.md`), then M2. Requirements after M0: `plans/later.md` |
