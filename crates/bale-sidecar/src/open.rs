// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use bale_core::formats::{self, Codec, EntryKind, Format};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use srctool_sprout::{Context, ErrorCode, RpcError};

use crate::list::Tree;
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
    listing: Cache,
}

/// The folder tree of an archive as it was when the file looked like `Stamp`.
type Cache = Arc<Mutex<Option<(Stamp, Arc<Tree>)>>>;

#[derive(Clone, Copy, PartialEq)]
struct Stamp(u64, Option<SystemTime>);

fn stamp(path: &Path) -> std::io::Result<Stamp> {
    let meta = std::fs::metadata(path)?;
    Ok(Stamp(meta.len(), meta.modified().ok()))
}

/// The archive's folders, read again if the file changed since it was last read.
pub async fn read_entries(archives: &Archives, id: &str) -> Result<Arc<Tree>, RpcError> {
    let opened = archives.get(id)?;
    tokio::task::spawn_blocking(move || {
        let mut cache = opened
            .listing
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let now = stamp(&opened.path)?;
        if let Some((then, tree)) = cache.as_ref()
            && *then == now
        {
            return Ok(Arc::clone(tree));
        }
        let mut reader = formats::open(&opened.path, opened.password.as_deref())?;
        let tree = Arc::new(Tree::new(&reader.entries()?));
        *cache = Some((now, Arc::clone(&tree)));
        Ok(tree)
    })
    .await
    .map_err(|_| RpcError::new(ErrorCode::InternalError))?
    .map_err(|e: bale_core::Error| rpc_error(&e))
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
    let (mut summary, tree) = tokio::task::spawn_blocking(move || summarise(&read, password))
        .await
        .map_err(|_| RpcError::new(ErrorCode::InternalError))?
        .map_err(|e| rpc_error(&e))?;
    summary.archive_id = archives.keep(Opened {
        path,
        uri: params.path,
        password: params.password,
        listing: Arc::new(Mutex::new(Some(tree))),
    });
    Ok(summary)
}

type Summarised = (Summary, (Stamp, Arc<Tree>));

fn summarise(path: &Path, password: Option<String>) -> bale_core::Result<Summarised> {
    // Before reading, so a file changed meanwhile is read again.
    let seen = stamp(path)?;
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
    let tree = Arc::new(Tree::new(&entries));
    let summary = Summary {
        archive_id: String::new(),
        format: name(reader.format()),
        parts: u32::try_from(volumes.len().max(1)).unwrap_or(u32::MAX),
        encrypted: password.is_some() || entries.iter().any(|e| e.encrypted),
        total_size,
        packed_size,
        entries: entries.len(),
        comment: None,
    };
    Ok((summary, (seen, tree)))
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
