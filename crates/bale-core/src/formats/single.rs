// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use super::codec::Encoder;
use super::{Codec, Entry, EntryKind, Format, Reader, Visit, Writer};
use crate::{Error, Result};

/// One compressed file. Its entry is named after the file, without the codec's extension.
pub(super) struct SingleSource {
    path: PathBuf,
    codec: Codec,
    entry: Entry,
}

impl SingleSource {
    pub(super) fn new(path: &Path, codec: Codec) -> Result<Self> {
        let name = path
            .file_stem()
            .map_or_else(|| "file".into(), |s| s.to_string_lossy().into_owned());
        let meta = path.metadata()?;
        let mut entry = Entry::new(&name, EntryKind::File, None);
        entry.packed = Some(meta.len());
        entry.modified = meta.modified().ok();
        Ok(Self {
            path: path.to_path_buf(),
            codec,
            entry,
        })
    }
}

impl Reader for SingleSource {
    fn format(&self) -> Format {
        Format::Single(self.codec)
    }

    fn entries(&mut self) -> Result<Vec<Entry>> {
        Ok(vec![self.entry.clone()])
    }

    fn visit(&mut self, f: &mut Visit<'_>) -> Result<()> {
        let mut data = self.codec.decoder(File::open(&self.path)?)?;
        f(&self.entry, &mut data)
    }
}

pub(super) struct SingleSink {
    encoder: Encoder,
    used: bool,
}

impl SingleSink {
    pub(super) fn create(path: &Path, codec: Codec, level: Option<u32>) -> Result<Self> {
        let encoder = Encoder::new(File::create(path)?, Some(codec), level)?;
        Ok(Self {
            encoder,
            used: false,
        })
    }
}

impl Writer for SingleSink {
    fn add(&mut self, entry: &Entry, data: &mut dyn Read) -> Result<()> {
        if self.used || entry.kind != EntryKind::File {
            return Err(Error::Unsupported("this format holds one file".into()));
        }
        self.used = true;
        io::copy(data, &mut self.encoder)?;
        Ok(())
    }

    fn finish(self: Box<Self>) -> Result<()> {
        self.encoder.finish()
    }
}
