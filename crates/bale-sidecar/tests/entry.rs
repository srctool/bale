// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)]

//! One entry, streamed for the preview without extracting anything (FR-3).

mod common;

use std::path::Path;

use bale_core::formats::{Entry, Format, WriteOptions, create};
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use common::{Host, uri};
use serde_json::{Value, json};

fn zip(dir: &Path, password: Option<&str>) {
    let options = WriteOptions {
        password: password.map(str::to_string),
        ..Default::default()
    };
    let mut writer = create(&dir.join("a.zip"), Format::Zip, &options).unwrap();
    for (name, data) in [("a.txt", "hello"), ("docs/b.txt", "world!")] {
        writer
            .add(&Entry::file(name, data.len() as u64), &mut data.as_bytes())
            .unwrap();
    }
    writer.finish().unwrap();
}

async fn stream(host: &mut Host, path: &str, more: Value) -> Result<(Value, Vec<u8>), Value> {
    let id = host
        .call("bale.open", json!({"path": uri("a.zip")}))
        .await
        .unwrap()["archiveId"]
        .clone();
    let mut params = json!({"archiveId": id, "path": path});
    for (key, value) in more.as_object().unwrap() {
        params[key] = value.clone();
    }
    let result = host.call("bale.entry.stream", params).await?;
    host.until("streams.close").await;
    let data = host
        .seen("streams.write")
        .iter()
        .flat_map(|p| BASE64.decode(p["data"].as_str().unwrap()).unwrap())
        .collect();
    Ok((result, data))
}

#[tokio::test]
async fn fr3_streams_one_entry_only() {
    let tmp = tempfile::tempdir().unwrap();
    zip(tmp.path(), None);
    let mut host = Host::in_folder(tmp.path());

    let (result, data) = stream(&mut host, "docs/b.txt", json!({})).await.unwrap();

    assert_eq!(data, b"world!");
    assert_eq!(result["size"], 6);
    assert_eq!(result["streamId"], "s1");
    // Nothing is written beside the archive.
    assert_eq!(std::fs::read_dir(tmp.path()).unwrap().count(), 1);
}

#[tokio::test]
async fn fr3_capped_preview() {
    let tmp = tempfile::tempdir().unwrap();
    zip(tmp.path(), None);
    let mut host = Host::in_folder(tmp.path());

    let (result, data) = stream(&mut host, "docs/b.txt", json!({"maxBytes": 3}))
        .await
        .unwrap();

    assert_eq!(data, b"wor");
    // The size is the entry's own, so the view can say it shows only a part.
    assert_eq!(result["size"], 6);
}

#[tokio::test]
async fn fr3_a_locked_entry_asks_for_its_password() {
    let tmp = tempfile::tempdir().unwrap();
    zip(tmp.path(), Some("pw"));
    let mut host = Host::in_folder(tmp.path());

    let error = stream(&mut host, "a.txt", json!({})).await.unwrap_err();

    assert_eq!(error["code"], -32012);
    assert!(host.seen("streams.open").is_empty());
}

#[tokio::test]
async fn fr3_a_missing_entry_is_not_found() {
    let tmp = tempfile::tempdir().unwrap();
    zip(tmp.path(), None);
    let mut host = Host::in_folder(tmp.path());

    let error = stream(&mut host, "none.txt", json!({})).await.unwrap_err();

    assert_eq!(error["code"], -32002);
}
