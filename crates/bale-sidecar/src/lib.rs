// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! The Bale sidecar: the Protocol note over JSON-RPC. Params are never logged, since some
//! carry passwords (NFR-5).

mod entry;
mod jobs;
mod list;
mod open;
mod passwords;
mod resolve;
mod rpc_error;
mod temp;
mod work;

use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;
use srctool_sprout::{Context, Sprout};

pub use crate::jobs::Jobs;
use crate::open::{Archives, CloseParams, OpenParams};

#[derive(Deserialize)]
struct Token {
    token: String,
}

#[derive(Deserialize)]
struct Event {
    topic: String,
    payload: Value,
}

pub fn sprout() -> Sprout {
    sprout_with(Arc::default())
}

/// `jobs` is the caller's, so it can stop them before the process ends.
pub fn sprout_with(jobs: Arc<Jobs>) -> Sprout {
    let archives = Arc::new(Archives::default());
    let temps = Arc::new(temp::Temps::default());

    // Every handler needs its own handles to what they share.
    macro_rules! share {
        (|$ctx:ident, $params:ident : $type:ty, $($name:ident),*| $body:expr) => {{
            $(let $name = Arc::clone(&$name);)*
            move |$ctx: Context, $params: $type| {
                $(let $name = Arc::clone(&$name);)*
                $body
            }
        }};
    }

    Sprout::new()
        .method(
            "bale.open",
            share!(|ctx, p: OpenParams, archives| open::open(ctx, p, archives)),
        )
        .method(
            "bale.close",
            share!(|_c, p: CloseParams, archives| open::close(p, archives)),
        )
        .method(
            "bale.forgetPassword",
            |ctx: Context, p: passwords::ForgetParams| passwords::forget_password(ctx, p),
        )
        .method(
            "bale.list",
            share!(|_c, p: list::ListParams, archives| list::list(p, archives)),
        )
        .method(
            "bale.entry.stream",
            share!(|ctx, p: entry::StreamParams, archives| entry::stream(ctx, p, archives)),
        )
        .method(
            "bale.entry.openTemp",
            share!(
                |ctx, p: temp::OpenTempParams, archives, temps| temp::open_temp(
                    ctx, p, archives, temps
                )
            ),
        )
        .method(
            "bale.extract",
            share!(
                |ctx, p: work::ExtractParams, archives, jobs| work::start_extract(
                    ctx, p, archives, jobs
                )
            ),
        )
        .method(
            "bale.test",
            share!(|ctx, p: work::TestParams, archives, jobs| work::start_test(
                ctx, p, archives, jobs
            )),
        )
        .method(
            "bale.compress",
            share!(|ctx, p: work::CompressParams, jobs| work::start_compress(ctx, p, jobs)),
        )
        .method("bale.estimate", |ctx: Context, p: work::CompressParams| {
            work::estimate(ctx, p)
        })
        .method(
            "bale.job.cancel",
            share!(|_c, p: work::CancelParams, jobs| work::cancel(p, jobs)),
        )
        .method(
            "bale.job.answer",
            share!(|_c, p: work::AnswerParams, jobs| work::answer(p, jobs)),
        )
        .notification(
            "jobs.cancel",
            share!(|_c, p: Token, jobs| async move { jobs.cancel_token(&p.token) }),
        )
        .notification(
            "events.event",
            share!(|_c, p: Event, jobs| async move {
                let Some(id) = p.payload["id"].as_str() else {
                    return;
                };
                match p.topic.as_str() {
                    "project.closed" => jobs.cancel_project(id),
                    "project.activated" => jobs.cancel_others(id),
                    _ => {}
                }
            }),
        )
        .on_initialized(move |ctx: Context| {
            let temps = Arc::clone(&temps);
            async move {
                temp::clear_active(&ctx, &temps).await;
                for topic in ["project.closed", "project.activated"] {
                    let params = serde_json::json!({ "topic": topic });
                    let _: Result<Value, _> = ctx.client.call("events.subscribe", &params).await;
                }
            }
        })
}
