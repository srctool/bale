// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#![allow(clippy::unwrap_used)] // helpers outside #[test] count as library code to clippy

use std::path::{Path, PathBuf};

use bale_core::safety::{Limits, Refusal, check_ratio, safe_link, safe_path};

#[test]
fn fr16_refuses_parent_paths() {
    for p in ["../x", "a/../../x", "..\\x", "a\\..\\..\\x", "a/.."] {
        assert_eq!(safe_path(p), Err(Refusal::Parent), "{p}");
    }
}

#[test]
fn fr16_refuses_absolute_and_drive_paths() {
    for p in ["/etc/x", "\\x", "\\\\server\\share"] {
        assert_eq!(safe_path(p), Err(Refusal::Absolute), "{p}");
    }
    for p in ["C:\\x", "C:x", "c:/x"] {
        assert_eq!(safe_path(p), Err(Refusal::Drive), "{p}");
    }
}

#[test]
fn fr16_refuses_device_and_bad_names() {
    for p in ["CON", "a/nul.txt", "COM1", "lpt9.log", "aux .txt"] {
        assert_eq!(safe_path(p), Err(Refusal::DeviceName), "{p}");
    }
    for p in ["x.", "x ", "a/b./c", "a\0b", "", ".", "file:stream"] {
        assert_eq!(safe_path(p), Err(Refusal::BadName), "{p:?}");
    }
}

#[test]
fn fr16_accepts_and_normalizes_ordinary_names() {
    assert_eq!(safe_path("./a//b/"), Ok(PathBuf::from("a/b")));
    assert_eq!(safe_path("dir\\file"), Ok(PathBuf::from("dir/file")));
    for p in [
        "catatan/ünï 漢.txt",
        ".hidden",
        "console.log",
        "com10",
        "...",
    ] {
        // "..." ends with a dot, which Windows drops.
        let expected = if p == "..." {
            Err(Refusal::BadName)
        } else {
            Ok(PathBuf::from(p))
        };
        assert_eq!(safe_path(p), expected, "{p}");
    }
}

#[test]
fn fr16_link_must_stay_inside() {
    assert_eq!(safe_link(Path::new("a/l"), "b"), Ok(()));
    assert_eq!(safe_link(Path::new("a/l"), "../b"), Ok(()));
    for t in ["../../x", "/etc/passwd", "C:\\x", "..\\..\\x", "b/../../.."] {
        assert_eq!(
            safe_link(Path::new("a/l"), t),
            Err(Refusal::LinkEscape),
            "{t}"
        );
    }
}

#[test]
fn fr16_ratio_above_100_is_refused() {
    let limits = Limits {
        ratio_floor: 0,
        ..Limits::default()
    };
    assert_eq!(check_ratio(100, 1, &limits), Ok(()));
    assert_eq!(check_ratio(101, 1, &limits), Err(Refusal::Ratio));
    assert_eq!(check_ratio(1, 0, &limits), Err(Refusal::Ratio));
    assert_eq!(check_ratio(0, 0, &limits), Ok(()));
    let capped = Limits {
        max_bytes: Some(10),
        ..Limits::default()
    };
    assert_eq!(check_ratio(11, 11, &capped), Err(Refusal::Ratio));
}

#[test]
fn fr16_the_ratio_does_not_matter_for_little_data() {
    let limits = Limits::default();
    assert_eq!(check_ratio(1 << 20, 1, &limits), Ok(()));
    assert_eq!(check_ratio((1 << 20) + 1, 1, &limits), Err(Refusal::Ratio));
}
