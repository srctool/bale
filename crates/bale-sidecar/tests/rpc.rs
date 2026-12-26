// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)]

//! The sidecar as Croft drives it: framed JSON-RPC, with this test playing the host.

#[path = "../../bale-core/tests/common/rar5.rs"]
mod rar5;

mod common;

use bale_core::formats::Format;
use common::{Host, URI, archive};
use serde_json::json;

#[tokio::test]
async fn fr1_open_reports_format_and_totals() {
    let tmp = tempfile::tempdir().unwrap();
    let mut host = Host::start();
    let file = archive(tmp.path(), "a.zip", Format::Zip, None);
    let size = std::fs::metadata(&file).unwrap().len();
    host.path = Some(file);

    let got = host.call("bale.open", json!({"path": URI})).await.unwrap();

    let id = got["archiveId"].as_str().unwrap().to_string();
    assert!(id.starts_with('a') && id.ends_with("-1"), "{id}");
    assert_eq!(
        got,
        json!({"archiveId": id, "format": "zip", "parts": 1, "encrypted": false,
               "totalSize": 11, "packedSize": size, "entries": 2, "comment": null,
               "unlocked": false, "remembered": false})
    );
}

#[tokio::test]
async fn nfr5_uri_outside_project_is_refused() {
    let mut host = Host::start();

    let error = host
        .call("bale.open", json!({"path": "croft://local/other/a.zip"}))
        .await
        .unwrap_err();

    assert_eq!(error["code"], -32000);
}

#[tokio::test]
async fn fr8_locked_archive_asks_for_its_password() {
    let tmp = tempfile::tempdir().unwrap();
    let mut host = Host::start();
    host.path = Some(archive(tmp.path(), "a.7z", Format::SevenZ, Some("pw-test")));

    let error = host
        .call("bale.open", json!({"path": URI}))
        .await
        .unwrap_err();
    assert_eq!(error["code"], -32012);
    assert_eq!(error["data"]["code"], "bale-open-password-wrong");

    let got = host
        .call("bale.open", json!({"path": URI, "password": "pw-test"}))
        .await
        .unwrap();
    assert_eq!(got["format"], "7z");
    assert_eq!(got["encrypted"], true);
}

#[tokio::test]
async fn fr1_unknown_file_is_unsupported() {
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("a.zip");
    std::fs::write(&file, b"not an archive").unwrap();
    let mut host = Host::start();
    host.path = Some(file);

    let error = host
        .call("bale.open", json!({"path": URI}))
        .await
        .unwrap_err();

    assert_eq!(error["code"], -32015);
}

#[tokio::test]
async fn fr1_close_forgets_the_archive() {
    let tmp = tempfile::tempdir().unwrap();
    let mut host = Host::start();
    host.path = Some(archive(tmp.path(), "a.zip", Format::Zip, None));
    let id = host.call("bale.open", json!({"path": URI})).await.unwrap()["archiveId"].clone();

    host.call("bale.close", json!({"archiveId": id}))
        .await
        .unwrap();
    let error = host
        .call("bale.close", json!({"archiveId": id}))
        .await
        .unwrap_err();

    assert_eq!(error["code"], -32002);
}

#[tokio::test]
async fn fr1_a_rar_set_reports_its_parts_and_names_a_missing_one() {
    let tmp = tempfile::tempdir().unwrap();
    let whole = b"halohalo";
    let mut size = 0;
    for n in 0..2 {
        let half = rar5::Item {
            data: &whole[n * 4..n * 4 + 4],
            split_before: n == 1,
            split_after: n == 0,
            ..rar5::Item::file("a.txt", whole)
        };
        let volume = rar5::archive(&[half], Some(n as u64), n == 0);
        size += volume.len();
        std::fs::write(tmp.path().join(format!("a.part{}.rar", n + 1)), volume).unwrap();
    }
    let mut host = Host::start();
    host.path = Some(tmp.path().join("a.part2.rar"));

    let got = host.call("bale.open", json!({"path": URI})).await.unwrap();
    assert_eq!(got["format"], "rar");
    assert_eq!(got["parts"], 2);
    assert_eq!(got["packedSize"], size);
    assert_eq!(got["entries"], 1);

    std::fs::remove_file(tmp.path().join("a.part1.rar")).unwrap();
    let error = host
        .call("bale.open", json!({"path": URI}))
        .await
        .unwrap_err();
    assert_eq!(error["code"], -32013);
    assert_eq!(error["data"]["code"], "bale-open-volume-missing");
}

#[tokio::test]
async fn fr2_list_reads_again_when_the_file_changes() {
    let tmp = tempfile::tempdir().unwrap();
    let mut host = Host::start();
    host.path = Some(archive(tmp.path(), "a.zip", Format::Zip, None));
    let id = host.call("bale.open", json!({"path": URI})).await.unwrap()["archiveId"].clone();

    let first = host
        .call(
            "bale.list",
            json!({"archiveId": id, "sort": "-name", "count": 1}),
        )
        .await
        .unwrap();
    assert_eq!(first["total"], 2);
    assert_eq!(first["entries"][0]["path"], "b.txt");
    assert_eq!(first["entries"][0]["size"], 6);
    assert_eq!(first["entries"][0]["isDir"], false);

    std::fs::write(
        tmp.path().join("a.zip"),
        b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0",
    )
    .unwrap();
    let second = host
        .call("bale.list", json!({"archiveId": id}))
        .await
        .unwrap();
    assert_eq!(second["total"], 0);
}
