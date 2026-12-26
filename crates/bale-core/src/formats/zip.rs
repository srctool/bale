// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;
use std::time::SystemTime;

use chrono::{DateTime, Datelike, Local, NaiveDate, TimeZone, Timelike};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{AesMode, CompressionMethod, System, ZipArchive, ZipWriter};

use super::{Entry, EntryKind, Format, Reader, Visit, WriteOptions, Writer};
use crate::{Error, Result};

/// A link target longer than this is not a path.
const MAX_LINK: u64 = 4096;

fn error(e: ZipError) -> Error {
    match e {
        ZipError::Io(e) => Error::Io(e),
        ZipError::InvalidPassword => Error::PasswordWrong,
        ZipError::UnsupportedArchive(m) if m == ZipError::PASSWORD_REQUIRED => Error::PasswordWrong,
        ZipError::UnsupportedArchive(m) => Error::Unsupported(m.into()),
        other => Error::Damaged(other.to_string()),
    }
}

/// ZIP keeps what the clock said, with no zone, so it is taken as this machine's clock. An hour
/// that happened twice is the first of the two; one that was skipped has no time.
fn from_clock(clock: zip::DateTime) -> Option<SystemTime> {
    let naive = NaiveDate::from_ymd_opt(
        clock.year().into(),
        clock.month().into(),
        clock.day().into(),
    )?
    .and_hms_opt(
        clock.hour().into(),
        clock.minute().into(),
        clock.second().into(),
    )?;
    Local.from_local_datetime(&naive).earliest().map(Into::into)
}

fn to_clock(time: SystemTime) -> Option<zip::DateTime> {
    let local = DateTime::<Local>::from(time);
    zip::DateTime::from_date_and_time(
        u16::try_from(local.year()).ok()?,
        u8::try_from(local.month()).ok()?,
        u8::try_from(local.day()).ok()?,
        u8::try_from(local.hour()).ok()?,
        u8::try_from(local.minute()).ok()?,
        u8::try_from(local.second()).ok()?,
    )
    .ok()
}

pub(super) struct ZipSource {
    archive: ZipArchive<BufReader<File>>,
    password: Option<String>,
}

impl ZipSource {
    pub(super) fn open(path: &Path, password: Option<&str>) -> Result<Self> {
        let archive = ZipArchive::new(BufReader::new(File::open(path)?)).map_err(error)?;
        Ok(Self {
            archive,
            password: password.map(String::from),
        })
    }

    /// From the central directory alone: no password and no data needed (NFR-1).
    fn entry(&mut self, index: usize) -> Result<Entry> {
        let file = self.archive.by_index_raw(index).map_err(error)?;
        let kind = if file.is_dir() {
            EntryKind::Dir
        } else if file.is_symlink() {
            EntryKind::Symlink
        } else {
            EntryKind::File
        };
        let mut entry = Entry::new(&file.name().map_err(error)?, kind, Some(file.size()));
        entry.packed = Some(file.compressed_size());
        entry.mode = file.unix_mode();
        entry.encrypted = file.encrypted();
        entry.modified = file.last_modified().and_then(from_clock);
        Ok(entry)
    }
}

impl Reader for ZipSource {
    fn format(&self) -> Format {
        Format::Zip
    }

    fn entries(&mut self) -> Result<Vec<Entry>> {
        (0..self.archive.len()).map(|i| self.entry(i)).collect()
    }

    fn visit(&mut self, f: &mut Visit<'_>) -> Result<()> {
        self.visit_wanted(&|_| true, f)
    }

    fn visit_wanted(&mut self, wanted: &dyn Fn(&str) -> bool, f: &mut Visit<'_>) -> Result<()> {
        for index in 0..self.archive.len() {
            // From the central directory, so a broken local header still has a name.
            if let Some(name) = self.archive.name_for_index(index)
                && !wanted(&name.map_err(error)?)
            {
                continue;
            }
            let mut entry = self.entry(index)?;
            let locked = |e: Error| match e {
                Error::PasswordWrong => Error::PasswordWrongFor(entry.path.clone()),
                other => other,
            };
            let mut data = match (&self.password, entry.encrypted) {
                (Some(p), true) => self.archive.by_index_decrypt(index, p.as_bytes()),
                (None, true) => return Err(locked(Error::PasswordWrong)),
                (_, false) => self.archive.by_index(index),
            }
            .map_err(|e| locked(error(e)))?;
            if entry.kind == EntryKind::Symlink {
                let mut target = String::new();
                (&mut data).take(MAX_LINK).read_to_string(&mut target)?;
                entry.link_target = Some(target);
                f(&entry, &mut io::empty())?;
            } else {
                f(&entry, &mut data)?;
            }
        }
        Ok(())
    }
}

pub(super) struct ZipSink {
    writer: ZipWriter<File>,
    options: WriteOptions,
}

impl ZipSink {
    pub(super) fn create(path: &Path, options: &WriteOptions) -> Result<Self> {
        Ok(Self {
            writer: ZipWriter::new(File::create(path)?),
            options: options.clone(),
        })
    }
}

impl Writer for ZipSink {
    fn add(&mut self, entry: &Entry, data: &mut dyn Read) -> Result<()> {
        let mut options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Deflated)
            .compression_level(self.options.level.map(|l| i64::from(l.min(9))))
            .large_file(entry.size.is_none_or(|s| s >= u64::from(u32::MAX)));
        if let Some(mode) = entry.mode {
            // Without this the crate marks archives written on Windows as DOS ones, and the mode is lost.
            options = options.unix_permissions(mode).system(System::Unix);
        }
        // Outside 1980–2107 ZIP has no way to say it, so the default stays.
        if let Some(stamp) = entry.modified.and_then(to_clock) {
            options = options.last_modified_time(stamp);
        }
        match entry.kind {
            EntryKind::Dir => self
                .writer
                .add_directory(&entry.path, options)
                .map_err(error)?,
            EntryKind::Symlink => {
                let target = entry.link_target.as_deref().unwrap_or_default();
                self.writer
                    .add_symlink(&entry.path, target, options)
                    .map_err(error)?;
            }
            EntryKind::File => {
                if let Some(password) = &self.options.password {
                    let options = options.with_aes_encryption(AesMode::Aes256, password);
                    self.writer
                        .start_file(&entry.path, options)
                        .map_err(error)?;
                } else {
                    self.writer
                        .start_file(&entry.path, options)
                        .map_err(error)?;
                }
                io::copy(data, &mut self.writer)?;
            }
            EntryKind::Other => return Err(Error::Unsupported("entry kind".into())),
        }
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<()> {
        self.writer.finish().map_err(error)?.sync_all()?;
        Ok(())
    }
}
