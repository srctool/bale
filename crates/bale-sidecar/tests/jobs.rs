// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)]

//! Jobs as Croft and a view see them: events, questions, cancel (FR-14).

mod common;

use std::time::{Duration, Instant};

use bale_core::formats::Format;
use common::{Host, archive, uri};
use serde_json::{Value, json};

async fn open(host: &mut Host, name: &str) -> Value {
    host.call("bale.open", json!({"path": uri(name)}))
        .await
        .unwrap()["archiveId"]
        .clone()
}

#[tokio::test]
async fn fr14_extract_reports_to_croft_and_the_view() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, None);
    let mut host = Host::in_folder(tmp.path());
    let id = open(&mut host, "a.zip").await;

    let job = host
        .call(
            "bale.extract",
            json!({"archiveId": id, "target": uri("out")}),
        )
        .await
        .unwrap()["jobId"]
        .clone();
    let done = host.event("done").await;

    assert_eq!(done["jobId"], job);
    assert_eq!(done["ok"], true, "{done}");
    assert_eq!(
        std::fs::read(tmp.path().join("out/a.txt")).unwrap(),
        b"hello"
    );
    assert_eq!(host.seen("jobs.start").len(), 1);
    assert_eq!(host.seen("jobs.finish").len(), 1);
}

#[tokio::test]
async fn fr14_overwrite_is_asked_and_answered() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, None);
    std::fs::create_dir(tmp.path().join("out")).unwrap();
    std::fs::write(tmp.path().join("out/a.txt"), b"mine").unwrap();
    let mut host = Host::in_folder(tmp.path());
    let id = open(&mut host, "a.zip").await;

    host.call(
        "bale.extract",
        json!({"archiveId": id, "target": uri("out")}),
    )
    .await
    .unwrap();
    let question = host.event("question").await;
    assert_eq!(question["kind"], "overwrite");
    assert_eq!(question["detail"]["path"], "a.txt");
    host.call(
        "bale.job.answer",
        json!({"jobId": question["jobId"], "questionId": question["questionId"],
               "answer": "keepBoth", "applyToAll": false}),
    )
    .await
    .unwrap();
    let done = host.event("done").await;

    assert_eq!(done["ok"], true, "{done}");
    assert_eq!(
        std::fs::read(tmp.path().join("out/a.txt")).unwrap(),
        b"mine"
    );
    assert!(tmp.path().join("out/a (2).txt").exists());
}

#[tokio::test]
async fn fr14_cancel_while_asking_changes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, None);
    std::fs::create_dir(tmp.path().join("out")).unwrap();
    std::fs::write(tmp.path().join("out/a.txt"), b"mine").unwrap();
    let mut host = Host::in_folder(tmp.path());
    let id = open(&mut host, "a.zip").await;

    host.call(
        "bale.extract",
        json!({"archiveId": id, "target": uri("out")}),
    )
    .await
    .unwrap();
    let question = host.event("question").await;
    // Croft's status bar names the job by its own token.
    host.notify("jobs.cancel", json!({"token": "t1"})).await;
    let done = host.event("done").await;

    assert_eq!(done["jobId"], question["jobId"]);
    assert_eq!(done["ok"], false);
    assert_eq!(done["error"]["data"]["code"], "bale-cancelled");
    let left: Vec<_> = std::fs::read_dir(tmp.path().join("out"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["a.txt"]);
    assert_eq!(
        std::fs::read(tmp.path().join("out/a.txt")).unwrap(),
        b"mine"
    );
}

/// A file large enough that compressing it with xz takes seconds.
fn big(dir: &std::path::Path) {
    let mut x = 0x2545_f491_u32;
    let noise: Vec<u8> = (0..48 << 20)
        .map(|_| {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x as u8
        })
        .collect();
    std::fs::write(dir.join("noise.bin"), noise).unwrap();
}

async fn compress_big(host: &mut Host) -> Value {
    host.call(
        "bale.compress",
        json!({"items": [uri("noise.bin")], "format": "tar.xz", "output": uri("noise.tar.xz")}),
    )
    .await
    .unwrap()
}

#[tokio::test]
async fn fr14_cancel_within_500ms() {
    let tmp = tempfile::tempdir().unwrap();
    big(tmp.path());
    let mut host = Host::in_folder(tmp.path());
    let started = compress_big(&mut host).await;
    assert_eq!(started["estimate"]["files"], 1);
    host.event("progress").await;

    let asked = Instant::now();
    host.call("bale.job.cancel", json!({"jobId": started["jobId"]}))
        .await
        .unwrap();
    let done = host.event("done").await;

    assert_eq!(done["error"]["data"]["code"], "bale-cancelled", "{done}");
    assert!(
        asked.elapsed() < Duration::from_millis(500),
        "{:?}",
        asked.elapsed()
    );
    let left: Vec<_> = std::fs::read_dir(tmp.path())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(left, ["noise.bin"]);
}

#[tokio::test]
async fn fr14_project_switch_stops_the_job() {
    let tmp = tempfile::tempdir().unwrap();
    big(tmp.path());
    let mut host = Host::in_folder(tmp.path());
    compress_big(&mut host).await;
    host.event("progress").await;

    host.notify(
        "events.event",
        json!({"topic": "project.activated", "payload": {"id": "other", "name": "Other"}}),
    )
    .await;
    let done = host.event("done").await;

    assert_eq!(done["error"]["data"]["code"], "bale-cancelled", "{done}");
    assert!(!tmp.path().join("noise.tar.xz").exists());
}

#[tokio::test]
async fn fr14_test_names_the_damaged_entry() {
    let tmp = tempfile::tempdir().unwrap();
    let file = archive(tmp.path(), "a.zip", Format::Zip, None);
    let mut bytes = std::fs::read(&file).unwrap();
    // The first byte of a.txt's data: after the 30-byte local header and the 5-byte name.
    let at = bytes.windows(5).position(|w| w == b"a.txt").unwrap() + 5;
    bytes[at] ^= 0xff;
    std::fs::write(&file, bytes).unwrap();
    let mut host = Host::in_folder(tmp.path());
    let id = open(&mut host, "a.zip").await;

    host.call("bale.test", json!({"archiveId": id}))
        .await
        .unwrap();
    let done = host.event("done").await;

    assert_eq!(done["ok"], false);
    assert_eq!(done["skipped"][0]["path"], "a.txt", "{done}");
}

#[tokio::test]
async fn nfr5_output_in_a_git_folder_is_refused() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, None);
    let mut host = Host::in_folder(tmp.path());
    let id = open(&mut host, "a.zip").await;

    let error = host
        .call(
            "bale.extract",
            json!({"archiveId": id, "target": uri(".git/hooks")}),
        )
        .await
        .unwrap_err();

    assert_eq!(error["code"], -32000, "{error}");
}
