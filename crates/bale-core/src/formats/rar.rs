// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! RAR, read only (BA-1). The library calls live in `bale-rar`.

use std::io::{self, Read};
use std::path::{Path, PathBuf};

use bale_rar::{Error as RarError, Header, Kind};

use super::{Entry, EntryKind, Format, Reader, Visit};
use crate::{Error, Result};

/// The longest link target an old archive may keep in an entry's data.
const MAX_LINK: u64 = 4096;

impl From<RarError> for Error {
    fn from(error: RarError) -> Self {
        match error {
            RarError::Password => Self::PasswordWrong,
            RarError::VolumeMissing(name) => Self::VolumeMissing(name),
            RarError::Damaged(why) => Self::Damaged(why.into()),
            RarError::Unsupported => Self::Unsupported("a RAR feature Bale cannot read".into()),
            RarError::Open => Self::Io(io::Error::other("the archive could not be opened")),
        }
    }
}

fn entry(header: &Header) -> Entry {
    let kind = match header.kind {
        Kind::File => EntryKind::File,
        Kind::Dir => EntryKind::Dir,
        Kind::Symlink => EntryKind::Symlink,
        Kind::Other => EntryKind::Other,
    };
    let size = if kind == EntryKind::File {
        header.size
    } else {
        0
    };
    let mut entry = Entry::new(&header.name, kind, Some(size));
    entry.packed = Some(header.packed);
    entry.modified = header.modified;
    entry.mode = header.mode;
    entry.encrypted = header.encrypted;
    entry.link_target = header.target.clone();
    entry
}

pub(super) struct RarSource {
    path: PathBuf,
    password: Option<String>,
    entries: Vec<Entry>,
    /// Empty unless the archive is a set of parts.
    volumes: Vec<PathBuf>,
}

impl RarSource {
    pub(super) fn open(path: &Path, password: Option<&str>) -> Result<Self> {
        // Listing now reports a wrong password or a missing part at open, like the other formats.
        let listing = bale_rar::list(path, password)?;
        let volumes = if listing.volumes.len() > 1 {
            listing.volumes
        } else {
            Vec::new()
        };
        Ok(Self {
            path: path.to_path_buf(),
            password: password.map(String::from),
            entries: listing.headers.iter().map(entry).collect(),
            volumes,
        })
    }
}

impl Reader for RarSource {
    fn format(&self) -> Format {
        Format::Rar
    }

    fn volumes(&self) -> &[PathBuf] {
        &self.volumes
    }

    fn entries(&mut self) -> Result<Vec<Entry>> {
        Ok(self.entries.clone())
    }

    fn visit(&mut self, f: &mut Visit<'_>) -> Result<()> {
        bale_rar::visit(&self.path, self.password.as_deref(), |header, data| {
            let mut entry = entry(header);
            if entry.kind == EntryKind::Symlink && entry.link_target.is_none() {
                let mut target = String::new();
                data.take(MAX_LINK).read_to_string(&mut target)?;
                entry.link_target = Some(target);
                return f(&entry, &mut io::empty());
            }
            f(&entry, data)
        })
    }
}
