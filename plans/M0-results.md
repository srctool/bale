# M0 results (2026-12-23, macOS arm64, rustc 1.99.1)

| Task | State |
|---|---|
| M0-1 setup, licences | done; `cargo deny` and `sprout validate` (Croft v0.8.0+5, built from the local checkout) pass |
| M0-2 safety | done, 6 tests |
| M0-3 ZIP, TAR, single files | done |
| M0-4 7z | done: `sevenz-rust2` 0.30 writes and reads 7z, AES-256 and solid archives; no fallback needed |
| M0-5 extraction, evil fixtures | done, 13 fixtures |
| M0-6 RAR | done: `unrar` 0.5.8 builds and lists archives on macOS, Windows and Linux (CI run 51501597076) |

`cargo test --workspace`: 22 passed. `cargo fmt --check` and `clippy -D warnings` clean.

## Not checked

- 7z interop with 7-Zip: `7zz` is not installed. **Wiki to check.**
- Speed and memory (NFR-1 to NFR-3) are M1.
- Most tests were written alongside the code, not seen failing first; safety and the TAR-detection test were.

## Found

- `unrar_sys` 0.5.8 does not link `advapi32`, which its code needs on Windows (MSVC): the program that uses it must (M1-1).
- The RAR check listed `version.rar`, `unicode.rar` and `solid.rar` from the crate's own test data; it was temporary and is not in the repository. Encrypted and split RAR archives were not tried.
- A `.gz` starting with 512 zero bytes was read as an empty TAR; now the name decides.
- PPMd is left out: `ppmd-rust` is CC0/MIT-0, outside the allowed licences.
- The ZIP reader merges duplicate names before Bale sees them; duplicates on disk are still never overwritten.
- Names: `bale` is taken on npm and crates.io (nothing is published there: `publish = false`). Trademark not searched.
