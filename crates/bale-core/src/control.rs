// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! How a running job is stopped and watched.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::{Error, Result};

#[derive(Debug, Default)]
pub struct Progress {
    /// Unpacked bytes handled so far.
    pub bytes: AtomicU64,
    /// Entries started so far.
    pub entries: AtomicU64,
}

/// Cloned handles share one job: set `cancel` or read `progress` from another thread.
#[derive(Debug, Default, Clone)]
pub struct Control {
    pub cancel: Arc<AtomicBool>,
    pub progress: Arc<Progress>,
}

impl Control {
    pub fn check(&self) -> Result<()> {
        if self.cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        Ok(())
    }
}
