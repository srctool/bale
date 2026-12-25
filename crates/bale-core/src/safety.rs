// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Rules for what an archive entry may write (FR-16). The answer is the same on every OS, so an
//! archive refused on Windows is refused on macOS and Linux too.

use std::path::{Path, PathBuf};

/// Why an entry is not written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum Refusal {
    #[error("the path climbs out with ..")]
    Parent,
    #[error("the path is absolute")]
    Absolute,
    #[error("the path names a drive")]
    Drive,
    #[error("the name is a Windows device")]
    DeviceName,
    #[error("the name cannot be used")]
    BadName,
    #[error("the link points outside the folder")]
    LinkEscape,
    #[error("the data expands far more than expected")]
    Ratio,
    #[error("links cannot be made here")]
    LinkUnsupported,
    #[error("another entry already has this name")]
    Duplicate,
    #[error("the file already there was kept")]
    Kept,
    #[error("a folder is in the way")]
    FolderInTheWay,
    #[error("Git's and Croft's own folders are not written into")]
    Guarded,
}

/// Turns an entry name into a relative path, or says why not.
pub fn safe_path(entry: &str) -> Result<PathBuf, Refusal> {
    // Both separators, so `..\x` cannot slip past on Unix.
    let entry = entry.replace('\\', "/");
    if entry.starts_with('/') {
        return Err(Refusal::Absolute);
    }
    if has_drive(&entry) {
        return Err(Refusal::Drive);
    }
    let mut path = PathBuf::new();
    for part in entry.split('/') {
        match part {
            "" | "." => {}
            ".." => return Err(Refusal::Parent),
            _ => {
                check_name(part)?;
                path.push(part);
            }
        }
    }
    if path.as_os_str().is_empty() {
        return Err(Refusal::BadName);
    }
    Ok(path)
}

/// Checks a symlink at `entry` (already safe) pointing at `target`.
pub fn safe_link(entry: &Path, target: &str) -> Result<(), Refusal> {
    let target = target.replace('\\', "/");
    if target.is_empty() || target.starts_with('/') || has_drive(&target) {
        return Err(Refusal::LinkEscape);
    }
    let mut depth = entry.components().count().saturating_sub(1);
    for part in target.split('/') {
        match part {
            "" | "." => {}
            ".." => depth = depth.checked_sub(1).ok_or(Refusal::LinkEscape)?,
            _ => depth += 1,
        }
    }
    Ok(())
}

fn has_drive(path: &str) -> bool {
    let b = path.as_bytes();
    b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':'
}

fn check_name(name: &str) -> Result<(), Refusal> {
    // ':' opens an NTFS alternate data stream; Windows drops a trailing dot or space.
    if name.contains(['\0', ':']) || name.ends_with(['.', ' ']) {
        return Err(Refusal::BadName);
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or(name)
        .trim_end()
        .to_ascii_uppercase();
    let numbered = |prefix: &str| {
        stem.strip_prefix(prefix)
            .is_some_and(|n| n.len() == 1 && matches!(n.as_bytes()[0], b'1'..=b'9'))
    };
    if matches!(stem.as_str(), "CON" | "PRN" | "AUX" | "NUL") || numbered("COM") || numbered("LPT")
    {
        return Err(Refusal::DeviceName);
    }
    Ok(())
}

/// Limits against archive bombs (FR-16).
#[derive(Debug, Clone)]
pub struct Limits {
    pub max_ratio: u64,
    pub max_bytes: Option<u64>,
    /// The ratio is not looked at until this much has come out.
    pub ratio_floor: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_ratio: 100,
            max_bytes: None,
            ratio_floor: 1 << 20,
        }
    }
}

/// `unpacked` bytes coming out of `packed` bytes on disk.
pub fn check_ratio(unpacked: u64, packed: u64, limits: &Limits) -> Result<(), Refusal> {
    let expands =
        unpacked > limits.ratio_floor && unpacked > packed.saturating_mul(limits.max_ratio);
    if expands || limits.max_bytes.is_some_and(|max| unpacked > max) {
        return Err(Refusal::Ratio);
    }
    Ok(())
}
