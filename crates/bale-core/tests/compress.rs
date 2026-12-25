// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)] // helpers outside #[test] count as library code to clippy

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use bale_core::Error;
use bale_core::compress::{Options, compress, estimate};
use bale_core::control::Control;
use bale_core::formats::{Codec, Format, open};

fn options(format: Format) -> Options {
    Options {
        format,
        level: None,
        password: None,
        leave_out_ignored: true,
    }
}

fn put(root: &Path, path: &str, data: &[u8]) {
    let path = root.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, data).unwrap();
}

/// Paths in the archive and their bytes, folders included.
fn contents(path: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    open(path, None)
        .unwrap()
        .visit(&mut |entry, data| {
            let mut bytes = Vec::new();
            data.read_to_end(&mut bytes)?;
            found.insert(entry.path.trim_end_matches('/').to_string(), bytes);
            Ok(())
        })
        .unwrap();
    found
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

fn project() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path().join("app");
    put(&dir, ".gitignore", b"build/\n*.log\n");
    put(&dir, "src/main.rs", b"fn main() {}");
    put(&dir, "build/out.bin", &[1; 64]);
    put(&dir, "run.log", b"noise");
    put(&dir, ".env.example", b"A=1");
    put(&dir, ".bale-temp/open/secret.txt", b"temp");
    fs::create_dir_all(dir.join("empty")).unwrap();
    (tmp, dir)
}

#[test]
fn fr12_leaves_out_ignored() {
    let (tmp, dir) = project();
    let out = tmp.path().join("app.tar.zst");
    let items = [dir.clone()];
    let options = options(Format::Tar(Some(Codec::Zstd)));

    let seen = estimate(&items, &options, &Control::default()).unwrap();
    assert_eq!((seen.files, seen.left_out), (3, 2));
    assert!(seen.bytes > 0 && seen.estimated_bytes > 0);

    let report = compress(&items, &out, &options, &Control::default()).unwrap();
    assert_eq!((report.files, report.left_out), (3, 2));
    let found = contents(&out);
    let paths: Vec<&str> = found.keys().map(String::as_str).collect();
    assert_eq!(
        paths,
        [
            "app",
            "app/.env.example",
            "app/.gitignore",
            "app/empty",
            "app/src",
            "app/src/main.rs",
        ]
    );
    assert_eq!(found["app/src/main.rs"], b"fn main() {}");
}

#[test]
fn fr12_keeps_everything_when_asked() {
    let (tmp, dir) = project();
    let out = tmp.path().join("app.zip");
    let mut options = options(Format::Zip);
    options.leave_out_ignored = false;
    let report = compress(&[dir], &out, &options, &Control::default()).unwrap();
    assert_eq!((report.files, report.left_out), (5, 0));
    let found = contents(&out);
    assert!(found.contains_key("app/build/out.bin") && found.contains_key("app/run.log"));
    // Bale's own temp folder never goes in.
    assert!(!found.keys().any(|p| p.contains(".bale-temp")));
}

#[test]
fn fr12_output_is_not_its_own_input() {
    let (_tmp, dir) = project();
    let out = dir.join("self.tar");
    compress(
        std::slice::from_ref(&dir),
        &out,
        &options(Format::Tar(None)),
        &Control::default(),
    )
    .unwrap();
    let found = contents(&out);
    assert!(
        !found
            .keys()
            .any(|p| p.ends_with("self.tar") || p.contains(".bale-partial")),
        "{:?}",
        found.keys()
    );
}

#[test]
fn fr12_same_names_from_two_folders_are_both_kept() {
    let tmp = tempfile::tempdir().unwrap();
    put(tmp.path(), "a/note.txt", b"a");
    put(tmp.path(), "b/note.txt", b"b");
    let out = tmp.path().join("two.zip");
    let items = [tmp.path().join("a/note.txt"), tmp.path().join("b/note.txt")];
    compress(&items, &out, &options(Format::Zip), &Control::default()).unwrap();
    let found = contents(&out);
    assert_eq!(found["note.txt"], b"a");
    assert_eq!(found["note (2).txt"], b"b");
}

#[test]
fn fr12_an_existing_file_is_never_replaced() {
    let (tmp, dir) = project();
    let out = tmp.path().join("old.zip");
    fs::write(&out, b"keep me").unwrap();
    let result = compress(&[dir], &out, &options(Format::Zip), &Control::default());
    assert!(matches!(result, Err(Error::Exists(_))), "{result:?}");
    assert_eq!(fs::read(&out).unwrap(), b"keep me");
}

#[test]
fn fr12_one_file_formats_take_one_file() {
    let (tmp, dir) = project();
    let single = options(Format::Single(Codec::Gzip));
    let out = tmp.path().join("x.gz");
    let result = compress(
        std::slice::from_ref(&dir),
        &out,
        &single,
        &Control::default(),
    );
    assert!(matches!(result, Err(Error::Unsupported(_))), "{result:?}");
    compress(
        &[dir.join("src/main.rs")],
        &out,
        &single,
        &Control::default(),
    )
    .unwrap();
    assert_eq!(contents(&out)["x"], b"fn main() {}");
}

#[test]
fn r2_tar_refuses_a_password() {
    let (tmp, dir) = project();
    let mut options = options(Format::Tar(Some(Codec::Gzip)));
    options.password = Some("rahasia".into());
    let out = tmp.path().join("a.tar.gz");
    let result = compress(&[dir], &out, &options, &Control::default());
    assert!(matches!(result, Err(Error::Unsupported(_))), "{result:?}");
    assert_eq!(names(tmp.path()), ["app"]);
}

#[test]
fn ac2_cancel_leaves_no_file() {
    let tmp = tempfile::tempdir().unwrap();
    let mut x = 0x2545_f491_u32;
    let noise: Vec<u8> = (0..32 << 20)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    put(tmp.path(), "big/noise.bin", &noise);
    for format in [Format::Tar(Some(Codec::Zstd)), Format::Zip, Format::SevenZ] {
        let control = Control::default();
        let done = std::sync::Arc::new(AtomicBool::new(false));
        let watcher = {
            let control = control.clone();
            let done = done.clone();
            std::thread::spawn(move || {
                while control.progress.bytes.load(Ordering::Relaxed) == 0
                    && !done.load(Ordering::Relaxed)
                {
                    std::thread::yield_now();
                }
                control.cancel.store(true, Ordering::Relaxed);
            })
        };
        let out = tmp.path().join("big.out");
        let result = compress(&[tmp.path().join("big")], &out, &options(format), &control);
        done.store(true, Ordering::Relaxed);
        watcher.join().unwrap();
        assert!(
            matches!(result, Err(Error::Cancelled)),
            "{format:?} {result:?}"
        );
        assert_eq!(names(tmp.path()), ["big"], "{format:?}");
    }
}

#[cfg(unix)]
#[test]
fn fr16_links_are_stored_not_followed() {
    let tmp = tempfile::tempdir().unwrap();
    put(tmp.path(), "outside.txt", b"secret");
    put(tmp.path(), "in/a.txt", b"a");
    std::os::unix::fs::symlink("../outside.txt", tmp.path().join("in/link")).unwrap();
    let out = tmp.path().join("in.tar");
    compress(
        &[tmp.path().join("in")],
        &out,
        &options(Format::Tar(None)),
        &Control::default(),
    )
    .unwrap();
    assert_eq!(contents(&out)["in/link"], b"");
}
