// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use bale_core::formats::{self, Codec, EntryKind, Format};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use srctool_sprout::{Context, ErrorCode, RpcError};

use crate::resolve::resolve;
use crate::rpc_error::rpc_error;

/// The archives open in views, by the id the view holds.
#[derive(Default)]
pub struct Archives(Mutex<Open>);

#[derive(Default)]
struct Open {
    last: u64,
    archives: HashMap<String, Opened>,
}

/// An archive a view has open. No `Debug`: it may hold a password (NFR-5).
#[derive(Clone)]
pub struct Opened {
    pub path: PathBuf,
    pub uri: String,
    pub password: Option<String>,
}

impl Archives {
    fn lock(&self) -> MutexGuard<'_, Open> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn keep(&self, opened: Opened) -> String {
        let mut open = self.lock();
        open.last += 1;
        let id = format!("a{}", open.last);
        open.archives.insert(id.clone(), opened);
        id
    }

    pub fn get(&self, id: &str) -> Result<Opened, RpcError> {
        self.lock()
            .archives
            .get(id)
            .cloned()
            .ok_or_else(|| RpcError::new(ErrorCode::NotFound))
    }
}

#[derive(Deserialize)]
pub struct OpenParams {
    path: String,
    password: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    archive_id: String,
    format: &'static str,
    parts: u32,
    encrypted: bool,
    total_size: Option<u64>,
    packed_size: u64,
    entries: usize,
    comment: Option<String>,
}

pub async fn open(
    ctx: Context,
    params: OpenParams,
    archives: Arc<Archives>,
) -> Result<Summary, RpcError> {
    let path = resolve(&ctx, &params.path).await?;
    let read = path.clone();
    // Reading an archive blocks, and a compressed TAR is read to its end to be listed.
    let password = params.password.clone();
    let mut summary = tokio::task::spawn_blocking(move || summarise(&read, password))
        .await
        .map_err(|_| RpcError::new(ErrorCode::InternalError))?
        .map_err(|e| rpc_error(&e))?;
    summary.archive_id = archives.keep(Opened {
        path,
        uri: params.path,
        password: params.password,
    });
    Ok(summary)
}

fn summarise(path: &Path, password: Option<String>) -> bale_core::Result<Summary> {
    let mut reader = formats::open(path, password.as_deref())?;
    let entries = reader.entries()?;
    // Single compressed files do not say how large they unpack to.
    let total_size = entries
        .iter()
        .filter(|e| e.kind == EntryKind::File)
        .try_fold(0_u64, |sum, e| e.size.map(|size| sum.saturating_add(size)));
    // A split set is every part of it, and its size is theirs together.
    let volumes = reader.volumes();
    let packed_size = if volumes.is_empty() {
        std::fs::metadata(path)?.len()
    } else {
        volumes.iter().try_fold(0, |sum, part| {
            std::fs::metadata(part).map(|m| sum + m.len())
        })?
    };
    Ok(Summary {
        archive_id: String::new(),
        format: name(reader.format()),
        parts: u32::try_from(volumes.len().max(1)).unwrap_or(u32::MAX),
        encrypted: password.is_some() || entries.iter().any(|e| e.encrypted),
        total_size,
        packed_size,
        entries: entries.len(),
        comment: None,
    })
}

fn name(format: Format) -> &'static str {
    let codec = |c| match c {
        Codec::Gzip => "gz",
        Codec::Bzip2 => "bz2",
        Codec::Xz => "xz",
        Codec::Zstd => "zst",
    };
    match format {
        Format::Zip => "zip",
        Format::SevenZ => "7z",
        Format::Rar => "rar",
        Format::Tar(None) => "tar",
        Format::Tar(Some(Codec::Gzip)) => "tar.gz",
        Format::Tar(Some(Codec::Bzip2)) => "tar.bz2",
        Format::Tar(Some(Codec::Xz)) => "tar.xz",
        Format::Tar(Some(Codec::Zstd)) => "tar.zst",
        Format::Single(c) => codec(c),
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloseParams {
    archive_id: String,
}

pub async fn close(params: CloseParams, archives: Arc<Archives>) -> Result<Value, RpcError> {
    match archives.lock().archives.remove(&params.archive_id) {
        Some(_) => Ok(Value::Null),
        None => Err(RpcError::new(ErrorCode::NotFound)),
    }
}
