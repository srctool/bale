// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)]

//! The sidecar as Croft drives it: framed JSON-RPC, with this test playing the host.

#[path = "../../bale-core/tests/common/rar5.rs"]
mod rar5;

use std::path::{Path, PathBuf};
use std::time::Duration;

use bale_core::formats::{Entry, Format, WriteOptions, create};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

struct Host {
    pipe: DuplexStream,
    next: u64,
    /// What `fs.localPath` answers: a file, or a refusal.
    path: Option<PathBuf>,
}

impl Host {
    fn start() -> Self {
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let (read, write) = tokio::io::split(theirs);
        tokio::spawn(bale_sidecar::sprout().serve(read, write));
        Self {
            pipe: ours,
            next: 0,
            path: None,
        }
    }

    async fn send(&mut self, message: &Value) {
        let body = message.to_string();
        let framed = format!("Content-Length: {}\r\n\r\n{body}", body.len());
        self.pipe.write_all(framed.as_bytes()).await.unwrap();
    }

    async fn receive(&mut self) -> Value {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(self.pipe.read_u8().await.unwrap());
        }
        let head = String::from_utf8(head).unwrap();
        let length = head
            .lines()
            .find_map(|l| l.strip_prefix("Content-Length: "))
            .unwrap();
        let mut body = vec![0; length.trim().parse().unwrap()];
        self.pipe.read_exact(&mut body).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    /// The result, or the error object.
    async fn call(&mut self, method: &str, params: Value) -> Result<Value, Value> {
        self.next += 1;
        let id = self.next;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        tokio::time::timeout(Duration::from_secs(30), self.answer(id))
            .await
            .unwrap()
    }

    async fn answer(&mut self, id: u64) -> Result<Value, Value> {
        loop {
            let message = self.receive().await;
            if message["method"] == "fs.localPath" {
                let id = message["id"].clone();
                let reply = match &self.path {
                    Some(p) => json!({"jsonrpc": "2.0", "id": id, "result": {"path": p}}),
                    None => json!({"jsonrpc": "2.0", "id": id,
                        "error": {"code": -32000, "message": "That address is outside this project."}}),
                };
                self.send(&reply).await;
            } else if message["id"] == id {
                return match message.get("error") {
                    Some(error) => Err(error.clone()),
                    None => Ok(message["result"].clone()),
                };
            }
        }
    }
}

fn archive(dir: &Path, name: &str, format: Format, password: Option<&str>) -> PathBuf {
    let path = dir.join(name);
    let options = WriteOptions {
        password: password.map(str::to_string),
        ..Default::default()
    };
    let mut writer = create(&path, format, &options).unwrap();
    for (entry, data) in [("a.txt", "hello"), ("b.txt", "world!")] {
        writer
            .add(&Entry::file(entry, data.len() as u64), &mut data.as_bytes())
            .unwrap();
    }
    writer.finish().unwrap();
    path
}

const URI: &str = "croft://local/demo/a.zip";

#[tokio::test]
async fn fr1_open_reports_format_and_totals() {
    let tmp = tempfile::tempdir().unwrap();
    let mut host = Host::start();
    let file = archive(tmp.path(), "a.zip", Format::Zip, None);
    let size = std::fs::metadata(&file).unwrap().len();
    host.path = Some(file);

    let got = host.call("bale.open", json!({"path": URI})).await.unwrap();

    assert_eq!(
        got,
        json!({"archiveId": "a1", "format": "zip", "parts": 1, "encrypted": false,
               "totalSize": 11, "packedSize": size, "entries": 2, "comment": null})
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
