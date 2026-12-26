// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)]

//! Passwords: asked once, kept in Croft's secrets store when wanted (FR-8, NFR-5).

mod common;

use std::path::{Path, PathBuf};

use bale_core::formats::Format;
use common::{Host, archive, uri};
use serde_json::{Value, json};

const SECRET: &str = "correct horse battery";

async fn open(host: &mut Host, name: &str, more: Value) -> Result<Value, Value> {
    let mut params = json!({"path": uri(name)});
    for (key, value) in more.as_object().unwrap() {
        params[key] = value.clone();
    }
    host.call("bale.open", params).await
}

/// Runs a test job to its end. A question is answered with "give up", so that a test which
/// expects none fails instead of hanging.
async fn test_job(host: &mut Host, summary: &Value) -> Value {
    host.call("bale.test", json!({"archiveId": summary["archiveId"]}))
        .await
        .unwrap();
    loop {
        match host.job_event().await {
            (name, payload) if name == "done" => return payload,
            (name, question) if name == "question" => {
                host.call(
                    "bale.job.answer",
                    json!({"jobId": question["jobId"],
                           "questionId": question["questionId"], "answer": ""}),
                )
                .await
                .unwrap();
            }
            _ => {}
        }
    }
}

fn rar(dir: &Path, name: &str) -> PathBuf {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/fixtures/rar")
        .join(name);
    let to = dir.join(name);
    std::fs::copy(from, &to).unwrap();
    to
}

#[tokio::test]
async fn fr8_remembered_password_opens_without_asking() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some(SECRET));
    archive(tmp.path(), "a.7z", Format::SevenZ, Some(SECRET));
    rar(tmp.path(), "encrypted-files.rar");
    rar(tmp.path(), "encrypted-names.rar");
    let mut host = Host::in_folder(tmp.path());
    for (name, password) in [
        ("a.zip", SECRET),
        ("a.7z", SECRET),
        ("encrypted-files.rar", "unrar"),
        ("encrypted-names.rar", "password"),
    ] {
        let first = open(
            &mut host,
            name,
            json!({"password": password, "remember": true}),
        )
        .await
        .unwrap();
        assert_eq!(first["unlocked"], true, "{name}");
        assert_eq!(first["remembered"], true, "{name}");

        let again = open(&mut host, name, json!({})).await.unwrap();
        assert_eq!(again["unlocked"], true, "{name}");
        assert_eq!(test_job(&mut host, &again).await["ok"], true, "{name}");
    }
}

#[tokio::test]
async fn fr8_a_password_is_kept_only_when_wanted() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some(SECRET));
    let mut host = Host::in_folder(tmp.path());
    let first = open(
        &mut host,
        "a.zip",
        json!({"password": SECRET, "remember": false}),
    )
    .await
    .unwrap();
    assert_eq!(first["unlocked"], true);
    assert_eq!(first["remembered"], false);
    let again = open(&mut host, "a.zip", json!({})).await.unwrap();
    assert_eq!(again["encrypted"], true);
    assert_eq!(again["unlocked"], false);
}

#[tokio::test]
async fn fr8_a_wrong_password_is_refused_and_not_kept() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some(SECRET));
    archive(tmp.path(), "a.7z", Format::SevenZ, Some(SECRET));
    rar(tmp.path(), "encrypted-files.rar");
    let mut host = Host::in_folder(tmp.path());
    for name in ["a.zip", "a.7z", "encrypted-files.rar"] {
        let error = open(&mut host, name, json!({"password": "wrong"}))
            .await
            .unwrap_err();
        assert_eq!(error["code"], -32012, "{name}");
    }
    assert!(host.seen("secrets.set").is_empty());
}

#[tokio::test]
async fn fr8_wrong_kept_password_is_forgotten() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some(SECRET));
    let mut host = Host::in_folder(tmp.path());
    open(
        &mut host,
        "a.zip",
        json!({"password": SECRET, "remember": true}),
    )
    .await
    .unwrap();
    // The file is replaced by one locked with another password.
    std::fs::remove_file(tmp.path().join("a.zip")).unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some("another"));

    let again = open(&mut host, "a.zip", json!({})).await.unwrap();

    assert_eq!(again["unlocked"], false);
    assert_eq!(again["remembered"], false);
    assert!(!host.secrets["archive-passwords"].contains(SECRET));
}

#[tokio::test]
async fn fr8_forget_password_removes_it() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some(SECRET));
    let mut host = Host::in_folder(tmp.path());
    open(
        &mut host,
        "a.zip",
        json!({"password": SECRET, "remember": true}),
    )
    .await
    .unwrap();

    host.call("bale.forgetPassword", json!({"path": uri("a.zip")}))
        .await
        .unwrap();

    assert!(!host.secrets["archive-passwords"].contains(SECRET));
    let again = open(&mut host, "a.zip", json!({})).await.unwrap();
    assert_eq!(again["unlocked"], false);
}

#[tokio::test]
async fn fr8_a_password_given_to_a_job_is_asked_once_and_kept() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some(SECRET));
    let mut host = Host::in_folder(tmp.path());
    let opened = open(&mut host, "a.zip", json!({})).await.unwrap();
    let started = host
        .call("bale.test", json!({"archiveId": opened["archiveId"]}))
        .await
        .unwrap();
    let question = host.event("question").await;

    host.call(
        "bale.job.answer",
        json!({"jobId": started["jobId"], "questionId": question["questionId"],
               "answer": SECRET, "remember": true}),
    )
    .await
    .unwrap();

    assert_eq!(host.event("done").await["ok"], true);
    // The same tab does not ask again, and neither does the next one.
    assert_eq!(test_job(&mut host, &opened).await["ok"], true);
    assert_eq!(
        open(&mut host, "a.zip", json!({})).await.unwrap()["unlocked"],
        true
    );
}

#[tokio::test]
async fn nfr5_password_never_in_logs_or_files() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some(SECRET));
    std::fs::create_dir(tmp.path().join("out")).unwrap();
    let mut host = Host::in_folder(tmp.path());
    let opened = open(
        &mut host,
        "a.zip",
        json!({"password": SECRET, "remember": true}),
    )
    .await
    .unwrap();
    test_job(&mut host, &opened).await;
    host.call(
        "bale.extract",
        json!({"archiveId": opened["archiveId"], "target": uri("out")}),
    )
    .await
    .unwrap();
    assert_eq!(host.event("done").await["ok"], true);

    // Croft's secrets store is the only place it goes.
    for message in &host.sent {
        assert!(
            !message.contains(SECRET) || message.contains("\"secrets.set\""),
            "{message}"
        );
    }
    for file in ["a.zip", "out/a.txt", "out/b.txt"] {
        let bytes = std::fs::read(tmp.path().join(file)).unwrap();
        assert!(
            !bytes.windows(SECRET.len()).any(|w| w == SECRET.as_bytes()),
            "{file}"
        );
    }
}

#[tokio::test]
async fn fr8_the_newest_passwords_are_kept_within_the_limit() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, Some(SECRET));
    let mut host = Host::in_folder(tmp.path());
    let old: Vec<_> = (0..40).map(|n| (format!("{n:064}"), "old")).collect();
    host.secrets
        .insert("archive-passwords".into(), json!(old).to_string());

    open(
        &mut host,
        "a.zip",
        json!({"password": SECRET, "remember": true}),
    )
    .await
    .unwrap();

    let stored = &host.secrets["archive-passwords"];
    assert!(stored.len() <= 2048, "{}", stored.len());
    assert!(stored.contains(SECRET));
    assert!(!stored.contains(&format!("{:064}", 0)));
}
