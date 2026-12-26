// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)]

//! One entry unpacked to a temporary file, so another sprout can open it (FR-4).

mod common;

use std::path::Path;

use bale_core::formats::{Entry, Format, WriteOptions, create};
use common::{Host, uri};
use serde_json::{Value, json};

fn zip(dir: &Path, names: &[&str]) {
    let mut writer = create(&dir.join("a.zip"), Format::Zip, &WriteOptions::default()).unwrap();
    for name in names {
        writer
            .add(&Entry::file(name, 5), &mut "hello".as_bytes())
            .unwrap();
    }
    writer.finish().unwrap();
}

async fn open(host: &mut Host) -> Value {
    host.call("bale.open", json!({"path": uri("a.zip")}))
        .await
        .unwrap()["archiveId"]
        .clone()
}

#[tokio::test]
async fn fr4_temp_is_cleared_on_start_and_close() {
    let tmp = tempfile::tempdir().unwrap();
    zip(tmp.path(), &["docs/b.txt", "c.txt"]);
    let temp = tmp.path().join(".bale-temp");
    std::fs::create_dir_all(temp.join("old")).unwrap();
    std::fs::write(temp.join("old/left.txt"), "from last time").unwrap();
    let mut host = Host::in_folder(tmp.path());
    let id = open(&mut host).await;

    let got = host
        .call(
            "bale.entry.openTemp",
            json!({"archiveId": id, "path": "docs/b.txt"}),
        )
        .await
        .unwrap();

    let folder = temp.join(id.as_str().unwrap());
    let name = id.as_str().unwrap();
    assert_eq!(
        got["tempPath"],
        uri(&format!(".bale-temp/{name}/docs/b.txt"))
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("docs/b.txt")).unwrap(),
        "hello"
    );
    assert!(!folder.join("c.txt").exists());
    assert!(!temp.join("old").exists());
    assert_eq!(
        std::fs::read_to_string(temp.join(".gitignore")).unwrap(),
        "*\n"
    );

    host.call("bale.close", json!({"archiveId": id}))
        .await
        .unwrap();
    assert!(!folder.exists());
}

#[tokio::test]
async fn fr4_entry_name_cannot_escape_temp() {
    let outer = tempfile::tempdir().unwrap();
    let project = outer.path().join("project");
    std::fs::create_dir(&project).unwrap();
    zip(&project, &["../../../evil.txt"]);
    let mut host = Host::in_folder(&project);
    let id = open(&mut host).await;

    let refused = host
        .call(
            "bale.entry.openTemp",
            json!({"archiveId": id, "path": "../../../evil.txt"}),
        )
        .await;

    assert!(refused.is_err(), "{refused:?}");
    assert!(!outer.path().join("evil.txt").exists());
    assert!(!project.join("evil.txt").exists());
    assert!(!project.join(".bale-temp/evil.txt").exists());
}

#[cfg(unix)]
#[tokio::test]
async fn fr4_a_temp_folder_that_is_a_link_is_not_used() {
    let outer = tempfile::tempdir().unwrap();
    let project = outer.path().join("project");
    let elsewhere = outer.path().join("elsewhere");
    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&elsewhere).unwrap();
    std::fs::write(elsewhere.join("mine.txt"), "keep").unwrap();
    std::os::unix::fs::symlink(&elsewhere, project.join(".bale-temp")).unwrap();
    zip(&project, &["c.txt"]);
    let mut host = Host::in_folder(&project);
    let id = open(&mut host).await;

    let refused = host
        .call(
            "bale.entry.openTemp",
            json!({"archiveId": id, "path": "c.txt"}),
        )
        .await;

    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 1);
}
