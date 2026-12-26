// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

use crate::safety::Refusal;

/// Codes follow Bale's Protocol note.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("the password is wrong or missing")]
    PasswordWrong,
    #[error("the password is wrong or missing for {0}")]
    PasswordWrongFor(String),
    #[error("unknown or unsupported archive: {0}")]
    Unsupported(String),
    #[error("the archive is damaged: {0}")]
    Damaged(String),
    #[error("refused: {0}")]
    Refused(#[from] Refusal),
    #[error("a part of the split archive is missing: {0}")]
    VolumeMissing(String),
    #[error("a file with this name already exists: {0}")]
    Exists(String),
    #[error("cancelled")]
    Cancelled,
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

impl Error {
    pub fn code(&self) -> &'static str {
        match self {
            Self::PasswordWrong | Self::PasswordWrongFor(_) => "bale-open-password-wrong",
            Self::Unsupported(_) | Self::Damaged(_) => "bale-format-unsupported",
            Self::Refused(Refusal::Ratio) => "bale-extract-ratio-exceeded",
            Self::Refused(_) => "bale-extract-path-traversal",
            Self::VolumeMissing(_) => "bale-open-volume-missing",
            Self::Exists(_) => "bale-save-exists",
            Self::Cancelled => "bale-cancelled",
            Self::Io(_) => "bale-io",
        }
    }
}

pub type Result<T> = std::result::Result<T, Error>;
