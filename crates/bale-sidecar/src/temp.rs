// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! `bale.entry.openTemp` (FR-4): one entry unpacked into `.bale-temp/` in the project, which
//! another sprout can open. It is cleared when the archive is closed and when Bale starts.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use bale_core::control::Control;
use bale_core::extract::{Answer, Reply, Selection, extract};
use bale_core::formats;
use bale_core::safety::Limits;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use srctool_sprout::{Context, ErrorCode, RpcError};

use crate::open::{Archives, Opened};
use crate::resolve::resolve_for_change;
use crate::rpc_error::rpc_error;

pub const FOLDER: &str = ".bale-temp";

/// The temporary folders already emptied since this process started.
#[derive(Default)]
pub struct Temps(Mutex<HashSet<PathBuf>>);

impl Temps {
    /// Empties `folder` the first time it is met: what is there is left from an earlier run.
    fn clear_once(&self, folder: &Path) -> Result<(), RpcError> {
        let mut cleared = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        // A link here would send what is written, and what is removed, out of the project.
        if fs::symlink_metadata(folder).is_ok_and(|m| !m.is_dir()) {
            return Err(RpcError::new(ErrorCode::PermissionDenied));
        }
        if cleared.insert(folder.to_path_buf()) && folder.exists() {
            fs::remove_dir_all(folder).map_err(|e| rpc_error(&e.into()))?;
        }
        Ok(())
    }
}

/// `croft://<device>/<project>/` of an address in that project.
fn root_of(uri: &str) -> Option<String> {
    let rest = uri.strip_prefix("croft://")?;
    let mut parts = rest.split('/');
    Some(format!("croft://{}/{}/", parts.next()?, parts.next()?))
}

/// Clears what an earlier run left in the project now in front.
pub async fn clear_active(ctx: &Context, temps: &Temps) {
    let active: Result<Value, RpcError> = ctx.client.call("projects.active", &json!({})).await;
    let Ok(active) = active else {
        return;
    };
    let params = json!({ "projectId": active["project"]["id"] });
    let roots: Result<Value, RpcError> = ctx.client.call("projects.roots", &params).await;
    let Ok(roots) = roots else {
        return;
    };
    let Some(root) = roots["roots"][0].as_str() else {
        return;
    };
    let uri = format!("{}/{FOLDER}", root.trim_end_matches('/'));
    if let Ok(folder) = resolve_for_change(ctx, &uri).await {
        // Nothing to tell anyone: opening an entry meets the same trouble and says so.
        let _ = temps.clear_once(&folder);
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenTempParams {
    archive_id: String,
    path: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TempFile {
    /// The address to hand to `openers.open`.
    temp_path: String,
}

pub async fn open_temp(
    ctx: Context,
    params: OpenTempParams,
    archives: Arc<Archives>,
    temps: Arc<Temps>,
) -> Result<TempFile, RpcError> {
    let opened = archives.get(&params.archive_id)?;
    let root = root_of(&opened.uri).ok_or_else(|| RpcError::new(ErrorCode::InvalidParams))?;
    let base_uri = format!("{root}{FOLDER}");
    let base = resolve_for_change(&ctx, &base_uri).await?;
    temps.clear_once(&base)?;
    let folder = base.join(&params.archive_id);
    opened.set_temp(folder.clone());
    let temp_path = format!("{base_uri}/{}/{}", params.archive_id, params.path);
    tokio::task::spawn_blocking(move || unpack(&opened, &params.path, &base, &folder))
        .await
        .map_err(|_| RpcError::new(ErrorCode::InternalError))??;
    Ok(TempFile { temp_path })
}

fn unpack(opened: &Opened, path: &str, base: &Path, folder: &Path) -> Result<(), RpcError> {
    let failed = |e: bale_core::Error| rpc_error(&e);
    fs::create_dir_all(base).map_err(|e| failed(e.into()))?;
    // Keeps the copies out of Git, and so out of an archive of the project.
    fs::write(base.join(".gitignore"), "*\n").map_err(|e| failed(e.into()))?;
    let packed = fs::metadata(&opened.path)
        .map_err(|e| failed(e.into()))?
        .len();
    let mut reader = formats::open(&opened.path, opened.password().as_deref()).map_err(failed)?;
    extract(
        reader.as_mut(),
        packed,
        folder,
        &Selection::Paths(vec![path.to_string()]),
        &Limits::default(),
        &mut |_| Reply {
            answer: Answer::Replace,
            apply_to_all: true,
        },
        &Control::default(),
    )
    .map_err(failed)?;
    // Only a file that really is there is opened: not a folder, a link or a skipped entry.
    match fs::symlink_metadata(folder.join(path)) {
        Ok(meta) if meta.is_file() => Ok(()),
        _ => Err(RpcError::new(ErrorCode::NotFound)),
    }
}
