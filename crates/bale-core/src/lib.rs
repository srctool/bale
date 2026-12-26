// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Bale's archive logic: formats, safety and extraction.

pub mod compress;
pub mod control;
pub mod entry;
mod error;
pub mod extract;
pub mod formats;
pub mod safety;
pub mod test;

pub use error::{Error, Result};
