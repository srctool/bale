// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Just enough RAR 5 to test reading: stored (uncompressed) entries only, written from RARLAB's
//! published format note (https://www.rarlab.com/technote.htm) and no UnRAR code. Test-only.

#![allow(dead_code)]

pub const SIGNATURE: &[u8] = b"Rar!\x1a\x07\x01\x00";

fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0_u32, |crc, byte| {
        (0..8).fold(crc ^ u32::from(*byte), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & 0_u32.wrapping_sub(c & 1))
        })
    })
}

fn vint(out: &mut Vec<u8>, mut n: u64) {
    loop {
        let byte = (n & 0x7f) as u8;
        n >>= 7;
        out.push(if n > 0 { byte | 0x80 } else { byte });
        if n == 0 {
            break;
        }
    }
}

fn block(fields: &[u8]) -> Vec<u8> {
    let mut sized = Vec::new();
    vint(&mut sized, fields.len() as u64);
    sized.extend_from_slice(fields);
    let mut out = crc32(&sized).to_le_bytes().to_vec();
    out.extend(sized);
    out
}

/// One entry, or the piece of it that one volume carries.
pub struct Item<'a> {
    pub name: &'a str,
    /// The bytes in this volume.
    pub data: &'a [u8],
    /// The whole entry, which the sizes and the last CRC describe.
    pub whole: &'a [u8],
    pub split_before: bool,
    pub split_after: bool,
    /// A Unix symlink's target.
    pub link: Option<&'a str>,
}

impl<'a> Item<'a> {
    pub fn file(name: &'a str, data: &'a [u8]) -> Self {
        Self {
            name,
            data,
            whole: data,
            split_before: false,
            split_after: false,
            link: None,
        }
    }
}

fn file_block(item: &Item<'_>) -> Vec<u8> {
    let mut extra = Vec::new();
    if let Some(target) = item.link {
        // Redirection record: type 5, Unix symlink 1, no flags.
        let mut record = vec![5, 1, 0];
        vint(&mut record, target.len() as u64);
        record.extend_from_slice(target.as_bytes());
        vint(&mut extra, record.len() as u64);
        extra.extend(record);
    }
    let mut flags = 0x02; // data area
    flags |= if extra.is_empty() { 0 } else { 0x01 };
    flags |= if item.split_before { 0x08 } else { 0 };
    flags |= if item.split_after { 0x10 } else { 0 };

    let mut f = Vec::new();
    vint(&mut f, 2); // file header
    vint(&mut f, flags);
    if !extra.is_empty() {
        vint(&mut f, extra.len() as u64);
    }
    vint(&mut f, item.data.len() as u64);
    vint(&mut f, 0x02 | 0x04); // mtime and CRC present
    vint(&mut f, item.whole.len() as u64);
    vint(&mut f, 0o100644);
    f.extend(1_700_000_000_u32.to_le_bytes());
    // A split piece carries the CRC of its packed bytes; the last one, of the whole entry.
    let covered = if item.split_after {
        item.data
    } else {
        item.whole
    };
    f.extend(crc32(covered).to_le_bytes());
    vint(&mut f, 0); // stored
    vint(&mut f, 1); // Unix
    vint(&mut f, item.name.len() as u64);
    f.extend_from_slice(item.name.as_bytes());
    f.extend(extra);

    let mut out = block(&f);
    out.extend_from_slice(item.data);
    out
}

/// `volume` is `None` for a single archive, else the zero-based number; `more` marks all but the last.
pub fn archive(items: &[Item<'_>], volume: Option<u64>, more: bool) -> Vec<u8> {
    let mut main = vec![1, 0];
    match volume {
        None => main.push(0),
        Some(0) => main.push(0x01),
        Some(n) => {
            main.push(0x01 | 0x02);
            vint(&mut main, n);
        }
    }
    let mut out = SIGNATURE.to_vec();
    out.extend(block(&main));
    for item in items {
        out.extend(file_block(item));
    }
    out.extend(block(&[5, 0, u8::from(more)]));
    out
}
