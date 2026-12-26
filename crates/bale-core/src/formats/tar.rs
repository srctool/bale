// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use super::codec::Encoder;
use super::{Codec, Entry, EntryKind, Format, Reader, Visit, Writer};
use crate::{Error, Result};

pub(super) fn looks_like(head: &[u8], path: &Path) -> bool {
    if head.len() < 512 {
        return false;
    }
    // An empty TAR is only zeros, and so is the start of many a disk image: the name decides.
    &head[257..262] == b"ustar" || (head[..512].iter().all(|&b| b == 0) && named_tar(path))
}

fn named_tar(path: &Path) -> bool {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    name.contains(".tar")
        || [".tgz", ".tbz2", ".txz", ".tzst"]
            .iter()
            .any(|e| name.ends_with(e))
}

pub(super) struct TarSource {
    path: PathBuf,
    codec: Option<Codec>,
}

impl TarSource {
    pub(super) fn new(path: &Path, codec: Option<Codec>) -> Self {
        Self {
            path: path.to_path_buf(),
            codec,
        }
    }

    fn walk(&self, f: &mut Visit<'_>) -> Result<()> {
        let file = File::open(&self.path)?;
        let stream: Box<dyn Read> = match self.codec {
            Some(codec) => codec.decoder(file)?,
            None => Box::new(file),
        };
        let mut archive = tar::Archive::new(stream);
        for item in archive.entries()? {
            let mut item = item?;
            let header = item.header();
            let kind = match header.entry_type() {
                t if t.is_file() || t.is_contiguous() || t.is_gnu_sparse() => EntryKind::File,
                t if t.is_dir() => EntryKind::Dir,
                t if t.is_symlink() => EntryKind::Symlink,
                _ => EntryKind::Other,
            };
            let mode = header.mode().ok();
            let modified = header
                .mtime()
                .ok()
                .map(|s| UNIX_EPOCH + Duration::from_secs(s));
            let path = String::from_utf8_lossy(&item.path_bytes()).into_owned();
            let mut entry = Entry::new(&path, kind, Some(item.size()));
            entry.mode = mode;
            entry.modified = modified;
            entry.link_target = item
                .link_name_bytes()
                .map(|b| String::from_utf8_lossy(&b).into_owned());
            f(&entry, &mut item)?;
        }
        // TAR stops at its end marker; the codec's checksum comes after it.
        io::copy(&mut archive.into_inner(), &mut io::sink())?;
        Ok(())
    }
}

impl Reader for TarSource {
    fn format(&self) -> Format {
        Format::Tar(self.codec)
    }

    fn entries(&mut self) -> Result<Vec<Entry>> {
        let mut all = Vec::new();
        self.walk(&mut |entry, _| {
            all.push(entry.clone());
            Ok(())
        })?;
        Ok(all)
    }

    fn visit(&mut self, f: &mut Visit<'_>) -> Result<()> {
        self.walk(f)
    }
}

pub(super) struct TarSink {
    builder: tar::Builder<Encoder>,
}

impl TarSink {
    pub(super) fn create(path: &Path, codec: Option<Codec>, level: Option<u32>) -> Result<Self> {
        let encoder = Encoder::new(File::create(path)?, codec, level)?;
        Ok(Self {
            builder: tar::Builder::new(encoder),
        })
    }
}

impl Writer for TarSink {
    fn add(&mut self, entry: &Entry, data: &mut dyn Read) -> Result<()> {
        let mut header = tar::Header::new_gnu();
        let seconds = entry
            .modified
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        header.set_mtime(seconds.map_or(0, |d| d.as_secs()));
        header.set_mode(entry.mode.unwrap_or(if entry.kind == EntryKind::Dir {
            0o755
        } else {
            0o644
        }));
        match entry.kind {
            EntryKind::File => {
                let size = entry
                    .size
                    .ok_or_else(|| Error::Unsupported("TAR needs the size first".into()))?;
                header.set_entry_type(tar::EntryType::Regular);
                header.set_size(size);
                let mut counted = Counted {
                    inner: data.take(size),
                    read: 0,
                };
                self.builder
                    .append_data(&mut header, &entry.path, &mut counted)?;
                // A file that shrank while being read would leave a corrupt archive.
                if counted.read != size {
                    return Err(Error::Damaged(format!(
                        "{} changed while being read",
                        entry.path
                    )));
                }
            }
            EntryKind::Dir => {
                header.set_entry_type(tar::EntryType::Directory);
                header.set_size(0);
                self.builder
                    .append_data(&mut header, &entry.path, io::empty())?;
            }
            EntryKind::Symlink => {
                header.set_entry_type(tar::EntryType::Symlink);
                header.set_size(0);
                let target = entry.link_target.as_deref().unwrap_or_default();
                self.builder.append_link(&mut header, &entry.path, target)?;
            }
            EntryKind::Other => return Err(Error::Unsupported("entry kind".into())),
        }
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<()> {
        self.builder.into_inner()?.finish()
    }
}

struct Counted<R> {
    inner: R,
    read: u64,
}

impl<R: Read> Read for Counted<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read += n as u64;
        Ok(n)
    }
}
