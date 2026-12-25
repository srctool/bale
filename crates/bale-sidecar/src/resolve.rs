// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::path::PathBuf;

use serde::Deserialize;
use serde_json::json;
use srctool_sprout::{Context, ErrorCode, RpcError};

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

/// For a place that will be written. Git's and Croft's own folders stay theirs (NFR-5): Croft
/// guards them in its `fs` calls, but a path handed to a sidecar is not guarded.
pub async fn resolve_for_change(ctx: &Context, uri: &str) -> Result<PathBuf, RpcError> {
    let guarded = uri
        .split('/')
        .any(|part| part.eq_ignore_ascii_case(".git") || part.eq_ignore_ascii_case(".croft"));
    if guarded {
        return Err(RpcError::new(ErrorCode::PermissionDenied));
    }
    resolve(ctx, uri).await
}

/// The project a URI is in: `croft://<device>/<project>/<path>`.
pub fn project_of(uri: &str) -> String {
    let rest = uri.strip_prefix("croft://").unwrap_or(uri);
    rest.split('/').nth(1).unwrap_or_default().to_string()
}
