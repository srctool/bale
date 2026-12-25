// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Extraction into an empty folder, through a staging folder (BA-2). Overwrite choices come in M1.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::formats::{Entry, EntryKind, Reader};
use crate::safety::{Limits, Refusal, check_ratio, safe_link, safe_path};
use crate::{Error, Result};

#[derive(Debug, Default)]
pub struct Report {
    pub written: u64,
    pub skipped: Vec<(String, Refusal)>,
}

/// Extracts everything into `target`, which must be empty or not exist yet. `packed` is the size of
/// the archive on disk, for the bomb check. On any error nothing is left behind.
pub fn extract_all(
    reader: &mut dyn Reader,
    packed: u64,
    target: &Path,
    limits: &Limits,
) -> Result<Report> {
    let created = !target.exists();
    if !created && fs::read_dir(target)?.next().is_some() {
        return Err(Error::TargetNotEmpty);
    }
    fs::create_dir_all(target)?;
    let result = staged(reader, packed, target, limits);
    if result.is_err() && created {
        // Only an empty folder is removed; the original error is the one worth reporting.
        let _ = fs::remove_dir(target);
    }
    result
}

/// Removes the staging folder however extraction ends.
struct Staging(PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Run<'a> {
    root: &'a Path,
    packed: u64,
    limits: &'a Limits,
    total: u64,
    links: Vec<(String, PathBuf, String)>,
    report: Report,
}

fn staged(reader: &mut dyn Reader, packed: u64, target: &Path, limits: &Limits) -> Result<Report> {
    // Unpredictable enough that an archive cannot name it in advance.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let staging = Staging(target.join(format!(".bale-staging-{}-{nanos}", std::process::id())));
    fs::create_dir(&staging.0)?;
    let mut run = Run {
        root: &staging.0,
        packed,
        limits,
        total: 0,
        links: Vec::new(),
        report: Report::default(),
    };
    reader
        .visit(&mut |entry, data| run.entry(entry, data))
        .map_err(damaged)?;
    run.create_links()?;
    let report = run.report;
    for item in fs::read_dir(&staging.0)? {
        let item = item?;
        fs::rename(item.path(), target.join(item.file_name()))?;
    }
    Ok(report)
}

/// Codecs report bad data as I/O errors; a full disk or a refused write stays an I/O error.
fn damaged(error: Error) -> Error {
    use io::ErrorKind::{InvalidData, InvalidInput, Other, UnexpectedEof};
    match error {
        Error::Io(e) if matches!(e.kind(), InvalidData | InvalidInput | UnexpectedEof | Other) => {
            Error::Damaged(e.to_string())
        }
        other => other,
    }
}

impl Run<'_> {
    fn entry(&mut self, entry: &Entry, data: &mut dyn Read) -> Result<()> {
        let path = match safe_path(&entry.path) {
            Ok(path) => path,
            Err(refusal) => {
                self.skip(&entry.path, refusal);
                return Ok(());
            }
        };
        let to = self.root.join(&path);
        match entry.kind {
            EntryKind::Dir => {
                if fs::create_dir_all(&to).is_err() {
                    self.skip(&entry.path, Refusal::Duplicate);
                }
            }
            EntryKind::File => self.file(entry, &to, data)?,
            // Links come last, so nothing is ever written through one.
            EntryKind::Symlink => self.links.push((
                entry.path.clone(),
                path,
                entry.link_target.clone().unwrap_or_default(),
            )),
            EntryKind::Other => self.skip(&entry.path, Refusal::BadName),
        }
        Ok(())
    }

    fn file(&mut self, entry: &Entry, to: &Path, data: &mut dyn Read) -> Result<()> {
        if to.parent().is_some_and(|p| fs::create_dir_all(p).is_err()) {
            self.skip(&entry.path, Refusal::Duplicate);
            return Ok(());
        }
        // `create_new` lets the file system decide what counts as the same name, so a duplicate
        // differing in case or Unicode form cannot overwrite the first.
        let mut file = match File::options().write(true).create_new(true).open(to) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                self.skip(&entry.path, Refusal::Duplicate);
                return Ok(());
            }
            Err(e) => return Err(e.into()),
        };
        let mut buffer = vec![0; 64 * 1024];
        let mut size = 0u64;
        loop {
            let n = data.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            size += n as u64;
            self.total += n as u64;
            check_ratio(self.total, self.packed, self.limits)?;
            if entry.size.is_some_and(|declared| size > declared) {
                return Err(Error::Damaged(format!(
                    "{} is larger than it says",
                    entry.path
                )));
            }
            file.write_all(&buffer[..n])?;
        }
        if entry.size.is_some_and(|declared| size != declared) {
            return Err(Error::Damaged(format!(
                "{} is shorter than it says",
                entry.path
            )));
        }
        if let Some(modified) = entry.modified {
            file.set_modified(modified)?;
        }
        #[cfg(unix)]
        if let Some(mode) = entry.mode {
            use std::os::unix::fs::PermissionsExt;
            // No setuid bits, and the owner can always read and remove what was extracted.
            file.set_permissions(fs::Permissions::from_mode((mode & 0o777) | 0o600))?;
        }
        self.report.written += 1;
        Ok(())
    }

    fn skip(&mut self, path: &str, refusal: Refusal) {
        self.report.skipped.push((path.to_string(), refusal));
    }

    fn create_links(&mut self) -> Result<()> {
        let links = std::mem::take(&mut self.links);
        let names: HashSet<String> = links.iter().map(|(_, path, _)| folded(path)).collect();
        #[cfg_attr(not(unix), allow(unused_mut))]
        let mut made: Vec<(String, PathBuf)> = Vec::new();
        for (name, path, target) in links {
            // A link reached through another link resolves somewhere the text does not say.
            if let Err(refusal) =
                safe_link(&path, &target).and_then(|()| through_no_link(&path, &target, &names))
            {
                self.skip(&name, refusal);
                continue;
            }
            let to = self.root.join(&path);
            if to.parent().is_some_and(|p| fs::create_dir_all(p).is_err())
                || to.symlink_metadata().is_ok()
            {
                self.skip(&name, Refusal::Duplicate);
                continue;
            }
            #[cfg(unix)]
            {
                std::os::unix::fs::symlink(&target, &to)?;
                made.push((name, to));
            }
            // Windows needs a privilege to make links.
            #[cfg(not(unix))]
            self.skip(&name, Refusal::LinkUnsupported);
        }
        // The check above compares text; the file system has the last word.
        let root = self.root.canonicalize()?;
        for (name, to) in made {
            if to.canonicalize().is_ok_and(|real| !real.starts_with(&root)) {
                fs::remove_file(&to)?;
                self.skip(&name, Refusal::LinkEscape);
            } else {
                self.report.written += 1;
            }
        }
        Ok(())
    }
}

fn folded(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Refuses a link whose own folder, or any step of its target before the last, is another link.
fn through_no_link(
    entry: &Path,
    target: &str,
    links: &HashSet<String>,
) -> std::result::Result<(), Refusal> {
    let is_link = |parts: &[String]| links.contains(&parts.join("/"));
    let mut at: Vec<String> = folded(entry).split('/').map(String::from).collect();
    at.pop();
    for end in 1..=at.len() {
        if is_link(&at[..end]) {
            return Err(Refusal::LinkEscape);
        }
    }
    let target = target.replace('\\', "/").to_lowercase();
    let mut parts = target
        .split('/')
        .filter(|p| !matches!(*p, "" | "."))
        .peekable();
    while let Some(part) = parts.next() {
        if part == ".." {
            at.pop();
        } else {
            at.push(part.to_string());
        }
        if parts.peek().is_some() && is_link(&at) {
            return Err(Refusal::LinkEscape);
        }
    }
    Ok(())
}
