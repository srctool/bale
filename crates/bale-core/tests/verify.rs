// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)] // helpers outside #[test] count as library code to clippy

#[path = "common/rar5.rs"]
mod rar5;

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use bale_core::Error;
use bale_core::control::Control;
use bale_core::formats::{Codec, Entry, Format, WriteOptions, create, open};
use bale_core::test::verify;
use rar5::Item;

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures")
        .join(name)
}

fn check(path: &Path, password: Option<&str>) -> bale_core::Result<Vec<(String, Error)>> {
    verify(open(path, password)?.as_mut(), &Control::default())
}

fn names(bad: &[(String, Error)]) -> Vec<&str> {
    for (name, error) in bad {
        assert!(matches!(error, Error::Damaged(_)), "{name}: {error:?}");
    }
    bad.iter().map(|(name, _)| name.as_str()).collect()
}

/// Flips a byte at the start of the first place `find` appears.
fn corrupt(path: &Path, find: &[u8]) {
    let mut bytes = fs::read(path).unwrap();
    let at = bytes.windows(find.len()).position(|w| w == find).unwrap();
    bytes[at] ^= 0xff;
    fs::write(path, bytes).unwrap();
}

fn listing(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut all: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| {
            let e = e.unwrap();
            (e.path(), e.metadata().unwrap().len())
        })
        .collect();
    all.sort();
    all
}

#[test]
fn fr6_reports_the_bad_entry_and_writes_nothing() {
    use zip::write::SimpleFileOptions;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    let stored = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    for (name, data) in [
        ("one", "first data"),
        ("two", "second data"),
        ("three", "third"),
    ] {
        zip.start_file(name, stored).unwrap();
        zip.write_all(data.as_bytes()).unwrap();
    }
    zip.finish().unwrap();
    corrupt(&path, b"second data");
    let before = listing(tmp.path());
    let control = Control::default();

    let bad = verify(open(&path, None).unwrap().as_mut(), &control).unwrap();

    assert_eq!(names(&bad), ["two"]);
    // The entries after the bad one are still checked.
    assert_eq!(control.progress.entries.load(Ordering::Relaxed), 3);
    assert_eq!(listing(tmp.path()), before);
}

#[test]
fn fr6_names_an_entry_whose_header_is_broken() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    let mut writer = create(&path, Format::Zip, &WriteOptions::default()).unwrap();
    for name in ["one", "two"] {
        writer
            .add(&Entry::file(name, 1), &mut b"x".as_slice())
            .unwrap();
    }
    writer.finish().unwrap();
    // The first local header's signature; the central directory stays readable.
    corrupt(&path, b"PK\x03\x04");
    let mut bytes = fs::read(&path).unwrap();
    bytes[..4].copy_from_slice(b"PK\x03\x04");
    let second = bytes[4..]
        .windows(4)
        .position(|w| w == b"PK\x03\x04")
        .unwrap()
        + 4;
    bytes[second] ^= 0xff;
    fs::write(&path, bytes).unwrap();

    let bad = check(&path, None).unwrap();

    assert_eq!(names(&bad), ["two"]);
}

#[test]
fn fr6_reports_damage_in_each_stream_format() {
    let tmp = tempfile::tempdir().unwrap();
    // Cut off inside its only file.
    assert_eq!(
        check(&fixture("evil/truncated.tar"), None).unwrap().len(),
        1
    );
    assert_eq!(check(&fixture("evil/wrong-crc.gz"), None).unwrap().len(), 1);

    for (file, format) in [
        ("a.7z", Format::SevenZ),
        ("a.tar.gz", Format::Tar(Some(Codec::Gzip))),
        ("a.tar.zst", Format::Tar(Some(Codec::Zstd))),
    ] {
        let path = tmp.path().join(file);
        let noise: Vec<u8> = (0..200_000_u32)
            .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
            .collect();
        let mut writer = create(&path, format, &WriteOptions::default()).unwrap();
        writer
            .add(&Entry::file("noise", noise.len() as u64), &mut &noise[..])
            .unwrap();
        writer.finish().unwrap();
        let mut bytes = fs::read(&path).unwrap();
        let middle = bytes.len() / 2;
        bytes[middle] ^= 0xff;
        fs::write(&path, bytes).unwrap();

        // A damaged container may not get as far as naming an entry.
        match check(&path, None) {
            Ok(bad) => assert_eq!(names(&bad), ["noise"], "{file}"),
            Err(error) => assert!(matches!(error, Error::Damaged(_)), "{file}: {error:?}"),
        }
    }

    let rar = tmp.path().join("a.rar");
    let items = [Item::file("one", b"first data"), Item::file("two", b"ok")];
    fs::write(&rar, rar5::archive(&items, None, false)).unwrap();
    corrupt(&rar, b"first data");
    assert_eq!(names(&check(&rar, None).unwrap())[0], "one");
}

#[test]
fn fr6_good_archives_pass() {
    let tmp = tempfile::tempdir().unwrap();
    for (file, format, password) in [
        ("a.zip", Format::Zip, None),
        ("p.zip", Format::Zip, Some("pw")),
        ("a.7z", Format::SevenZ, None),
        ("p.7z", Format::SevenZ, Some("pw")),
        ("a.tar", Format::Tar(None), None),
        ("a.tar.gz", Format::Tar(Some(Codec::Gzip)), None),
        ("a.tar.bz2", Format::Tar(Some(Codec::Bzip2)), None),
        ("a.tar.xz", Format::Tar(Some(Codec::Xz)), None),
        ("a.tar.zst", Format::Tar(Some(Codec::Zstd)), None),
        ("a.gz", Format::Single(Codec::Gzip), None),
    ] {
        let path = tmp.path().join(file);
        let options = WriteOptions {
            level: None,
            password: password.map(String::from),
        };
        let mut writer = create(&path, format, &options).unwrap();
        writer
            .add(&Entry::file("f", 5), &mut b"hello".as_slice())
            .unwrap();
        writer.finish().unwrap();

        let bad = check(&path, password).unwrap();

        assert!(bad.is_empty(), "{file}: {bad:?}");
    }
    for (file, password) in [
        ("rar/version.rar", None),
        ("rar/solid.rar", None),
        ("rar/encrypted-files.rar", Some("unrar")),
        ("rar/encrypted-names.rar", Some("password")),
    ] {
        let bad = check(&fixture(file), password).unwrap();
        assert!(bad.is_empty(), "{file}: {bad:?}");
    }
}

#[test]
fn fr6_a_missing_password_is_not_reported_as_damage() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("p.zip");
    let options = WriteOptions {
        level: None,
        password: Some("pw".into()),
    };
    let mut writer = create(&path, Format::Zip, &options).unwrap();
    writer
        .add(&Entry::file("f", 1), &mut b"x".as_slice())
        .unwrap();
    writer.finish().unwrap();

    for archive in [path, fixture("rar/encrypted-files.rar")] {
        for password in [None, Some("wrong")] {
            let error = check(&archive, password).expect_err("locked");
            assert_eq!(error.code(), "bale-open-password-wrong", "{error:?}");
        }
    }
}

#[test]
fn nfr4_a_cancelled_test_stops() {
    let control = Control::default();
    control.cancel.store(true, Ordering::Relaxed);
    let mut reader = open(&fixture("rar/version.rar"), None).unwrap();

    let result = verify(reader.as_mut(), &control);

    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
}
