// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Reading RAR with RARLAB's UnRAR library (see NOTICES.txt).
//!
//! From the UnRAR licence: UnRAR source code may be used in any software to handle RAR archives
//! without limitations free of charge, but cannot be used to develop RAR (WinRAR) compatible
//! archiver and to re-create RAR compression algorithm, which is proprietary. Distribution of
//! modified UnRAR source code in separate form or as a part of other software is permitted,
//! provided that full text of this paragraph, starting from "UnRAR source code" words, is included
//! in license, or in documentation if license is not available, and in source code comments of
//! resulting package.
//!
//! UnRAR never writes to disk here: entries are only listed, or "tested", which hands their bytes to
//! a callback. So an archive cannot make it create files or links (NFR-5).

mod ffi;

use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::sync::{Mutex, PoisonError};
use std::time::SystemTime;

/// Chunks waiting to be read; UnRAR hands over at most a few MiB at a time.
const QUEUE: usize = 4;

// ponytail: UnRAR keeps error state in globals, so one archive is read at a time. A per-process
// helper would lift this if previews ever have to run beside a long extraction.
static LIBRARY: Mutex<()> = Mutex::new(());

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    File,
    Dir,
    Symlink,
    /// Hard links and file copies.
    Other,
}

#[derive(Debug, Clone)]
pub struct Header {
    /// Always separated by `/`.
    pub name: String,
    pub kind: Kind,
    pub size: u64,
    pub packed: u64,
    pub modified: Option<SystemTime>,
    /// Only archives made on Unix carry one.
    pub mode: Option<u32>,
    pub encrypted: bool,
    /// A link's target. Old archives keep it in the entry's data instead.
    pub target: Option<String>,
}

#[derive(Debug)]
pub struct Listing {
    pub headers: Vec<Header>,
    /// Every file of the set, first to last.
    pub volumes: Vec<PathBuf>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// Wrong or missing.
    Password,
    /// The file name of the part that is not there.
    VolumeMissing(String),
    Damaged(&'static str),
    Unsupported,
    Open,
}

pub fn list(path: &Path, password: Option<&str>) -> Result<Listing, Error> {
    let _one = LIBRARY.lock().unwrap_or_else(PoisonError::into_inner);
    let first = first_volume(path, password)?;
    let mut archive = ffi::Archive::open(&first, password, false)?;
    let mut headers = Vec::new();
    while let Some(header) = archive.next_header()? {
        archive.skip()?;
        headers.push(header);
    }
    let mut volumes = vec![first];
    volumes.extend(archive.later_volumes());
    Ok(Listing { headers, volumes })
}

enum Message {
    Entry(Header),
    Data(Vec<u8>),
    End,
    Failed(Error),
}

/// Calls `f` for every entry, in archive order, with its bytes as they are unpacked.
pub fn visit<E: From<Error>>(
    path: &Path,
    password: Option<&str>,
    mut f: impl FnMut(&Header, &mut dyn Read) -> Result<(), E>,
) -> Result<(), E> {
    let _one = LIBRARY.lock().unwrap_or_else(PoisonError::into_inner);
    let first = first_volume(path, password)?;
    let (send, receive) = sync_channel(QUEUE);
    std::thread::scope(|scope| {
        scope.spawn(move || {
            if let Err(error) = unpack(&first, password, &send) {
                // Nobody left to tell is fine: the reader stopped first.
                let _ = send.send(Message::Failed(error));
            }
        });
        // Returning drops `receive`, which makes the worker stop at its next send.
        let receive = receive;
        while let Ok(message) = receive.recv() {
            match message {
                Message::Entry(header) => {
                    let mut data = Data::new(&receive);
                    match f(&header, &mut data) {
                        Ok(()) => data.drain()?,
                        // Stop at once, so cancelling does not wait for a large entry. Damage
                        // found while unpacking outranks whatever it made `f` say.
                        Err(error) => return Err(data.failed.map_or(error, E::from)),
                    }
                }
                Message::Failed(error) => return Err(error.into()),
                Message::Data(_) | Message::End => {}
            }
        }
        Ok(())
    })
}

fn unpack(path: &Path, password: Option<&str>, send: &SyncSender<Message>) -> Result<(), Error> {
    let mut archive = ffi::Archive::open(path, password, true)?;
    while let Some(header) = archive.next_header()? {
        let has_data =
            header.kind == Kind::File || (header.kind == Kind::Symlink && header.target.is_none());
        let encrypted = header.encrypted;
        if send.send(Message::Entry(header)).is_err() {
            return Ok(());
        }
        if has_data {
            let done =
                archive.unpack(&mut |chunk| send.send(Message::Data(chunk.to_vec())).is_ok());
            match done {
                // RAR 4 cannot tell a wrong password from damage.
                Err(Error::Damaged(_)) if encrypted => return Err(Error::Password),
                other => other?,
            }
        } else {
            archive.skip()?;
        }
        if send.send(Message::End).is_err() {
            return Ok(());
        }
    }
    Ok(())
}

struct Data<'a> {
    receive: &'a Receiver<Message>,
    chunk: Vec<u8>,
    at: usize,
    over: bool,
    failed: Option<Error>,
}

impl<'a> Data<'a> {
    fn new(receive: &'a Receiver<Message>) -> Self {
        Self {
            receive,
            chunk: Vec::new(),
            at: 0,
            over: false,
            failed: None,
        }
    }

    fn pull(&mut self) {
        match self.receive.recv() {
            Ok(Message::Data(chunk)) => {
                self.chunk = chunk;
                self.at = 0;
            }
            Ok(Message::Failed(error)) => {
                self.failed = Some(error);
                self.over = true;
            }
            _ => self.over = true,
        }
    }

    fn drain(mut self) -> Result<(), Error> {
        while !self.over {
            self.pull();
        }
        self.failed.map_or(Ok(()), Err)
    }
}

impl Read for Data<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.at == self.chunk.len() && !self.over {
            self.pull();
        }
        if self.failed.is_some() {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "damaged entry"));
        }
        let n = buf.len().min(self.chunk.len() - self.at);
        buf[..n].copy_from_slice(&self.chunk[self.at..self.at + n]);
        self.at += n;
        Ok(n)
    }
}

/// Unpacking has to start at the first part of a set, whichever part was opened.
fn first_volume(path: &Path, password: Option<&str>) -> Result<PathBuf, Error> {
    if !ffi::Archive::open(path, password, false).is_ok_and(|a| a.is_later_volume()) {
        return Ok(path.to_path_buf());
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or(Error::Open)?;
    let first = first_volume_name(name).ok_or(Error::Open)?;
    let first_path = path.with_file_name(&first);
    if first_path.is_file() {
        Ok(first_path)
    } else {
        Err(Error::VolumeMissing(first))
    }
}

/// `x.part07.rar` → `x.part01.rar`, and the older `x.r03` → `x.rar`.
fn first_volume_name(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    if extension.eq_ignore_ascii_case("rar") {
        let (base, part) = stem.rsplit_once('.')?;
        let digits = part.get(4..)?;
        let numbered = part.get(..4)?.eq_ignore_ascii_case("part")
            && !digits.is_empty()
            && digits.bytes().all(|b| b.is_ascii_digit());
        return numbered.then(|| {
            format!(
                "{base}.{}{:0width$}.{extension}",
                &part[..4],
                1,
                width = digits.len()
            )
        });
    }
    Some(format!("{stem}.rar"))
}

#[cfg(test)]
mod tests {
    use super::first_volume_name;

    #[test]
    fn fr1_names_the_first_volume() {
        let first = |name| first_volume_name(name).unwrap_or_default();
        assert_eq!(first("a.part07.rar"), "a.part01.rar");
        assert_eq!(first("a.b.PART3.RAR"), "a.b.PART1.RAR");
        assert_eq!(first("a.r03"), "a.rar");
        assert_eq!(first_volume_name("plain.rar"), None);
    }
}
