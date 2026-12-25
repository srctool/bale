// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)] // helpers outside #[test] count as library code to clippy

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use bale_core::Error;
use bale_core::control::Control;
use bale_core::extract::{Answer, Conflict, Reply, Report, Selection, extract};
use bale_core::formats::{Codec, Entry, Format, Reader, Visit, WriteOptions, create, open};
use bale_core::safety::{Limits, Refusal};

/// A name ending in `/` is a folder.
fn archive(path: &Path, format: Format, items: &[(&str, &[u8])]) {
    let mut writer = create(path, format, &WriteOptions::default()).unwrap();
    for (name, data) in items {
        let entry = match name.strip_suffix('/') {
            Some(dir) => Entry::dir(dir),
            None => Entry::file(name, data.len() as u64),
        };
        writer.add(&entry, &mut &**data).unwrap();
    }
    writer.finish().unwrap();
}

fn run(
    archive: &Path,
    target: &Path,
    selection: &Selection,
    control: &Control,
    ask: &mut dyn FnMut(&Conflict) -> Reply,
) -> bale_core::Result<Report> {
    extract(
        open(archive, None)?.as_mut(),
        fs::metadata(archive)?.len(),
        target,
        selection,
        &Limits::default(),
        ask,
        control,
    )
}

fn all(answer: Answer) -> impl FnMut(&Conflict) -> Reply {
    move |_| Reply {
        answer,
        apply_to_all: false,
    }
}

fn never(conflict: &Conflict) -> Reply {
    panic!("asked about {}", conflict.path)
}

/// Every file below `root` with its contents; folders end in `/`.
fn tree(root: &Path) -> BTreeMap<String, Vec<u8>> {
    let mut found = BTreeMap::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for item in fs::read_dir(dir).unwrap() {
            let path = item.unwrap().path();
            let name = path.strip_prefix(root).unwrap().to_string_lossy();
            let name = name.replace('\\', "/");
            if path.is_dir() {
                found.insert(format!("{name}/"), Vec::new());
                todo.push(path);
            } else {
                found.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    found
}

fn want(items: &[(&str, &[u8])]) -> BTreeMap<String, Vec<u8>> {
    items
        .iter()
        .map(|(n, d)| (n.to_string(), d.to_vec()))
        .collect()
}

#[test]
fn fr5_extracts_selected() {
    for (name, format) in [
        ("a.zip", Format::Zip),
        ("a.7z", Format::SevenZ),
        ("a.tar.gz", Format::Tar(Some(Codec::Gzip))),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join(name);
        // Unselected entries before the selected ones, so a solid stream has to be read past them.
        archive(
            &path,
            format,
            &[
                ("skip.txt", b"no"),
                ("docs/", b""),
                ("docs/a.txt", b"aaa"),
                ("docs-old/b.txt", b"bbb"),
                ("one.txt", b"one"),
                ("last.txt", b"no"),
            ],
        );
        let out = tmp.path().join("out");
        let selection = Selection::Paths(vec!["docs".into(), "one.txt".into()]);
        let control = Control::default();

        let report = run(&path, &out, &selection, &control, &mut never).unwrap();

        assert_eq!(
            tree(&out),
            want(&[("docs/", b""), ("docs/a.txt", b"aaa"), ("one.txt", b"one")]),
            "{name}"
        );
        assert_eq!(report.written, 2, "{name}");
        assert_eq!(control.progress.bytes.load(Ordering::Relaxed), 6, "{name}");
        assert_eq!(
            control.progress.entries.load(Ordering::Relaxed),
            3,
            "{name}"
        );
    }
}

#[test]
fn fr5_selecting_plain_files_needs_no_password() {
    let tmp = tempfile::tempdir().unwrap();
    let path = mixed_zip(tmp.path(), "secret");
    let out = tmp.path().join("out");
    let selection = Selection::Paths(vec!["plain.txt".into()]);

    run(&path, &out, &selection, &Control::default(), &mut never).unwrap();

    assert_eq!(tree(&out), want(&[("plain.txt", b"plain")]));
}

/// `plain.txt` unlocked, then `locked.txt` with `password`.
fn mixed_zip(dir: &Path, password: &str) -> PathBuf {
    use zip::write::SimpleFileOptions;
    let path = dir.join("mixed.zip");
    let mut zip = zip::ZipWriter::new(File::create(&path).unwrap());
    zip.start_file("plain.txt", SimpleFileOptions::default())
        .unwrap();
    zip.write_all(b"plain").unwrap();
    let locked = SimpleFileOptions::default().with_aes_encryption(zip::AesMode::Aes256, password);
    zip.start_file("locked.txt", locked).unwrap();
    zip.write_all(b"locked").unwrap();
    zip.finish().unwrap();
    path
}

#[test]
fn fr8_a_wrong_password_halfway_names_the_entry_and_leaves_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let path = mixed_zip(tmp.path(), "secret");
    for password in [None, Some("wrong")] {
        let out = tmp.path().join("out");
        let result = extract(
            open(&path, password).unwrap().as_mut(),
            fs::metadata(&path).unwrap().len(),
            &out,
            &Selection::All,
            &Limits::default(),
            &mut never,
            &Control::default(),
        );
        let error = result.expect_err("locked entry");
        assert_eq!(error.code(), "bale-open-password-wrong");
        assert!(error.to_string().contains("locked.txt"), "{error}");
        assert!(!out.exists());
    }
}

#[test]
fn fr5_replace_and_skip_do_what_they_say() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    archive(&path, Format::Zip, &[("d/f", b"new"), ("d/g", b"added")]);
    for (answer, f, written) in [(Answer::Replace, b"new", 2), (Answer::Skip, b"old", 1)] {
        let out = tmp.path().join(format!("{answer:?}"));
        fs::create_dir_all(out.join("d")).unwrap();
        fs::write(out.join("d/f"), b"old").unwrap();
        let mut asked = Vec::new();

        let report = run(
            &path,
            &out,
            &Selection::All,
            &Control::default(),
            &mut |c| {
                asked.push(c.path.clone());
                Reply {
                    answer,
                    apply_to_all: false,
                }
            },
        )
        .unwrap();

        // Folders merge without a question.
        assert_eq!(asked, ["d/f"]);
        assert_eq!(report.written, written, "{answer:?}");
        assert_eq!(
            tree(&out),
            want(&[("d/", b""), ("d/f", f), ("d/g", b"added")])
        );
        let kept: &[(String, Refusal)] = &[("d/f".into(), Refusal::Kept)];
        if answer == Answer::Skip {
            assert_eq!(report.skipped, kept);
        } else {
            assert!(report.skipped.is_empty());
        }
    }
}

#[test]
fn fr5_keep_both_renames() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    archive(
        &path,
        Format::Zip,
        &[("a.txt", b"new"), (".env", b"new"), ("plain", b"new")],
    );
    let out = tmp.path().join("out");
    fs::create_dir(&out).unwrap();
    for name in ["a.txt", "a (2).txt", ".env", "plain"] {
        fs::write(out.join(name), b"old").unwrap();
    }

    run(
        &path,
        &out,
        &Selection::All,
        &Control::default(),
        &mut all(Answer::KeepBoth),
    )
    .unwrap();

    assert_eq!(
        tree(&out),
        want(&[
            (".env", b"old"),
            (".env (2)", b"new"),
            ("a (2).txt", b"old"),
            ("a (3).txt", b"new"),
            ("a.txt", b"old"),
            ("plain", b"old"),
            ("plain (2)", b"new"),
        ])
    );
}

#[test]
fn fr5_apply_to_all_asks_once() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    archive(&path, Format::Zip, &[("a", b"new"), ("b", b"new")]);
    let out = tmp.path().join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("a"), b"old").unwrap();
    fs::write(out.join("b"), b"old").unwrap();
    let mut asked = 0;

    run(
        &path,
        &out,
        &Selection::All,
        &Control::default(),
        &mut |_| {
            asked += 1;
            Reply {
                answer: Answer::Replace,
                apply_to_all: true,
            }
        },
    )
    .unwrap();

    assert_eq!(asked, 1);
    assert_eq!(tree(&out), want(&[("a", b"new"), ("b", b"new")]));
}

#[test]
fn fr5_cancel_keeps_existing_files() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    archive(
        &path,
        Format::Zip,
        &[("a", b"new"), ("b", b"new"), ("c", b"new")],
    );
    let out = tmp.path().join("out");
    fs::create_dir(&out).unwrap();
    fs::write(out.join("a"), b"old a").unwrap();
    fs::write(out.join("b"), b"old b").unwrap();
    let before = tree(&out);
    let control = Control::default();
    let cancel = control.cancel.clone();
    let mut asked = 0;

    // Cancelled at the second question, after "replace" was answered to the first.
    let result = run(&path, &out, &Selection::All, &control, &mut |_| {
        asked += 1;
        cancel.store(asked == 2, Ordering::Relaxed);
        Reply {
            answer: Answer::Replace,
            apply_to_all: false,
        }
    });

    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert_eq!(tree(&out), before);
}

#[test]
fn nfr4_a_cancelled_extraction_leaves_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    archive(&path, Format::Zip, &[("a", b"new")]);
    let out = tmp.path().join("out");
    let control = Control::default();
    control.cancel.store(true, Ordering::Relaxed);

    let result = run(&path, &out, &Selection::All, &control, &mut never);

    assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
    assert!(!out.exists());
}

#[test]
fn fr5_a_folder_is_never_replaced_by_a_file() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    archive(&path, Format::Zip, &[("x", b"file")]);
    let out = tmp.path().join("out");
    fs::create_dir_all(out.join("x")).unwrap();
    fs::write(out.join("x/precious"), b"keep").unwrap();

    let report = run(
        &path,
        &out,
        &Selection::All,
        &Control::default(),
        &mut all(Answer::Replace),
    )
    .unwrap();

    assert_eq!(tree(&out), want(&[("x/", b""), ("x/precious", b"keep")]));
    assert_eq!(report.skipped, [("x".into(), Refusal::FolderInTheWay)]);
    assert_eq!(report.written, 0);
}

#[cfg(unix)]
#[test]
fn fr16_a_link_already_in_the_target_is_never_followed() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    archive(&path, Format::Zip, &[("sub/f", b"new")]);
    let outside = tmp.path().join("outside");
    fs::create_dir(&outside).unwrap();
    for (answer, skipped) in [(Answer::Skip, 1), (Answer::Replace, 0)] {
        let out = tmp.path().join(format!("{answer:?}"));
        fs::create_dir(&out).unwrap();
        std::os::unix::fs::symlink(&outside, out.join("sub")).unwrap();

        let report = run(
            &path,
            &out,
            &Selection::All,
            &Control::default(),
            &mut all(answer),
        )
        .unwrap();

        assert_eq!(report.skipped.len(), skipped, "{answer:?}");
        assert!(tree(&outside).is_empty(), "{answer:?}");
    }
}

#[cfg(unix)]
#[test]
fn fr16_a_new_link_cannot_leave_through_an_old_one() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.tar");
    let mut writer = create(&path, Format::Tar(None), &WriteOptions::default()).unwrap();
    writer
        .add(&Entry::symlink("new", "old/secret"), &mut [].as_slice())
        .unwrap();
    writer.finish().unwrap();
    let out = tmp.path().join("out");
    fs::create_dir(&out).unwrap();
    fs::create_dir(tmp.path().join("outside")).unwrap();
    fs::write(tmp.path().join("outside/secret"), b"s").unwrap();
    std::os::unix::fs::symlink("../outside", out.join("old")).unwrap();

    let report = run(
        &path,
        &out,
        &Selection::All,
        &Control::default(),
        &mut never,
    )
    .unwrap();

    assert_eq!(report.skipped, [("new".into(), Refusal::LinkEscape)]);
    assert!(fs::symlink_metadata(out.join("new")).is_err());
}

#[test]
fn fr16_small_files_do_not_warn() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    let zeros = vec![0; 100_000];
    archive(&path, Format::Zip, &[("zeros", &zeros)]);
    assert!(fs::metadata(&path).unwrap().len() * 100 < 100_000);

    let out = tmp.path().join("out");
    let report = run(
        &path,
        &out,
        &Selection::All,
        &Control::default(),
        &mut never,
    )
    .unwrap();

    assert_eq!(report.written, 1);
}

/// One entry that never ends and cancels its own job as soon as it is read.
struct CancelsItself(Control);

impl std::io::Read for CancelsItself {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.0.cancel.store(true, Ordering::Relaxed);
        buf.fill(0);
        Ok(buf.len())
    }
}

impl Reader for CancelsItself {
    fn format(&self) -> Format {
        Format::Zip
    }

    fn entries(&mut self) -> bale_core::Result<Vec<Entry>> {
        Ok(Vec::new())
    }

    fn visit(&mut self, f: &mut Visit<'_>) -> bale_core::Result<()> {
        let mut entry = Entry::file("endless", 0);
        entry.size = None;
        f(&entry, self)
    }
}

#[test]
fn nfr4_cancel_stops_inside_a_large_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let out = tmp.path().join("out");
    let control = Control::default();
    // Selected or not: an entry being read past must stop too.
    for selection in [Selection::All, Selection::Paths(vec!["other".into()])] {
        control.cancel.store(false, Ordering::Relaxed);
        let result = extract(
            &mut CancelsItself(control.clone()),
            u64::MAX,
            &out,
            &selection,
            &Limits::default(),
            &mut never,
            &control,
        );
        assert!(matches!(result, Err(Error::Cancelled)), "{result:?}");
        assert!(!out.exists());
    }
}

#[cfg(unix)]
#[test]
fn fr5_a_failed_move_puts_everything_back() {
    use std::os::unix::fs::PermissionsExt;
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    archive(&path, Format::Zip, &[("a", b"new"), ("locked/b", b"new")]);
    let out = tmp.path().join("out");
    fs::create_dir_all(out.join("locked")).unwrap();
    fs::write(out.join("a"), b"old").unwrap();
    fs::set_permissions(out.join("locked"), fs::Permissions::from_mode(0o555)).unwrap();
    let before = tree(&out);

    let result = run(
        &path,
        &out,
        &Selection::All,
        &Control::default(),
        &mut all(Answer::Replace),
    );

    fs::set_permissions(out.join("locked"), fs::Permissions::from_mode(0o755)).unwrap();
    assert!(matches!(result, Err(Error::Io(_))), "{result:?}");
    assert_eq!(tree(&out), before);
}

#[test]
fn fr6_a_damaged_tar_gz_is_not_extracted() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.tar.gz");
    let noise: Vec<u8> = (0..200_000_u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();
    archive(&path, Format::Tar(Some(Codec::Gzip)), &[("noise", &noise)]);
    let mut bytes = fs::read(&path).unwrap();
    let middle = bytes.len() / 2;
    // Only the checksum at the very end of the stream can tell.
    bytes[middle] ^= 0xff;
    fs::write(&path, bytes).unwrap();
    let out = tmp.path().join("out");

    let result = run(
        &path,
        &out,
        &Selection::All,
        &Control::default(),
        &mut never,
    );

    assert!(matches!(result, Err(Error::Damaged(_))), "{result:?}");
    assert!(!out.exists());
}

#[test]
fn nfr5_an_existing_git_folder_is_left_alone() {
    use bale_core::formats::{Format, WriteOptions, create};
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.zip");
    let mut writer = create(&path, Format::Zip, &WriteOptions::default()).unwrap();
    for name in [".git/hooks/pre-commit", "a.txt"] {
        writer
            .add(&bale_core::formats::Entry::file(name, 1), &mut &b"x"[..])
            .unwrap();
    }
    writer.finish().unwrap();
    let target = tmp.path().join("repo");
    std::fs::create_dir_all(target.join(".git")).unwrap();

    let report = bale_core::extract::extract(
        bale_core::formats::open(&path, None).unwrap().as_mut(),
        1,
        &target,
        &bale_core::extract::Selection::All,
        &bale_core::safety::Limits::default(),
        &mut |_| unreachable!("nothing to ask about"),
        &bale_core::control::Control::default(),
    )
    .unwrap();

    assert_eq!(report.written, 1);
    assert_eq!(report.skipped.len(), 1);
    assert!(target.join("a.txt").exists() && !target.join(".git/hooks").exists());
}
