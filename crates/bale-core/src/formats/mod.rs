// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! One `Reader` and `Writer` interface over every format (BA-1).

mod codec;
mod rar;
mod sevenz;
mod single;
mod tar;
mod zip;

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub use codec::Codec;

use crate::{Error, Result};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Zip,
    Tar(Option<Codec>),
    SevenZ,
    /// Read only (BA-1).
    Rar,
    /// One compressed file, not an archive.
    Single(Codec),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Dir,
    Symlink,
    /// Hard links, devices and the like: listed, never written.
    Other,
}

#[derive(Debug, Clone)]
pub struct Entry {
    pub path: String,
    pub kind: EntryKind,
    /// `None` where the format does not say (single compressed files).
    pub size: Option<u64>,
    pub packed: Option<u64>,
    pub modified: Option<SystemTime>,
    pub mode: Option<u32>,
    pub encrypted: bool,
    pub link_target: Option<String>,
}

impl Entry {
    fn new(path: &str, kind: EntryKind, size: Option<u64>) -> Self {
        Self {
            path: path.to_string(),
            kind,
            size,
            packed: None,
            modified: None,
            mode: None,
            encrypted: false,
            link_target: None,
        }
    }

    pub fn file(path: &str, size: u64) -> Self {
        Self::new(path, EntryKind::File, Some(size))
    }

    pub fn dir(path: &str) -> Self {
        Self::new(path, EntryKind::Dir, Some(0))
    }

    pub fn symlink(path: &str, target: &str) -> Self {
        let mut entry = Self::new(path, EntryKind::Symlink, Some(0));
        entry.link_target = Some(target.to_string());
        entry
    }
}

pub type Visit<'a> = dyn FnMut(&Entry, &mut dyn Read) -> Result<()> + 'a;

pub trait Reader {
    fn format(&self) -> Format;
    /// The files of a split set, in order; empty for an archive that is one file.
    fn volumes(&self) -> &[PathBuf] {
        &[]
    }
    fn entries(&mut self) -> Result<Vec<Entry>>;
    /// One pass in archive order, so solid 7z and compressed TAR are not re-read per entry.
    fn visit(&mut self, f: &mut Visit<'_>) -> Result<()>;
    /// Like `visit`, but entries that are not `wanted` may be left out. ZIP leaves them unopened,
    /// so a locked one asks for no password; a stream has to pass through them anyway.
    fn visit_wanted(&mut self, _wanted: &dyn Fn(&str) -> bool, f: &mut Visit<'_>) -> Result<()> {
        self.visit(f)
    }
}

pub trait Writer {
    fn add(&mut self, entry: &Entry, data: &mut dyn Read) -> Result<()>;
    fn finish(self: Box<Self>) -> Result<()>;
}

#[derive(Debug, Default, Clone)]
pub struct WriteOptions {
    pub level: Option<u32>,
    pub password: Option<String>,
}

/// Opens an archive, telling the format from its bytes and not from its name.
pub fn open(path: &Path, password: Option<&str>) -> Result<Box<dyn Reader>> {
    let mut file = File::open(path)?;
    let mut head = Vec::new();
    (&mut file).take(512).read_to_end(&mut head)?;
    if head.starts_with(b"PK\x03\x04") || head.starts_with(b"PK\x05\x06") {
        return Ok(Box::new(zip::ZipSource::open(path, password)?));
    }
    if head.starts_with(b"Rar!\x1a\x07") {
        return Ok(Box::new(rar::RarSource::open(path, password)?));
    }
    if head.starts_with(b"7z\xBC\xAF\x27\x1C") {
        return Ok(Box::new(sevenz::SevenZSource::open(path, password)?));
    }
    if let Some(codec) = Codec::detect(&head) {
        file.seek(SeekFrom::Start(0))?;
        let mut inner = Vec::new();
        codec.decoder(file)?.take(512).read_to_end(&mut inner)?;
        return Ok(if tar::looks_like(&inner, path) {
            Box::new(tar::TarSource::new(path, Some(codec)))
        } else {
            Box::new(single::SingleSource::new(path, codec)?)
        });
    }
    if tar::looks_like(&head, path) {
        return Ok(Box::new(tar::TarSource::new(path, None)));
    }
    Err(Error::Unsupported("unrecognised file".into()))
}

/// Creates a new archive at `path`.
pub fn create(path: &Path, format: Format, options: &WriteOptions) -> Result<Box<dyn Writer>> {
    if options.password.is_some() && !matches!(format, Format::Zip | Format::SevenZ) {
        return Err(Error::Unsupported(
            "this format cannot hold a password".into(),
        ));
    }
    Ok(match format {
        Format::Rar => return Err(Error::Unsupported("RAR can only be read".into())),
        Format::Zip => Box::new(zip::ZipSink::create(path, options)?),
        Format::SevenZ => Box::new(sevenz::SevenZSink::create(path, options)?),
        Format::Tar(codec) => Box::new(tar::TarSink::create(path, codec, options.level)?),
        Format::Single(codec) => Box::new(single::SingleSink::create(path, codec, options.level)?),
    })
}
