// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Extraction through a staging folder inside the target (BA-2). Everything is unpacked first, then
//! every overwrite question is asked, and only then is anything moved into place.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::control::Control;
use crate::formats::{Entry, EntryKind, Reader};
use crate::safety::{Limits, Refusal, check_ratio, safe_link, safe_path};
use crate::{Error, Result};

#[derive(Debug, Default)]
pub struct Report {
    /// Files and links that ended up in the target.
    pub written: u64,
    pub skipped: Vec<(String, Refusal)>,
}

/// Which entries to extract. A folder brings everything inside it.
pub enum Selection {
    All,
    Paths(Vec<String>),
}

impl Selection {
    fn has(&self, entry: &str) -> bool {
        let Self::Paths(paths) = self else {
            return true;
        };
        let entry = plain(entry);
        paths.iter().any(|p| {
            let rest = entry.strip_prefix(&plain(p)).map(str::to_string);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    }
}

/// An entry name with one kind of separator and none at either end.
fn plain(name: &str) -> String {
    let name = name.replace('\\', "/");
    name.trim_start_matches("./").trim_matches('/').to_string()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Replace,
    KeepBoth,
    Skip,
}

#[derive(Debug, Clone, Copy)]
pub struct Reply {
    pub answer: Answer,
    pub apply_to_all: bool,
}

/// Something is already where an entry wants to go.
#[derive(Debug)]
pub struct Conflict {
    /// Relative to the target, with `/`.
    pub path: String,
    pub existing: PathBuf,
    /// The extracted copy, still in the staging folder.
    pub incoming: PathBuf,
}

/// Extracts the selected entries into `target`. `packed` is the size of the archive on disk, for the
/// bomb check. On an error or a cancel the target is left as it was.
pub fn extract(
    reader: &mut dyn Reader,
    packed: u64,
    target: &Path,
    selection: &Selection,
    limits: &Limits,
    ask: &mut dyn FnMut(&Conflict) -> Reply,
    control: &Control,
) -> Result<Report> {
    control.check()?;
    let created = !target.exists();
    fs::create_dir_all(target)?;
    let result = staged(reader, packed, target, selection, limits, ask, control);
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
    control: &'a Control,
    total: u64,
    links: Vec<(String, PathBuf, String)>,
    /// The links that were made, relative to the root.
    made: Vec<PathBuf>,
    report: Report,
}

fn staged(
    reader: &mut dyn Reader,
    packed: u64,
    target: &Path,
    selection: &Selection,
    limits: &Limits,
    ask: &mut dyn FnMut(&Conflict) -> Reply,
    control: &Control,
) -> Result<Report> {
    // Unpredictable enough that an archive cannot name it in advance.
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let staging = Staging(target.join(format!(".bale-staging-{}-{nanos}", std::process::id())));
    let new = staging.0.join("new");
    let old = staging.0.join("old");
    fs::create_dir(&staging.0)?;
    fs::create_dir(&new)?;
    fs::create_dir(&old)?;
    let mut run = Run {
        root: &new,
        packed,
        limits,
        control,
        total: 0,
        links: Vec::new(),
        made: Vec::new(),
        report: Report::default(),
    };
    reader
        .visit_wanted(&|path| selection.has(path), &mut |entry, data| {
            control.check()?;
            if selection.has(&entry.path) {
                control.progress.entries.fetch_add(1, Ordering::Relaxed);
                run.entry(entry, data)
            } else {
                // Read past it here, where a cancel is noticed.
                drain(data, control)
            }
        })
        .map_err(damaged)?;
    run.create_links()?;
    let Run {
        made, mut report, ..
    } = run;

    let mut plan = Plan {
        new: &new,
        target,
        ask,
        control,
        for_all: None,
        moves: Vec::new(),
        report: &mut report,
    };
    plan.folder(Path::new(""))?;
    let moves = plan.moves;
    // The last chance to stop: from here on the target changes.
    control.check()?;
    if let Err(failed) = apply(&moves, &old) {
        if !failed.stranded {
            return Err(failed.error.into());
        }
        // Cleaning up now would delete the only copy of a file that was there before.
        let kept = format!(
            "{}; replaced files are kept in {}",
            failed.error,
            old.display()
        );
        std::mem::forget(staging);
        return Err(io::Error::new(failed.error.kind(), kept).into());
    }
    check_moved_links(target, &made, &moves, &mut report)?;
    Ok(report)
}

fn drain(data: &mut dyn Read, control: &Control) -> Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    while data.read(&mut buffer)? > 0 {
        control.check()?;
    }
    Ok(())
}

struct Move {
    /// Where it was staged, relative to the staging root.
    from: PathBuf,
    source: PathBuf,
    to: PathBuf,
}

/// Decides where every staged item goes, asking about whatever is already there.
struct Plan<'a> {
    new: &'a Path,
    target: &'a Path,
    ask: &'a mut dyn FnMut(&Conflict) -> Reply,
    control: &'a Control,
    for_all: Option<Answer>,
    moves: Vec<Move>,
    report: &'a mut Report,
}

impl Plan<'_> {
    fn folder(&mut self, at: &Path) -> Result<()> {
        let mut names = fs::read_dir(self.new.join(at))?
            .map(|item| item.map(|i| i.file_name()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        for name in names {
            self.control.check()?;
            let from = at.join(&name);
            let source = self.new.join(&from);
            let mut to = self.target.join(&from);
            // An archive's `.git` must not add hooks or config to a repository that is there.
            let own = at.as_os_str().is_empty()
                && [".git", ".croft"]
                    .iter()
                    .any(|own| name.eq_ignore_ascii_case(own));
            if own && to.symlink_metadata().is_ok() {
                let path = name.to_string_lossy().into_owned();
                self.leave(&source, path, Refusal::Guarded)?;
                continue;
            }
            // Never follows a link: one that is already there counts as a file.
            let Ok(existing) = to.symlink_metadata() else {
                self.moves.push(Move { from, source, to });
                continue;
            };
            let incoming = source.symlink_metadata()?;
            if incoming.is_dir() && existing.is_dir() {
                self.folder(&from)?;
                continue;
            }
            let path = from.to_string_lossy().replace('\\', "/");
            let answer = match self.for_all {
                Some(answer) => answer,
                None => {
                    let reply = (self.ask)(&Conflict {
                        path: path.clone(),
                        existing: to.clone(),
                        incoming: source.clone(),
                    });
                    // Whoever answers may have cancelled instead.
                    self.control.check()?;
                    self.for_all = reply.apply_to_all.then_some(reply.answer);
                    reply.answer
                }
            };
            match answer {
                Answer::Replace if existing.is_dir() => {
                    self.leave(&source, path, Refusal::FolderInTheWay)?;
                }
                Answer::Replace => self.moves.push(Move { from, source, to }),
                Answer::Skip => self.leave(&source, path, Refusal::Kept)?,
                Answer::KeepBoth => {
                    to = free_name(&to, &source, incoming.is_dir());
                    self.moves.push(Move { from, source, to });
                }
            }
        }
        Ok(())
    }

    fn leave(&mut self, source: &Path, path: String, why: Refusal) -> Result<()> {
        self.report.written = self.report.written.saturating_sub(files(source)?);
        self.report.skipped.push((path, why));
        Ok(())
    }
}

/// Files and links at or below `path`.
fn files(path: &Path) -> io::Result<u64> {
    if !path.symlink_metadata()?.is_dir() {
        return Ok(1);
    }
    let mut count = 0;
    for item in fs::read_dir(path)? {
        count += files(&item?.path())?;
    }
    Ok(count)
}

/// `name (2).ext`, and so on: free in the target and not wanted by another staged item.
fn free_name(to: &Path, source: &Path, folder: bool) -> PathBuf {
    let name = to.file_name().unwrap_or_default().to_string_lossy();
    let (stem, extension) = match name.rfind('.') {
        // A leading dot hides the file; it does not start an extension.
        Some(dot) if dot > 0 && !folder => name.split_at(dot),
        _ => (name.as_ref(), ""),
    };
    let mut n = 2u64;
    loop {
        let other = format!("{stem} ({n}){extension}");
        let candidate = to.with_file_name(&other);
        if candidate.symlink_metadata().is_err()
            && source.with_file_name(&other).symlink_metadata().is_err()
        {
            return candidate;
        }
        n += 1;
    }
}

struct FailedMove {
    error: io::Error,
    /// Something that was in the target could not be put back.
    stranded: bool,
}

/// Moves everything into place, or nothing: a failure puts back what was there.
fn apply(moves: &[Move], old: &Path) -> std::result::Result<(), FailedMove> {
    let mut done: Vec<(&Move, Option<PathBuf>)> = Vec::new();
    for (n, item) in moves.iter().enumerate() {
        let kept = item
            .to
            .symlink_metadata()
            .ok()
            .map(|_| old.join(n.to_string()));
        let moved = kept
            .as_ref()
            .map_or(Ok(()), |kept| fs::rename(&item.to, kept))
            .and_then(|()| fs::rename(&item.source, &item.to));
        if let Err(error) = moved {
            // `kept` is only there if the first rename went through.
            let restore = |kept: &Path, to: &Path| {
                kept.symlink_metadata().is_ok() && fs::rename(kept, to).is_err()
            };
            let mut stranded = kept.is_some_and(|kept| restore(&kept, &item.to));
            for (item, kept) in done.into_iter().rev() {
                let _ = fs::rename(&item.to, &item.source);
                stranded |= kept.is_some_and(|kept| restore(&kept, &item.to));
            }
            return Err(FailedMove { error, stranded });
        }
        done.push((item, kept));
    }
    Ok(())
}

/// A new link can lead through one that was already in the target. The file system has the last word.
fn check_moved_links(
    target: &Path,
    made: &[PathBuf],
    moves: &[Move],
    report: &mut Report,
) -> Result<()> {
    let root = target.canonicalize()?;
    for link in made {
        let Some(item) = moves.iter().find(|m| link.starts_with(&m.from)) else {
            continue;
        };
        let rest = link.strip_prefix(&item.from).unwrap_or(Path::new(""));
        let at = if rest.as_os_str().is_empty() {
            item.to.clone()
        } else {
            item.to.join(rest)
        };
        if at.canonicalize().is_ok_and(|real| !real.starts_with(&root)) {
            fs::remove_file(&at)?;
            report.written = report.written.saturating_sub(1);
            report.skipped.push((
                link.to_string_lossy().replace('\\', "/"),
                Refusal::LinkEscape,
            ));
        }
    }
    Ok(())
}

/// Codecs report bad data as I/O errors; a full disk or a refused write stays an I/O error.
pub(crate) fn damaged(error: Error) -> Error {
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
            self.control.check()?;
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
            self.control
                .progress
                .bytes
                .fetch_add(n as u64, Ordering::Relaxed);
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
                if let Ok(link) = to.strip_prefix(self.root) {
                    self.made.push(link.to_path_buf());
                }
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
