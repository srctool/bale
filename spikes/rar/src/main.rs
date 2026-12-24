// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// unrar_sys 0.5.8 calls advapi32 (registry, tokens, random) but its build script does not link it.
#[cfg(windows)]
#[link(name = "advapi32")]
unsafe extern "system" {}

// Lists the RAR files given as arguments; fails if one cannot be listed or is empty.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    assert!(!paths.is_empty(), "no archives given");
    for path in paths {
        let mut count = 0;
        for entry in unrar::Archive::new(&path).open_for_listing()? {
            println!("{path}: {}", entry?.filename.display());
            count += 1;
        }
        assert!(count > 0, "{path} lists nothing");
    }
    Ok(())
}
