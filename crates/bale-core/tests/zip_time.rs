// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)]

//! ZIP keeps the clock time where it was made, with no zone: it is read and written as this
//! machine's (FR-2).

use std::fs::File;
use std::io::Write;
use std::time::SystemTime;

use bale_core::formats::{self, Entry, Format, WriteOptions, create};
use chrono::{Local, TimeZone};
use zip::write::SimpleFileOptions;

/// 14:30:10 on a day with no clock change anywhere.
fn afternoon() -> SystemTime {
    Local
        .with_ymd_and_hms(2025, 6, 15, 14, 30, 10)
        .unwrap()
        .into()
}

#[test]
fn fr2_a_zip_time_is_read_as_local() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    let mut writer = zip::ZipWriter::new(File::create(&path).unwrap());
    let stamp = zip::DateTime::from_date_and_time(2025, 6, 15, 14, 30, 10).unwrap();
    writer
        .start_file(
            "a.txt",
            SimpleFileOptions::default().last_modified_time(stamp),
        )
        .unwrap();
    writer.write_all(b"x").unwrap();
    writer.finish().unwrap();

    let entries = formats::open(&path, None).unwrap().entries().unwrap();

    assert_eq!(entries[0].modified, Some(afternoon()));
}

#[test]
fn fr2_a_zip_time_is_written_as_local() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    let mut writer = create(&path, Format::Zip, &WriteOptions::default()).unwrap();
    let mut entry = Entry::file("a.txt", 1);
    entry.modified = Some(afternoon());
    writer.add(&entry, &mut "x".as_bytes()).unwrap();
    writer.finish().unwrap();

    let mut archive = zip::ZipArchive::new(File::open(&path).unwrap()).unwrap();
    let stored = archive.by_index(0).unwrap().last_modified().unwrap();

    assert_eq!((stored.hour(), stored.minute()), (14, 30));
}
