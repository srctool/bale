// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! The Bale sidecar: the Protocol note over JSON-RPC. Params are never logged, since some
//! carry passwords (NFR-5).

mod open;
mod resolve;
mod rpc_error;

use std::sync::Arc;

use srctool_sprout::{Context, Sprout};

use crate::open::{Archives, CloseParams, OpenParams};

pub fn sprout() -> Sprout {
    let archives = Arc::new(Archives::default());
    let for_close = Arc::clone(&archives);
    Sprout::new()
        .method("bale.open", move |ctx: Context, params: OpenParams| {
            open::open(ctx, params, Arc::clone(&archives))
        })
        .method("bale.close", move |_: Context, params: CloseParams| {
            open::close(params, Arc::clone(&for_close))
        })
}
