// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::time::{Duration, Instant};

use bale_core::formats::{Entry, Format, WriteOptions, create, open};

/// NFR-1 is about the central directory, so empty entries measure the same work as a 2 GB ZIP.
#[test]
fn nfr1_lists_50k_entries_under_1s() {
    let dir = tempfile::tempdir().expect("temp dir");
    let path = dir.path().join("many.zip");
    let mut writer = create(&path, Format::Zip, &WriteOptions::default()).expect("create");
    for n in 0..50_000 {
        let entry = Entry::file(&format!("folder{}/file{n}.txt", n % 100), 0);
        writer.add(&entry, &mut std::io::empty()).expect("add");
    }
    writer.finish().expect("finish");

    // The fastest of three: a busy machine can slow any one run, never speed it up.
    let mut took = Duration::MAX;
    for _ in 0..3 {
        let start = Instant::now();
        let entries = open(&path, None).expect("open").entries().expect("list");
        took = took.min(start.elapsed());
        assert_eq!(entries.len(), 50_000);
        if took < Duration::from_secs(1) {
            break;
        }
    }
    println!("listed 50000 entries in {took:?}");
    assert!(took < Duration::from_secs(1), "{took:?}");
}
