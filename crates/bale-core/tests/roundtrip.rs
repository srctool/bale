// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)] // helpers outside #[test] count as library code to clippy

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bale_core::Error;
use bale_core::formats::{Codec, Entry, EntryKind, Format, WriteOptions, create, open};

const STAMP: u64 = 1_700_000_000;

/// Bytes that do not compress (xorshift), so a truncated copy cannot pass by luck.
fn noise(len: usize) -> Vec<u8> {
    let mut x = 0x2545_f491_u32;
    (0..len)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect()
}

fn tree() -> Vec<(Entry, Vec<u8>)> {
    let file = |path: &str, data: Vec<u8>| {
        let mut e = Entry::file(path, data.len() as u64);
        e.modified = Some(UNIX_EPOCH + Duration::from_secs(STAMP));
        e.mode = Some(0o640);
        (e, data)
    };
    let mut dir = Entry::dir("folder");
    dir.modified = Some(UNIX_EPOCH + Duration::from_secs(STAMP));
    dir.mode = Some(0o755);
    vec![
        (dir, Vec::new()),
        file("folder/empty", Vec::new()),
        file("folder/ünïcode 漢.txt", b"halo".to_vec()),
        file("big.bin", noise(5 * 1024 * 1024)),
    ]
}

fn write(path: &Path, format: Format, password: Option<&str>, items: &[(Entry, Vec<u8>)]) {
    let options = WriteOptions {
        level: None,
        password: password.map(String::from),
    };
    let mut writer = create(path, format, &options).expect("create");
    for (entry, data) in items {
        writer.add(entry, &mut data.as_slice()).expect("add");
    }
    writer.finish().expect("finish");
}

fn read(
    path: &Path,
    password: Option<&str>,
) -> bale_core::Result<BTreeMap<String, (Entry, Vec<u8>)>> {
    let mut found = BTreeMap::new();
    open(path, password)?.visit(&mut |entry, data| {
        let mut bytes = Vec::new();
        data.read_to_end(&mut bytes)?;
        found.insert(
            entry.path.trim_end_matches('/').to_string(),
            (entry.clone(), bytes),
        );
        Ok(())
    })?;
    Ok(found)
}

fn close(a: Option<SystemTime>, b: Option<SystemTime>) -> bool {
    let (Some(a), Some(b)) = (a, b) else {
        return false;
    };
    a.duration_since(b)
        .or_else(|_| b.duration_since(a))
        .is_ok_and(|d| d <= Duration::from_secs(2))
}

fn round_trip(format: Format, password: Option<&str>) {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.bin");
    write(&path, format, password, &tree());
    assert_eq!(open(&path, password).expect("open").format(), format);
    let found = read(&path, password).expect("read");
    assert_eq!(found.len(), tree().len());
    for (want, data) in tree() {
        let (got, bytes) = &found[&want.path];
        assert_eq!(got.kind, want.kind, "{}", want.path);
        assert!(bytes == &data, "{}: bytes differ", want.path);
        if want.kind == EntryKind::File {
            assert_eq!(got.mode.map(|m| m & 0o777), want.mode, "{}", want.path);
            assert!(
                close(got.modified, want.modified),
                "{}: {:?}",
                want.path,
                got.modified
            );
        }
    }
}

#[test]
fn fr12_roundtrip_zip() {
    round_trip(Format::Zip, None);
}

#[test]
fn fr12_zip_aes256_roundtrip() {
    round_trip(Format::Zip, Some("rahasia"));
}

#[test]
fn fr12_roundtrip_tar() {
    round_trip(Format::Tar(None), None);
}

#[test]
fn fr12_roundtrip_compressed_tar() {
    for codec in [Codec::Gzip, Codec::Zstd, Codec::Xz, Codec::Bzip2] {
        round_trip(Format::Tar(Some(codec)), None);
    }
}

#[test]
fn fr12_roundtrip_single_file() {
    for codec in [Codec::Gzip, Codec::Zstd, Codec::Xz, Codec::Bzip2] {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("data.bin.z");
        let data = noise(100_000);
        write(
            &path,
            Format::Single(codec),
            None,
            &[(Entry::file("data.bin", 100_000), data.clone())],
        );
        assert_eq!(open(&path, None).unwrap().format(), Format::Single(codec));
        let found = read(&path, None).unwrap();
        assert!(found["data.bin"].1 == data, "{codec:?}");
    }
}

#[test]
fn fr12_roundtrip_sevenz() {
    round_trip(Format::SevenZ, None);
}

#[test]
fn fr12_sevenz_aes_roundtrip() {
    round_trip(Format::SevenZ, Some("rahasia"));
}

#[test]
fn fr8_wrong_password_is_password_wrong() {
    for format in [Format::Zip, Format::SevenZ] {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("a.bin");
        write(&path, format, Some("rahasia"), &tree());
        for password in [None, Some("salah")] {
            let result = read(&path, password);
            assert!(
                result
                    .as_ref()
                    .is_err_and(|e| e.code() == "bale-open-password-wrong"),
                "{format:?} {password:?}: {:?}",
                result.err()
            );
        }
    }
}

#[test]
fn fr12_password_on_tar_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    let options = WriteOptions {
        level: None,
        password: Some("x".into()),
    };
    for format in [Format::Tar(None), Format::Single(Codec::Gzip)] {
        let result = create(&tmp.path().join("a"), format, &options);
        assert!(matches!(result, Err(Error::Unsupported(_))));
    }
}

#[test]
fn fr1_unknown_bytes_are_format_unsupported() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    fs::write(&path, b"this is not an archive").unwrap();
    assert!(matches!(open(&path, None), Err(Error::Unsupported(_))));
}

#[test]
fn fr1_reads_solid_sevenz() {
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, SourceReader};
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("solid.7z");
    let mut writer = ArchiveWriter::create(&path).unwrap();
    let entries = vec![ArchiveEntry::new_file("a"), ArchiveEntry::new_file("b")];
    let sources: Vec<SourceReader<&[u8]>> =
        vec![b"one".as_slice().into(), b"two".as_slice().into()];
    writer.push_archive_entries(entries, sources).unwrap();
    writer.finish().unwrap();
    let found = read(&path, None).unwrap();
    assert_eq!(found["a"].1, b"one");
    assert_eq!(found["b"].1, b"two");
}

#[test]
fn fr1_a_gzip_of_zeros_is_one_file_not_an_empty_tar() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("disk.img.gz");
    write(
        &path,
        Format::Single(Codec::Gzip),
        None,
        &[(Entry::file("disk.img", 4096), vec![0; 4096])],
    );
    assert_eq!(
        open(&path, None).unwrap().format(),
        Format::Single(Codec::Gzip)
    );
}

#[test]
fn fr1_empty_tars_are_still_tars() {
    let tmp = tempfile::tempdir().unwrap();
    for (name, format) in [
        ("a.tar", Format::Tar(None)),
        ("a.tar.gz", Format::Tar(Some(Codec::Gzip))),
        ("a.tgz", Format::Tar(Some(Codec::Gzip))),
    ] {
        let path = tmp.path().join(name);
        write(&path, format, None, &[]);
        assert_eq!(open(&path, None).unwrap().format(), format, "{name}");
    }
}
