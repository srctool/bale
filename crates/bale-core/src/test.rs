// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Reads every entry to the end without writing anything (FR-6).

use std::cell::RefCell;
use std::io::{self, Read};
use std::sync::atomic::Ordering;

use crate::control::Control;
use crate::extract::damaged;
use crate::formats::{Entry, EntryKind, Reader};
use crate::{Error, Result};

/// Whether the reader's password opens what is locked: the smallest locked file is read to its
/// end. ZIP, 7z and RAR do not all say at once that a password is wrong.
pub fn check_password(reader: &mut dyn Reader) -> Result<()> {
    let locked = reader
        .entries()?
        .into_iter()
        .filter(|e| e.encrypted && e.kind == EntryKind::File)
        .min_by_key(|e| e.size);
    let Some(probe) = locked else {
        return Ok(());
    };
    let mut read = None;
    let result = reader.visit_wanted(&|name| name == probe.path, &mut |entry, data| {
        if entry.path != probe.path {
            return Ok(());
        }
        read = Some(io::copy(data, &mut io::sink()).is_ok());
        // That is all that was needed.
        Err(Error::Cancelled)
    });
    match read {
        Some(true) => Ok(()),
        Some(false) => Err(Error::PasswordWrong),
        // A wrong password reads as garbage in a solid archive, before the file is reached.
        None => match result.map_err(damaged) {
            Err(Error::Damaged(_)) => Err(Error::PasswordWrong),
            other => other,
        },
    }
}

/// The entries that cannot be read back, with why. A wrong password or a cancel is an error of the
/// whole run, not of an entry.
pub fn verify(reader: &mut dyn Reader, control: &Control) -> Result<Vec<(String, Error)>> {
    control.check()?;
    let mut bad = Vec::new();
    // The entry being opened, for a failure before its data is handed over. Only ZIP says.
    let opening = RefCell::new(None);
    let result = reader.visit_wanted(
        &|name| {
            *opening.borrow_mut() = Some(name.to_string());
            true
        },
        &mut |entry, data| {
            opening.borrow_mut().take();
            control.progress.entries.fetch_add(1, Ordering::Relaxed);
            // Recorded and carried on: ZIP entries stand alone, so the rest can still be read.
            match read(entry, data, control).map_err(damaged) {
                Err(error @ Error::Damaged(_)) => bad.push((entry.path.clone(), error)),
                other => other?,
            }
            Ok(())
        },
    );
    match result.map_err(damaged) {
        Ok(()) => Ok(bad),
        Err(error @ Error::Damaged(_)) => match opening.into_inner() {
            Some(name) => {
                bad.push((name, error));
                Ok(bad)
            }
            // A stream cannot be followed past its damage; what was found already says why.
            None if !bad.is_empty() => Ok(bad),
            None => Err(error),
        },
        Err(other) => Err(other),
    }
}

fn read(entry: &Entry, data: &mut dyn Read, control: &Control) -> Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    let mut size = 0u64;
    loop {
        control.check()?;
        let n = match data.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        size += n as u64;
        control
            .progress
            .bytes
            .fetch_add(n as u64, Ordering::Relaxed);
        if entry.size.is_some_and(|declared| size > declared) {
            break;
        }
    }
    // Links carry their target in the header, not as data.
    if entry.link_target.is_none() && entry.size.is_some_and(|declared| size != declared) {
        return Err(Error::Damaged("the size does not match".into()));
    }
    Ok(())
}
