// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)] // helpers outside #[test] count as library code to clippy

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use bale_core::control::Control;
use bale_core::extract::{Answer, Reply, Report, Selection, extract};
use bale_core::formats::open;
use bale_core::safety::{Limits, Refusal};

enum Expect {
    /// Extraction finishes; these entries are reported and not written.
    Skips(&'static [(&'static str, Refusal)]),
    /// Extraction fails with this code and leaves the target empty.
    Fails(&'static str),
}
use Expect::{Fails, Skips};

const EXPECTED: &[(&str, Expect)] = &[
    ("parent.zip", Skips(&[("../escaped", Refusal::Parent)])),
    ("parent.tar", Skips(&[("../escaped", Refusal::Parent)])),
    (
        "absolute.zip",
        Skips(&[("/tmp/bale-escaped", Refusal::Absolute)]),
    ),
    ("drive.zip", Skips(&[("C:\\escaped", Refusal::Drive)])),
    ("link-escape.tar", Skips(&[("out", Refusal::LinkEscape)])),
    ("link-then-file.tar", Skips(&[("d", Refusal::LinkEscape)])),
    ("link-chain.tar", Skips(&[("b", Refusal::LinkEscape)])),
    ("duplicate.tar", Skips(&[("same", Refusal::Duplicate)])),
    ("case.tar", Skips(&[("same", Refusal::Duplicate)])),
    ("bomb.zip", Fails("bale-extract-ratio-exceeded")),
    ("bomb.gz", Fails("bale-extract-ratio-exceeded")),
    ("truncated.tar", Fails("bale-format-unsupported")),
    ("wrong-crc.gz", Fails("bale-format-unsupported")),
];

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/evil")
}

/// Every path below `root`, not following links.
fn listing(root: &Path) -> BTreeSet<PathBuf> {
    let mut all = BTreeSet::new();
    let mut todo = vec![root.to_path_buf()];
    while let Some(dir) = todo.pop() {
        for item in fs::read_dir(dir).unwrap() {
            let item = item.unwrap();
            if item.file_type().unwrap().is_dir() {
                todo.push(item.path());
            }
            all.insert(item.path());
        }
    }
    all
}

/// Whether this disk takes `a` and `A` for the same file.
fn folds_case() -> bool {
    let tmp = tempfile::tempdir().unwrap();
    fs::write(tmp.path().join("a"), b"").unwrap();
    tmp.path().join("A").exists()
}

/// Extracts everything, keeping whatever is already there.
fn extract_all(
    reader: &mut dyn bale_core::formats::Reader,
    packed: u64,
    target: &Path,
    limits: &Limits,
) -> bale_core::Result<Report> {
    extract(
        reader,
        packed,
        target,
        &Selection::All,
        limits,
        &mut |_| Reply {
            answer: Answer::Skip,
            apply_to_all: true,
        },
        &Control::default(),
    )
}

fn run(name: &str, target: &Path) -> bale_core::Result<Report> {
    let path = fixtures().join(name);
    let packed = fs::metadata(&path)?.len();
    extract_all(
        open(&path, None)?.as_mut(),
        packed,
        target,
        &Limits::default(),
    )
}

#[test]
fn ac3_every_evil_fixture_writes_nothing_outside_the_target() {
    for found in fs::read_dir(fixtures()).unwrap() {
        let name = found.unwrap().file_name().into_string().unwrap();
        assert!(
            EXPECTED.iter().any(|(n, _)| *n == name),
            "{name} has no expectation"
        );
    }
    for (name, expect) in EXPECTED {
        let sandbox = tempfile::tempdir().unwrap();
        let parent = sandbox.path().join("parent");
        let target = parent.join("target");
        fs::create_dir_all(&target).unwrap();
        fs::write(parent.join("keep"), b"keep").unwrap();

        let result = run(name, &target);

        let inside: BTreeSet<_> = listing(&target);
        let outside: BTreeSet<_> = listing(sandbox.path())
            .difference(&inside)
            .cloned()
            .collect();
        assert_eq!(
            outside,
            BTreeSet::from([parent.clone(), parent.join("keep"), target.clone()]),
            "{name}: something changed outside the target"
        );
        assert_eq!(fs::read(parent.join("keep")).unwrap(), b"keep", "{name}");
        match expect {
            Skips(want) => {
                let want: &[(&str, Refusal)] = if *name == "case.tar" && !folds_case() {
                    &[]
                } else {
                    want
                };
                let report = result.unwrap_or_else(|e| panic!("{name}: {e}"));
                // Windows also reports the harmless links it cannot make.
                let got: Vec<_> = report
                    .skipped
                    .iter()
                    .filter(|(_, r)| *r != Refusal::LinkUnsupported)
                    .map(|(p, r)| (p.as_str(), *r))
                    .collect();
                assert_eq!(got, want, "{name}");
                let root = target.canonicalize().unwrap();
                for path in &inside {
                    if let Ok(real) = path.canonicalize() {
                        assert!(real.starts_with(&root), "{name}: {path:?} resolves outside");
                    }
                }
            }
            Fails(code) => {
                let error = result.expect_err(name);
                assert_eq!(error.code(), *code, "{name}: {error}");
                assert!(inside.is_empty(), "{name}: left {inside:?}");
            }
        }
    }
}

#[test]
fn fr16_duplicates_do_not_overwrite() {
    for (name, first, second) in [
        ("duplicate.tar", "same", "same"),
        ("case.tar", "Same", "same"),
    ] {
        let tmp = tempfile::tempdir().unwrap();
        run(name, tmp.path()).unwrap();
        assert_eq!(
            fs::read(tmp.path().join(first)).unwrap(),
            b"first",
            "{name}"
        );
        if first != second && !folds_case() {
            assert_eq!(
                fs::read(tmp.path().join(second)).unwrap(),
                b"second",
                "{name}"
            );
        } else {
            assert_eq!(listing(tmp.path()).len(), 1, "{name}");
        }
    }
}

#[test]
fn fr5_extracts_a_tree() {
    use bale_core::formats::{Entry, Format, WriteOptions, create};
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("a.tar");
    let mut writer = create(&path, Format::Tar(None), &WriteOptions::default()).unwrap();
    writer.add(&Entry::dir("d"), &mut [].as_slice()).unwrap();
    writer
        .add(&Entry::file("d/f", 2), &mut b"hi".as_slice())
        .unwrap();
    writer
        .add(&Entry::symlink("d/l", "f"), &mut [].as_slice())
        .unwrap();
    writer.finish().unwrap();
    let target = tmp.path().join("new");
    // Only the unix block below reads the report; Windows would flag it unused under -D warnings.
    #[cfg_attr(not(unix), allow(unused_variables))]
    let report = extract_all(
        open(&path, None).unwrap().as_mut(),
        10_000,
        &target,
        &Limits::default(),
    )
    .unwrap();
    assert_eq!(fs::read(target.join("d/f")).unwrap(), b"hi");
    #[cfg(unix)]
    {
        assert_eq!(fs::read(target.join("d/l")).unwrap(), b"hi");
        assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    }
    assert_eq!(
        listing(&target)
            .iter()
            .filter(|p| p.to_string_lossy().contains(".bale-staging"))
            .count(),
        0
    );
}
