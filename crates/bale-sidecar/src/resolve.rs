// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::json;
use srctool_sprout::{Context, RpcError};

#[derive(Deserialize)]
struct LocalPath {
    path: PathBuf,
}

/// The file behind a project URI. Croft decides what is inside the project (NFR-5), so a
/// refusal is passed on as it is and Bale never builds a path from a URI itself.
pub async fn resolve(ctx: &Context, uri: &str) -> Result<PathBuf, RpcError> {
    let local: LocalPath = ctx
        .client
        .call("fs.localPath", &json!({ "uri": uri }))
        .await?;
    Ok(local.path)
}
