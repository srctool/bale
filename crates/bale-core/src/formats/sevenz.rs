// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::io::{self, Read};
use std::path::Path;
use std::time::SystemTime;

use sevenz_rust2::encoder_options::{AesEncoderOptions, Lzma2Options};
use sevenz_rust2::{
    ArchiveEntry, ArchiveReader, ArchiveWriter, EntryDecision, Error as SevenZError, NtTime,
    Password,
};

use super::{Entry, EntryKind, Format, Reader, Visit, WriteOptions, Writer};
use crate::{Error, Result};

// p7zip's convention: a Unix mode in the high half of the Windows attributes, flagged by 0x8000.
const UNIX_FLAG: u32 = 0x8000;
const TYPE_MASK: u32 = 0o170000;
const TYPE_LINK: u32 = 0o120000;
const MAX_LINK: u64 = 4096;

fn error(e: SevenZError) -> Error {
    match e {
        SevenZError::PasswordRequired | SevenZError::MaybeBadPassword(_) => Error::PasswordWrong,
        SevenZError::Io(e, _) => Error::Io(e),
        other => Error::Damaged(other.to_string()),
    }
}

fn entry(item: &ArchiveEntry) -> Entry {
    let mode = (item.has_windows_attributes && item.windows_attributes & UNIX_FLAG != 0)
        .then_some(item.windows_attributes >> 16);
    let kind = if item.is_directory {
        EntryKind::Dir
    } else if item.is_anti_item {
        EntryKind::Other
    } else if mode.is_some_and(|m| m & TYPE_MASK == TYPE_LINK) {
        EntryKind::Symlink
    } else {
        EntryKind::File
    };
    let mut entry = Entry::new(&item.name, kind, Some(item.size));
    entry.mode = mode;
    entry.modified = item
        .has_last_modified_date
        .then(|| SystemTime::from(item.last_modified_date));
    entry
}

pub(super) struct SevenZSource {
    reader: ArchiveReader<std::fs::File>,
}

impl SevenZSource {
    pub(super) fn open(path: &Path, password: Option<&str>) -> Result<Self> {
        let password = password.map_or_else(Password::empty, Password::from);
        Ok(Self {
            reader: ArchiveReader::open(path, password).map_err(error)?,
        })
    }
}

impl Reader for SevenZSource {
    fn format(&self) -> Format {
        Format::SevenZ
    }

    fn entries(&mut self) -> Result<Vec<Entry>> {
        let archive = self.reader.archive();
        let files = archive.files.iter().enumerate();
        Ok(files
            .map(|(i, item)| {
                let mut entry = entry(item);
                entry.encrypted = archive.is_file_encrypted(i);
                entry
            })
            .collect())
    }

    fn visit(&mut self, f: &mut Visit<'_>) -> Result<()> {
        // The crate's callback can only return its own error, so ours waits here.
        let mut failed = None;
        self.reader
            .for_each_entries_with_decision(|item, data| {
                let mut entry = entry(item);
                let result = if entry.kind == EntryKind::Symlink {
                    let mut target = String::new();
                    data.take(MAX_LINK).read_to_string(&mut target)?;
                    entry.link_target = Some(target);
                    f(&entry, &mut io::empty())
                } else {
                    f(&entry, data)
                };
                Ok(match result {
                    Ok(()) => EntryDecision::Continue,
                    Err(e) => {
                        failed = Some(e);
                        EntryDecision::Stop
                    }
                })
            })
            .map_err(error)?;
        failed.map_or(Ok(()), Err)
    }
}

pub(super) struct SevenZSink {
    writer: ArchiveWriter<std::fs::File>,
}

impl SevenZSink {
    pub(super) fn create(path: &Path, options: &WriteOptions) -> Result<Self> {
        let mut writer = ArchiveWriter::create(path).map_err(error)?;
        let lzma = Lzma2Options::from_level(options.level.unwrap_or(6).min(9));
        match &options.password {
            Some(password) => writer.set_content_methods(vec![
                AesEncoderOptions::new(Password::from(password.as_str())).into(),
                lzma.into(),
            ]),
            None => writer.set_content_methods(vec![lzma.into()]),
        };
        Ok(Self { writer })
    }
}

impl Writer for SevenZSink {
    fn add(&mut self, entry: &Entry, data: &mut dyn Read) -> Result<()> {
        let mut item = match entry.kind {
            EntryKind::Dir => ArchiveEntry::new_directory(&entry.path),
            EntryKind::File | EntryKind::Symlink => ArchiveEntry::new_file(&entry.path),
            EntryKind::Other => return Err(Error::Unsupported("entry kind".into())),
        };
        if let Some(stamp) = entry.modified.and_then(|t| NtTime::try_from(t).ok()) {
            item.has_last_modified_date = true;
            item.last_modified_date = stamp;
        }
        let permissions = entry.mode.map(|m| m & 0o7777);
        let (mode, dos) = match entry.kind {
            EntryKind::Dir => (permissions.map(|m| m | 0o040000), 0x10),
            EntryKind::Symlink => (Some(TYPE_LINK | permissions.unwrap_or(0o777)), 0x20),
            _ => (permissions.map(|m| m | 0o100000), 0x20),
        };
        if let Some(mode) = mode {
            item.has_windows_attributes = true;
            item.windows_attributes = (mode << 16) | UNIX_FLAG | dos;
        }
        match entry.kind {
            EntryKind::Dir => self.writer.push_archive_entry(item, None::<&[u8]>),
            EntryKind::Symlink => {
                let target = entry.link_target.as_deref().unwrap_or_default();
                self.writer
                    .push_archive_entry(item, Some(target.as_bytes()))
            }
            _ => self.writer.push_archive_entry(item, Some(data)),
        }
        .map_err(error)?;
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<()> {
        self.writer.finish()?.sync_all()?;
        Ok(())
    }
}
