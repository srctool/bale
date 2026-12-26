// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)]

//! Croft stops an idle sidecar and starts it again later, while the views stay as they were.

mod common;

use bale_core::formats::Format;
use common::{Host, archive, uri};
use serde_json::json;

#[tokio::test]
async fn fr2_an_id_from_an_earlier_run_never_names_another_archive() {
    let tmp = tempfile::tempdir().unwrap();
    archive(tmp.path(), "a.zip", Format::Zip, None);
    archive(tmp.path(), "b.zip", Format::Zip, None);
    let mut before = Host::in_folder(tmp.path());
    let old = before
        .call("bale.open", json!({"path": uri("a.zip")}))
        .await
        .unwrap()["archiveId"]
        .clone();

    let mut after = Host::in_folder(tmp.path());
    let new = after
        .call("bale.open", json!({"path": uri("b.zip")}))
        .await
        .unwrap()["archiveId"]
        .clone();
    let gone = after
        .call(
            "bale.list",
            json!({"archiveId": old, "dir": "", "sort": "name", "filter": "", "from": 0, "count": 10}),
        )
        .await
        .unwrap_err();

    assert_ne!(old, new);
    // Said apart from a missing entry, so the view knows to open the archive again.
    assert_eq!(gone["data"]["code"], "bale-archive-gone");
}
