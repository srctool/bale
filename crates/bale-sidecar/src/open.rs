// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

use bale_core::formats::{self, Codec, EntryKind, Format};
use bale_core::test::check_password;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use srctool_sprout::{Context, ErrorCode, RpcError};

use crate::list::Tree;
use crate::passwords;
use crate::resolve::resolve;
use crate::rpc_error::rpc_error;

/// The archives open in views, by the id the view holds.
#[derive(Default)]
pub struct Archives(Mutex<Open>);

struct Open {
    /// Told apart from earlier runs, whose ids views may still hold.
    run: u128,
    last: u64,
    archives: HashMap<String, Opened>,
}

impl Default for Open {
    fn default() -> Self {
        let run = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |since| since.as_nanos());
        Self {
            run,
            last: 0,
            archives: HashMap::new(),
        }
    }
}

fn gone() -> RpcError {
    RpcError::new(ErrorCode::NotFound).with_data_code("bale-archive-gone", None)
}

/// An archive a view has open. No `Debug`: it may hold a password (NFR-5).
#[derive(Clone)]
pub struct Opened {
    pub path: PathBuf,
    pub uri: String,
    password: Arc<Mutex<Option<String>>>,
    listing: Cache,
    /// Where entries of it were unpacked to be opened, if any were.
    temp: Arc<Mutex<Option<PathBuf>>>,
}

/// The folder tree of an archive as it was when the file looked like `Stamp`.
impl Opened {
    pub fn set_temp(&self, folder: PathBuf) {
        *self.temp.lock().unwrap_or_else(PoisonError::into_inner) = Some(folder);
    }

    fn clear_temp(&self) {
        let folder = self
            .temp
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(folder) = folder {
            // Left behind, it is cleared when Bale next starts.
            let _ = std::fs::remove_dir_all(folder);
        }
    }

    pub fn password(&self) -> Option<String> {
        self.password
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Kept for as long as the archive is open, so it is asked for once (FR-8).
    pub fn set_password(&self, password: String) {
        *self.password.lock().unwrap_or_else(PoisonError::into_inner) = Some(password);
    }
}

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
        let mut reader = formats::open(&opened.path, opened.password().as_deref())?;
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
        let id = format!("a{:x}-{}", open.run, open.last);
        open.archives.insert(id.clone(), opened);
        id
    }

    pub fn get(&self, id: &str) -> Result<Opened, RpcError> {
        self.lock().archives.get(id).cloned().ok_or_else(gone)
    }
}

#[derive(Deserialize)]
pub struct OpenParams {
    path: String,
    password: Option<String>,
    /// Keep the password in Croft's secrets store, once it has proved right.
    #[serde(default)]
    remember: bool,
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
    /// Locked, and the password at hand opens it.
    unlocked: bool,
    /// A password for this archive is kept, so it can be forgotten.
    remembered: bool,
}

pub async fn open(
    ctx: Context,
    params: OpenParams,
    archives: Arc<Archives>,
) -> Result<Summary, RpcError> {
    let path = resolve(&ctx, &params.path).await?;
    let given = params.password.filter(|p| !p.is_empty());
    let kept = passwords::kept(&ctx.client, &params.path).await;
    let is_kept = kept.is_some();
    let mut password = given.clone().or(kept);
    let mut result = read(&path, password.clone()).await?;
    let mut remembered = is_kept;
    // A kept password that no longer works is dropped, and the person is asked again.
    if given.is_none() && password.is_some() && result.as_ref().is_err_and(is_locked) {
        passwords::forget(&ctx.client, &params.path).await;
        (password, remembered) = (None, false);
        result = read(&path, None).await?;
    }
    let (mut summary, tree) = result.map_err(|e| rpc_error(&e))?;
    if !summary.unlocked {
        // Nothing here is locked, so there is nothing to hold on to.
        password = None;
    } else if params.remember
        && let Some(given) = &given
    {
        remembered = passwords::keep(&ctx.client, &params.path, given).await;
    }
    summary.remembered = remembered;
    summary.archive_id = archives.keep(Opened {
        path,
        uri: params.path,
        password: Arc::new(Mutex::new(password)),
        listing: Arc::new(Mutex::new(Some(tree))),
        temp: Arc::default(),
    });
    Ok(summary)
}

/// Reading an archive blocks, and a compressed TAR is read to its end to be listed.
async fn read(
    path: &Path,
    password: Option<String>,
) -> Result<bale_core::Result<Summarised>, RpcError> {
    let path = path.to_path_buf();
    tokio::task::spawn_blocking(move || summarise(&path, password))
        .await
        .map_err(|_| RpcError::new(ErrorCode::InternalError))
}

fn is_locked(error: &bale_core::Error) -> bool {
    matches!(
        error,
        bale_core::Error::PasswordWrong | bale_core::Error::PasswordWrongFor(_)
    )
}

type Summarised = (Summary, (Stamp, Arc<Tree>));

fn summarise(path: &Path, password: Option<String>) -> bale_core::Result<Summarised> {
    // Before reading, so a file changed meanwhile is read again.
    let seen = stamp(path)?;
    let mut reader = formats::open(path, password.as_deref())?;
    let entries = reader.entries()?;
    let encrypted = entries.iter().any(|e| e.encrypted);
    let unlocked = encrypted && password.is_some();
    if unlocked {
        check_password(formats::open(path, password.as_deref())?.as_mut())?;
    }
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
        encrypted,
        total_size,
        packed_size,
        entries: entries.len(),
        comment: None,
        unlocked,
        remembered: false,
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
    let closed = archives.lock().archives.remove(&params.archive_id);
    match closed {
        Some(opened) => {
            opened.clear_temp();
            Ok(Value::Null)
        }
        None => Err(gone()),
    }
}
