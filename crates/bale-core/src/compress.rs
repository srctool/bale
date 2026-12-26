// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Compressing files and folders into a new archive (FR-12).

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;

use ignore::WalkBuilder;

use crate::control::Control;
use crate::formats::{self, Entry, EntryKind, Format, WriteOptions};
use crate::{Error, Result};

/// Bale's own folders inside a project; they never go into an archive.
const TEMP: &str = ".bale-temp";
const STAGING: &str = ".bale-staging-";
const PARTIAL: &str = ".bale-partial-";

/// Extensions whose data is compressed already, for the estimate.
const PACKED: &[&str] = &[
    "7z", "avif", "br", "bz2", "docx", "gif", "gz", "heic", "jpeg", "jpg", "m4a", "mkv", "mov",
    "mp3", "mp4", "ogg", "pdf", "png", "pptx", "rar", "tgz", "webm", "webp", "woff2", "xlsx", "xz",
    "zip", "zst",
];

#[derive(Debug, Clone)]
pub struct Options {
    pub format: Format,
    pub level: Option<u32>,
    pub password: Option<String>,
    pub leave_out_ignored: bool,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Estimate {
    pub files: u64,
    pub bytes: u64,
    pub left_out: u64,
    pub estimated_bytes: u64,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Report {
    pub files: u64,
    pub bytes: u64,
    pub left_out: u64,
}

struct Source {
    path: PathBuf,
    entry: Entry,
}

/// What one walk over the items found.
struct Found {
    sources: Vec<Source>,
    files: u64,
    bytes: u64,
    left_out: u64,
}

pub fn estimate(items: &[PathBuf], options: &Options, control: &Control) -> Result<Estimate> {
    let found = gather(items, options.leave_out_ignored, None, control)?;
    let stored = matches!(options.format, Format::Tar(None));
    let estimated_bytes = found
        .sources
        .iter()
        .filter(|s| s.entry.kind == EntryKind::File)
        .map(|s| {
            let size = s.entry.size.unwrap_or(0);
            let packed = s.path.extension().is_some_and(|e| {
                PACKED.contains(&e.to_string_lossy().to_ascii_lowercase().as_str())
            });
            // A rough figure for the builder: text and code shrink to about 40%.
            if stored || packed { size } else { size * 2 / 5 }
        })
        .sum();
    Ok(Estimate {
        files: found.files,
        bytes: found.bytes,
        left_out: found.left_out,
        estimated_bytes,
    })
}

/// Writes beside `output` under a temporary name, so a failed or cancelled run leaves nothing.
pub fn compress(
    items: &[PathBuf],
    output: &Path,
    options: &Options,
    control: &Control,
) -> Result<Report> {
    control.check()?;
    if options.password.is_some() && !matches!(options.format, Format::Zip | Format::SevenZ) {
        return Err(Error::Unsupported(
            "this format cannot hold a password".into(),
        ));
    }
    let name = output
        .file_name()
        .ok_or_else(|| Error::Unsupported("the archive needs a file name".into()))?;
    let parent = match output.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    };
    let parent = parent.canonicalize()?;
    let output = parent.join(name);
    let taken = || Error::Exists(name.to_string_lossy().into_owned());
    if output.symlink_metadata().is_ok() {
        return Err(taken());
    }

    let found = gather(items, options.leave_out_ignored, Some(&output), control)?;
    if matches!(options.format, Format::Single(_))
        && !matches!(&found.sources[..], [one] if one.entry.kind == EntryKind::File)
    {
        return Err(Error::Unsupported("this format holds one file".into()));
    }

    let partial = Partial::new(&parent);
    let written = write(&found.sources, &partial.path, options, control);
    // Cancelling surfaces as whatever error the codec made of it.
    control.check()?;
    written?;
    if output.symlink_metadata().is_ok() {
        return Err(taken());
    }
    fs::rename(&partial.path, &output)?;
    Ok(Report {
        files: found.files,
        bytes: found.bytes,
        left_out: found.left_out,
    })
}

/// Removed on drop; after a successful rename there is nothing left to remove.
struct Partial {
    path: PathBuf,
}

impl Partial {
    fn new(parent: &Path) -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        Self {
            path: parent.join(format!("{PARTIAL}{}-{n}", std::process::id())),
        }
    }
}

impl Drop for Partial {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.path);
    }
}

fn write(sources: &[Source], path: &Path, options: &Options, control: &Control) -> Result<()> {
    let mut writer = formats::create(
        path,
        options.format,
        &WriteOptions {
            level: options.level,
            password: options.password.clone(),
        },
    )?;
    for source in sources {
        control.check()?;
        control.progress.entries.fetch_add(1, Ordering::Relaxed);
        if source.entry.kind == EntryKind::File {
            let mut data = Watched {
                inner: File::open(&source.path)?,
                control,
            };
            writer.add(&source.entry, &mut data)?;
        } else {
            writer.add(&source.entry, &mut io::empty())?;
        }
    }
    writer.finish()
}

/// Counts what is read and stops when the job is cancelled (NFR-4).
struct Watched<'a> {
    inner: File,
    control: &'a Control,
}

impl Read for Watched<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if self.control.check().is_err() {
            return Err(io::Error::other("cancelled"));
        }
        // Small steps, so a slow codec is asked about cancel often.
        let step = buf.len().min(64 * 1024);
        let n = self.inner.read(&mut buf[..step])?;
        self.control
            .progress
            .bytes
            .fetch_add(n as u64, Ordering::Relaxed);
        Ok(n)
    }
}

fn gather(
    items: &[PathBuf],
    leave_out: bool,
    output: Option<&Path>,
    control: &Control,
) -> Result<Found> {
    let mut found = Found {
        sources: Vec::new(),
        files: 0,
        bytes: 0,
        left_out: 0,
    };
    let mut roots = HashSet::new();
    for item in items {
        // A link given as an item is stored as a link, so only its folder is resolved.
        let meta = item.symlink_metadata()?;
        let root = if meta.file_type().is_symlink() {
            match (item.parent(), item.file_name()) {
                (Some(dir), Some(name)) => dir.canonicalize()?.join(name),
                _ => item.clone(),
            }
        } else {
            item.canonicalize()?
        };
        let name = root
            .file_name()
            .ok_or_else(|| Error::Unsupported("a whole drive cannot be compressed".into()))?
            .to_string_lossy()
            .into_owned();
        let name = unused(&name, &mut roots);

        for step in walk(&root, leave_out) {
            control.check()?;
            let step = step.map_err(|e| Error::Io(io::Error::other(e)))?;
            let path = step.path();
            if output == Some(path) {
                continue;
            }
            let Ok(rest) = path.strip_prefix(&root) else {
                continue;
            };
            let mut inside = name.clone();
            for part in rest.components() {
                inside.push('/');
                inside.push_str(&part.as_os_str().to_string_lossy());
            }
            let meta = path.symlink_metadata()?;
            let kind = meta.file_type();
            let mut entry = if kind.is_dir() {
                Entry::dir(&inside)
            } else if kind.is_symlink() {
                let target = fs::read_link(path)?.to_string_lossy().replace('\\', "/");
                Entry::symlink(&inside, &target)
            } else if kind.is_file() {
                Entry::file(&inside, meta.len())
            } else {
                // Sockets and pipes hold no data, and opening a pipe would wait forever.
                continue;
            };
            entry.modified = meta.modified().ok();
            entry.mode = mode(&meta);
            if entry.kind != EntryKind::Dir {
                found.files += 1;
                found.bytes += entry.size.unwrap_or(0);
            }
            found.sources.push(Source {
                path: path.to_path_buf(),
                entry,
            });
        }

        if leave_out {
            let mut all = 0;
            for step in walk(&root, false) {
                control.check()?;
                let step = step.map_err(|e| Error::Io(io::Error::other(e)))?;
                let counts = step
                    .file_type()
                    .is_some_and(|t| t.is_file() || t.is_symlink());
                if counts && output != Some(step.path()) {
                    all += 1;
                }
            }
            found.left_out += all;
        }
    }
    if leave_out {
        found.left_out = found.left_out.saturating_sub(found.files);
    }
    Ok(found)
}

fn walk(root: &Path, leave_out: bool) -> ignore::Walk {
    let mut builder = WalkBuilder::new(root);
    builder
        // Hidden files are part of a project; only ignore rules leave things out.
        .hidden(false)
        .ignore(leave_out)
        .git_ignore(leave_out)
        .git_exclude(leave_out)
        // A person's own global rules would make the same folder pack differently per machine.
        .git_global(false)
        .require_git(false)
        .parents(leave_out)
        .follow_links(false)
        .sort_by_file_name(|a, b| a.cmp(b))
        .filter_entry(|e| {
            let name = e.file_name().to_string_lossy();
            e.depth() == 0
                || !(name == TEMP || name.starts_with(STAGING) || name.starts_with(PARTIAL))
        });
    builder.build()
}

/// Two items may share a name; the reader would merge them, so the later one is renamed.
fn unused(name: &str, taken: &mut HashSet<String>) -> String {
    let (stem, extension) = match name.rfind('.') {
        Some(dot) if dot > 0 => name.split_at(dot),
        _ => (name, ""),
    };
    let mut candidate = name.to_string();
    let mut n = 1;
    // Lower case, because the target of an extraction may not tell names apart by case.
    while !taken.insert(candidate.to_lowercase()) {
        n += 1;
        candidate = format!("{stem} ({n}){extension}");
    }
    candidate
}

#[cfg(unix)]
fn mode(meta: &fs::Metadata) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    Some(meta.permissions().mode() & 0o7777)
}

#[cfg(not(unix))]
fn mode(_meta: &fs::Metadata) -> Option<u32> {
    None
}
