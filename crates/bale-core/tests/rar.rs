// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)] // helpers outside #[test] count as library code to clippy

#[path = "common/rar5.rs"]
mod rar5;

use std::fs;
use std::path::{Path, PathBuf};

use bale_core::Error;
use bale_core::control::Control;
use bale_core::extract::{Selection, extract};
use bale_core::formats::{EntryKind, Format, Reader, WriteOptions, create, open};
use bale_core::safety::Limits;
use rar5::Item;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/rar")
        .join(name)
}

fn contents(reader: &mut dyn Reader) -> bale_core::Result<Vec<(String, Vec<u8>)>> {
    let mut all = Vec::new();
    reader.visit(&mut |entry, data| {
        let mut bytes = Vec::new();
        data.read_to_end(&mut bytes)?;
        all.push((entry.path.clone(), bytes));
        Ok(())
    })?;
    Ok(all)
}

/// Several megabytes, so the data crosses many chunks and two volume borders.
fn big() -> Vec<u8> {
    (0..3_000_000_u32).map(|i| (i % 251) as u8).collect()
}

fn volume_set(dir: &Path) -> Vec<u8> {
    let big = big();
    let piece = |from: usize, to: usize| Item {
        data: &big[from..to],
        split_before: from > 0,
        split_after: to < big.len(),
        ..Item::file("folder/big.bin", &big)
    };
    let parts = [
        rar5::archive(&[piece(0, 1_000_000)], Some(0), true),
        rar5::archive(&[piece(1_000_000, 2_000_000)], Some(1), true),
        rar5::archive(
            &[
                piece(2_000_000, big.len()),
                Item::file("small.txt", b"halo"),
            ],
            Some(2),
            false,
        ),
    ];
    for (n, part) in parts.iter().enumerate() {
        fs::write(dir.join(format!("set.part{}.rar", n + 1)), part).unwrap();
    }
    big
}

#[test]
fn fr1_lists_rar() {
    let mut reader = open(&fixture("version.rar"), None).unwrap();
    assert_eq!(reader.format(), Format::Rar);
    let entries = reader.entries().unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].path, "VERSION");
    assert_eq!(entries[0].kind, EntryKind::File);
    assert!(entries[0].modified.is_some());
    let read = contents(reader.as_mut()).unwrap();
    assert_eq!(read[0].1.len() as u64, entries[0].size.unwrap());
}

#[test]
fn fr1_reads_a_rar_volume_set() {
    let dir = tempfile::tempdir().unwrap();
    let big = volume_set(dir.path());
    // Any part opens the whole set.
    for part in ["set.part1.rar", "set.part3.rar"] {
        let mut reader = open(&dir.path().join(part), None).unwrap();
        let names: Vec<String> = reader
            .entries()
            .unwrap()
            .into_iter()
            .map(|e| e.path)
            .collect();
        assert_eq!(names, ["folder/big.bin", "small.txt"]);
        assert_eq!(reader.volumes().len(), 3);
        let read = contents(reader.as_mut()).unwrap();
        assert_eq!(read[0].1, big);
        assert_eq!(read[1].1, b"halo");
    }
}

#[test]
fn fr1_names_a_missing_rar_volume() {
    let dir = tempfile::tempdir().unwrap();
    volume_set(dir.path());
    fs::remove_file(dir.path().join("set.part2.rar")).unwrap();
    let missing = |path: PathBuf| match open(&path, None).map(|_| ()) {
        Err(Error::VolumeMissing(name)) => name,
        other => panic!("{other:?}"),
    };
    assert_eq!(missing(dir.path().join("set.part1.rar")), "set.part2.rar");
    fs::remove_file(dir.path().join("set.part1.rar")).unwrap();
    assert_eq!(missing(dir.path().join("set.part3.rar")), "set.part1.rar");
}

#[test]
fn fr1_a_reader_that_stops_early_is_not_an_error() {
    let dir = tempfile::tempdir().unwrap();
    volume_set(dir.path());
    let mut reader = open(&dir.path().join("set.part1.rar"), None).unwrap();
    let mut seen = 0;
    reader
        .visit(&mut |_, data| {
            let mut one = [0; 1];
            data.read_exact(&mut one)?;
            seen += 1;
            Ok(())
        })
        .unwrap();
    assert_eq!(seen, 2);
    let stopped = reader.visit(&mut |_, _| Err(Error::Cancelled));
    assert!(matches!(stopped, Err(Error::Cancelled)));
}

#[test]
fn fr8_reads_locked_rar_with_its_password_only() {
    let path = fixture("encrypted-files.rar");
    let mut reader = open(&path, None).unwrap();
    assert!(reader.entries().unwrap()[0].encrypted);
    assert!(matches!(
        contents(reader.as_mut()),
        Err(Error::PasswordWrong)
    ));
    let mut wrong = open(&path, Some("nope")).unwrap();
    assert!(matches!(
        contents(wrong.as_mut()),
        Err(Error::PasswordWrong)
    ));
    let mut right = open(&path, Some("unrar")).unwrap();
    assert_eq!(
        contents(right.as_mut()).unwrap()[0].1,
        b"target\nCargo.lock\n"
    );

    let hidden = fixture("encrypted-names.rar");
    for password in [None, Some("nope")] {
        assert!(matches!(open(&hidden, password), Err(Error::PasswordWrong)));
    }
    assert!(open(&hidden, Some("password")).is_ok());
}

#[test]
fn ac3_hostile_rar_writes_nothing_outside_the_target() {
    let root = tempfile::tempdir().unwrap();
    let archive = root.path().join("evil.rar");
    let link = Item {
        link: Some("../../outside"),
        ..Item::file("link", b"")
    };
    let items = [
        Item::file("../escape.txt", b"x"),
        Item::file("/absolute.txt", b"x"),
        link,
        Item::file("good.txt", b"ok"),
    ];
    fs::write(&archive, rar5::archive(&items, None, false)).unwrap();
    let out = root.path().join("out");

    let mut reader = open(&archive, None).unwrap();
    let kinds: Vec<EntryKind> = reader.entries().unwrap().iter().map(|e| e.kind).collect();
    assert_eq!(kinds[2], EntryKind::Symlink);
    let packed = fs::metadata(&archive).unwrap().len();
    let report = extract(
        reader.as_mut(),
        packed,
        &out,
        &Selection::All,
        &Limits::default(),
        &mut |c| panic!("asked about {}", c.path),
        &Control::default(),
    )
    .unwrap();

    assert_eq!(fs::read(out.join("good.txt")).unwrap(), b"ok");
    assert_eq!(report.skipped.len(), 3, "{:?}", report.skipped);
    assert!(fs::symlink_metadata(out.join("link")).is_err());
    let mut left: Vec<String> = fs::read_dir(root.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    left.sort();
    assert_eq!(left, ["evil.rar", "out"]);
}

#[test]
fn ac4_rar_cannot_be_created() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("new.rar");
    let made = create(&path, Format::Rar, &WriteOptions::default());
    assert!(matches!(made, Err(Error::Unsupported(_))));
    assert!(!path.exists());
}

#[test]
fn fr1_a_damaged_rar_entry_is_reported() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("bad.rar");
    let mut bytes = rar5::archive(&[Item::file("a.txt", b"halo")], None, false);
    let at = bytes.windows(4).position(|w| w == b"halo").unwrap();
    bytes[at] ^= 1;
    fs::write(&path, bytes).unwrap();
    let mut reader = open(&path, None).unwrap();
    assert!(matches!(contents(reader.as_mut()), Err(Error::Damaged(_))));
}

#[test]
fn fr5_extracts_selected_from_rar() {
    let root = tempfile::tempdir().unwrap();
    let archive = root.path().join("a.rar");
    let items = [
        Item::file("skip.txt", b"no"),
        Item::file("take.txt", b"yes"),
    ];
    fs::write(&archive, rar5::archive(&items, None, false)).unwrap();
    let out = root.path().join("out");

    extract(
        open(&archive, None).unwrap().as_mut(),
        1 << 20,
        &out,
        &Selection::Paths(vec!["take.txt".into()]),
        &Limits::default(),
        &mut |c| panic!("asked about {}", c.path),
        &Control::default(),
    )
    .unwrap();

    assert_eq!(fs::read(out.join("take.txt")).unwrap(), b"yes");
    assert!(!out.join("skip.txt").exists());
}
