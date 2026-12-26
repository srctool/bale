// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! One entry's bytes, without extracting anything (FR-3).

use std::io::{self, Read};

use crate::formats::{Entry, EntryKind, Reader};
use crate::{Error, Result};

/// The start of an entry, and how large the whole of it is where the format says.
pub struct Part {
    pub data: Vec<u8>,
    pub size: Option<u64>,
}

/// Runs `take` on the data of the file at `path` and reads no further. `None` if there is no
/// such file.
pub(crate) fn only<T>(
    reader: &mut dyn Reader,
    path: &str,
    mut take: impl FnMut(&mut dyn Read) -> io::Result<T>,
) -> Result<Option<T>> {
    let mut taken = None;
    let result = reader.visit_wanted(&|name| name == path, &mut |entry: &Entry, data| {
        if entry.path != path || entry.kind != EntryKind::File {
            return Ok(());
        }
        taken = Some(take(data));
        // That is all that was needed.
        Err(Error::Cancelled)
    });
    match taken {
        Some(taken) => Ok(Some(taken?)),
        None => result.map(|()| None),
    }
}

/// At most `max` bytes of one file.
pub fn read_entry(reader: &mut dyn Reader, path: &str, max: u64) -> Result<Option<Part>> {
    let size = reader
        .entries()?
        .into_iter()
        .find(|e| e.path == path && e.kind == EntryKind::File)
        .map(|e| e.size);
    let Some(size) = size else {
        return Ok(None);
    };
    let data = only(reader, path, |data| {
        let mut bytes = Vec::new();
        data.take(max).read_to_end(&mut bytes)?;
        Ok(bytes)
    })?;
    Ok(data.map(|data| Part { data, size }))
}
