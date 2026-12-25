// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Writes the malicious archives in `tests/fixtures/evil/`.
//! Run from the repository root: `cargo run -p bale-core --example gen_fixtures`.

use std::fs::{self, File};
use std::io::Write;
use std::path::Path;

use bale_core::formats::{Codec, Entry, Format, WriteOptions, create};
use flate2::{Compression, write::GzEncoder};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error>>;

/// Sets the name bytes directly, because the `tar` crate refuses to write `..` itself.
fn tar_raw(
    builder: &mut tar::Builder<Vec<u8>>,
    name: &str,
    link: Option<&str>,
    data: &[u8],
) -> Result {
    let mut header = tar::Header::new_gnu();
    header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
    header.set_mode(0o644);
    match link {
        Some(target) => {
            header.set_entry_type(tar::EntryType::Symlink);
            header.as_old_mut().linkname[..target.len()].copy_from_slice(target.as_bytes());
            header.set_size(0);
        }
        None => header.set_size(data.len() as u64),
    }
    header.set_cksum();
    builder.append(&header, data)?;
    Ok(())
}

fn tar(path: &Path, items: &[(&str, Option<&str>, &str)]) -> Result {
    let mut builder = tar::Builder::new(Vec::new());
    for (name, link, data) in items {
        tar_raw(&mut builder, name, *link, data.as_bytes())?;
    }
    fs::write(path, builder.into_inner()?)?;
    Ok(())
}

fn zip(path: &Path, name: &str, data: &[u8]) -> Result {
    let mut writer = ZipWriter::new(File::create(path)?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    writer.start_file(name, options)?;
    writer.write_all(data)?;
    writer.finish()?;
    Ok(())
}

fn main() -> Result {
    let dir = Path::new("tests/fixtures/evil");
    fs::create_dir_all(dir)?;
    zip(&dir.join("parent.zip"), "../escaped", b"x")?;
    zip(&dir.join("absolute.zip"), "/tmp/bale-escaped", b"x")?;
    zip(&dir.join("drive.zip"), "C:\\escaped", b"x")?;
    zip(&dir.join("bomb.zip"), "zeros", &vec![0; 4 << 20])?;

    let mut gz = GzEncoder::new(File::create(dir.join("bomb.gz"))?, Compression::best());
    gz.write_all(&vec![0; 4 << 20])?;
    gz.finish()?;

    tar(&dir.join("parent.tar"), &[("../escaped", None, "x")])?;
    tar(&dir.join("link-escape.tar"), &[("out", Some("../.."), "")])?;
    tar(
        &dir.join("link-then-file.tar"),
        &[("d", Some(".."), ""), ("d/escaped", None, "x")],
    )?;
    tar(
        &dir.join("link-chain.tar"),
        &[("a", Some("."), ""), ("b", Some("a/.."), "")],
    )?;
    tar(
        &dir.join("duplicate.tar"),
        &[("same", None, "first"), ("same", None, "second")],
    )?;
    tar(
        &dir.join("case.tar"),
        &[("Same", None, "first"), ("same", None, "second")],
    )?;

    // Data that hardly compresses, so these fail for their damage and not for the ratio.
    let mixed: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect();

    // Stored, so that cutting the file or flipping a byte damages data and not the codec.
    let good = dir.join("damaged.tmp");
    let mut writer = create(&good, Format::Tar(None), &WriteOptions::default())?;
    writer.add(&Entry::file("a", 4096), &mut mixed.as_slice())?;
    writer.finish()?;
    fs::write(dir.join("truncated.tar"), &fs::read(&good)?[..1024])?;
    let mut writer = create(&good, Format::Single(Codec::Gzip), &WriteOptions::default())?;
    writer.add(&Entry::file("a", 4096), &mut mixed.as_slice())?;
    writer.finish()?;
    let mut bytes = fs::read(&good)?;
    let crc = bytes.len() - 8;
    bytes[crc] ^= 0xff;
    fs::write(dir.join("wrong-crc.gz"), bytes)?;
    fs::remove_file(good)?;
    Ok(())
}
