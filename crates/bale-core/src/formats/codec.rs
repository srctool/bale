// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use std::fs::File;
use std::io::{self, Read, Write};

use crate::Result;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Codec {
    Gzip,
    Zstd,
    Xz,
    Bzip2,
}

impl Codec {
    pub(super) fn detect(head: &[u8]) -> Option<Self> {
        [
            (Self::Gzip, b"\x1F\x8B".as_slice()),
            (Self::Zstd, b"\x28\xB5\x2F\xFD"),
            (Self::Xz, b"\xFD7zXZ\x00"),
            (Self::Bzip2, b"BZh"),
        ]
        .into_iter()
        .find_map(|(codec, magic)| head.starts_with(magic).then_some(codec))
    }

    pub(super) fn decoder(self, file: File) -> Result<Box<dyn Read>> {
        Ok(match self {
            Self::Gzip => Box::new(flate2::read::MultiGzDecoder::new(file)),
            Self::Zstd => Box::new(zstd::Decoder::new(file)?),
            Self::Xz => Box::new(lzma_rust2::XzReader::new(io::BufReader::new(file), true)),
            Self::Bzip2 => Box::new(bzip2::read::MultiBzDecoder::new(file)),
        })
    }
}

/// A file being written, through a codec or not. `finish` writes the codec's trailer.
pub(super) enum Encoder {
    Plain(File),
    Gzip(flate2::write::GzEncoder<File>),
    Zstd(zstd::Encoder<'static, File>),
    Xz(Box<lzma_rust2::XzWriter<File>>),
    Bzip2(bzip2::write::BzEncoder<File>),
}

impl Encoder {
    pub(super) fn new(file: File, codec: Option<Codec>, level: Option<u32>) -> Result<Self> {
        Ok(match codec {
            None => Self::Plain(file),
            Some(Codec::Gzip) => {
                let level = flate2::Compression::new(level.unwrap_or(6).min(9));
                Self::Gzip(flate2::write::GzEncoder::new(file, level))
            }
            Some(Codec::Zstd) => {
                let mut encoder = zstd::Encoder::new(file, level.unwrap_or(3).min(22) as i32)?;
                // Off by default here, unlike the `zstd` tool; without it damage goes unnoticed.
                encoder.include_checksum(true)?;
                Self::Zstd(encoder)
            }
            Some(Codec::Xz) => {
                let options = lzma_rust2::XzOptions::with_preset(level.unwrap_or(6).min(9));
                Self::Xz(Box::new(lzma_rust2::XzWriter::new(file, options)?))
            }
            Some(Codec::Bzip2) => {
                let level = bzip2::Compression::new(level.unwrap_or(6).clamp(1, 9));
                Self::Bzip2(bzip2::write::BzEncoder::new(file, level))
            }
        })
    }

    pub(super) fn finish(self) -> Result<()> {
        let file = match self {
            Self::Plain(file) => file,
            Self::Gzip(e) => e.finish()?,
            Self::Zstd(e) => e.finish()?,
            Self::Xz(e) => e.finish()?,
            Self::Bzip2(e) => e.finish()?,
        };
        file.sync_all()?;
        Ok(())
    }
}

impl Write for Encoder {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        match self {
            Self::Plain(w) => w.write(buf),
            Self::Gzip(w) => w.write(buf),
            Self::Zstd(w) => w.write(buf),
            Self::Xz(w) => w.write(buf),
            Self::Bzip2(w) => w.write(buf),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        match self {
            Self::Plain(w) => w.flush(),
            Self::Gzip(w) => w.flush(),
            Self::Zstd(w) => w.flush(),
            Self::Xz(w) => w.flush(),
            Self::Bzip2(w) => w.flush(),
        }
    }
}
