# M1 results

2026-12-26, on the packed `aarch64-apple-darwin` `.sprout` (its sidecar driven over stdio by a stand-in host, not by Croft).

| Criterion | Result |
|---|---|
| AC-1 a 2 GB ZIP lists in under 1 s; an image previews without extracting | Pass: 2.00 GiB, 2049 entries, listed in 580 ms; the picture streamed and no file appeared |
| AC-2 a folder compresses to `.tar.zst` without ignored files; cancel leaves nothing | Pass: `build/` and `*.log` left out; the cancelled job changed no file |
| AC-3 `../` and absolute entries write nothing outside the target | Pass: 3 entries skipped |
| AC-4 RAR opens and extracts; making RAR is not offered | Pass: `version.rar`, `solid.rar`; `rar` refused as a format |

The views were also run in a browser against the real sidecar: compress, extract, overwrite and test.

Not done here: installing in a real Croft, Windows and Linux beyond CI's build and start check, and archives from WinRAR or 7-Zip. These are in `release-checks.md`.
