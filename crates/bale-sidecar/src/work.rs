// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! The methods that start jobs: extract, test and compress.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use bale_core::compress::{self, Estimate, Options};
use bale_core::extract::{Answer, Conflict, Reply, Selection, extract};
use bale_core::formats::{self, Codec, EntryKind, Format};
use bale_core::safety::{Limits, Refusal};
use bale_core::test::verify;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use srctool_sprout::{Context, ErrorCode, RpcError};

use crate::jobs::{Jobs, Outcome, Reply as Answered, Skipped, Worker};
use crate::open::{Archives, Opened};
use crate::resolve::{project_of, resolve, resolve_for_change};
use crate::rpc_error::rpc_error;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtractParams {
    archive_id: String,
    paths: Option<Vec<String>>,
    target: String,
    #[serde(default)]
    overwrite: Overwrite,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "camelCase")]
enum Overwrite {
    #[default]
    Ask,
    Replace,
    KeepBoth,
    Skip,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Started {
    job_id: String,
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn is_locked(error: &bale_core::Error) -> bool {
    matches!(
        error,
        bale_core::Error::PasswordWrong | bale_core::Error::PasswordWrongFor(_)
    )
}

/// Runs `attempt` again with a new password for as long as the archive refuses the old one. One
/// that works is held for the open archive, and kept if that was asked for (FR-8).
fn unlocked<T>(
    worker: &mut Worker,
    opened: &Opened,
    mut attempt: impl FnMut(&mut Worker, Option<&str>) -> bale_core::Result<T>,
) -> bale_core::Result<T> {
    let mut password = opened.password();
    let mut answered = false;
    loop {
        match attempt(worker, password.as_deref()) {
            Err(error) if is_locked(&error) => {
                let entry = match &error {
                    bale_core::Error::PasswordWrongFor(entry) => Some(entry.clone()),
                    _ => None,
                };
                let (answer, _) = worker.ask("password", json!({ "path": entry }))?;
                if answer.is_empty() {
                    return Err(error);
                }
                password = Some(answer);
                answered = true;
            }
            other => {
                // The ratio is only looked at once the archive has opened.
                let right = matches!(
                    other,
                    Ok(_) | Err(bale_core::Error::Refused(Refusal::Ratio))
                );
                if right
                    && answered
                    && let Some(password) = password
                {
                    worker.keep_if_wanted(&opened.uri, &password);
                    opened.set_password(password);
                }
                return other;
            }
        }
    }
}

pub async fn start_extract(
    ctx: Context,
    params: ExtractParams,
    archives: Arc<Archives>,
    jobs: Arc<Jobs>,
) -> Result<Started, RpcError> {
    let opened = archives.get(&params.archive_id)?;
    let target = resolve_for_change(&ctx, &params.target).await?;
    let project = project_of(&params.target);
    let title = format!("Extracting {}", name_of(&opened.path));
    let job_id = jobs.start(ctx.client.clone(), title, project, move |worker| {
        run_extract(worker, opened, params.paths, &target, params.overwrite)
    });
    Ok(Started { job_id })
}

fn run_extract(
    worker: &mut Worker,
    opened: Opened,
    paths: Option<Vec<String>>,
    target: &Path,
    overwrite: Overwrite,
) -> bale_core::Result<Outcome> {
    let fixed = match overwrite {
        Overwrite::Ask => None,
        Overwrite::Replace => Some(Answer::Replace),
        Overwrite::KeepBoth => Some(Answer::KeepBoth),
        Overwrite::Skip => Some(Answer::Skip),
    };
    let packed = std::fs::metadata(&opened.path)?.len();
    let mut limits = Limits::default();
    loop {
        let result = unlocked(worker, &opened, |worker, password| {
            let mut reader = formats::open(&opened.path, password)?;
            let selection = paths.clone().map_or(Selection::All, Selection::Paths);
            // A stream format would be read twice to know its totals, so it goes without.
            if matches!(reader.format(), Format::Zip | Format::SevenZ | Format::Rar) {
                let entries = reader.entries()?;
                let chosen = entries.iter().filter(|e| {
                    paths.as_ref().is_none_or(|paths| {
                        paths.iter().any(|p| {
                            let p = p.trim_end_matches('/');
                            e.path == p || e.path.starts_with(&format!("{p}/"))
                        })
                    })
                });
                let (bytes, count) = chosen.fold((0_u64, 0_u64), |(bytes, count), e| {
                    (bytes.saturating_add(e.size.unwrap_or(0)), count + 1)
                });
                worker.expect(bytes, count);
                reader = formats::open(&opened.path, password)?;
            } else {
                worker.expect(0, 0);
            }
            let control = worker.control().clone();
            // Cancelling while a question is open ends the run, whatever it was answered.
            let mut ask = |conflict: &Conflict| match fixed {
                Some(answer) => Reply {
                    answer,
                    apply_to_all: true,
                },
                None => ask_overwrite(worker, conflict),
            };
            extract(
                reader.as_mut(),
                packed,
                target,
                &selection,
                &limits,
                &mut ask,
                &control,
            )
        });
        match result {
            Err(bale_core::Error::Refused(Refusal::Ratio)) if limits.max_ratio != u64::MAX => {
                let (answer, _) = worker.ask("ratio", json!({ "packedSize": packed }))?;
                if answer != "continue" {
                    return Err(bale_core::Error::Refused(Refusal::Ratio));
                }
                limits.max_ratio = u64::MAX;
            }
            other => {
                return other.map(|report| Outcome {
                    skipped: report
                        .skipped
                        .into_iter()
                        .map(|(path, why)| Skipped {
                            path,
                            reason: why.to_string(),
                        })
                        .collect(),
                    ..Outcome::default()
                });
            }
        }
    }
}

fn ask_overwrite(worker: &mut Worker, conflict: &Conflict) -> Reply {
    let about = |path: &Path| {
        let meta = path.symlink_metadata().ok();
        json!({
            "size": meta.as_ref().map(std::fs::Metadata::len),
            "modified": meta
                .and_then(|m| m.modified().ok())
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64),
        })
    };
    let detail = json!({
        "path": conflict.path,
        "existing": about(&conflict.existing),
        "incoming": about(&conflict.incoming),
    });
    match worker.ask("overwrite", detail) {
        Ok((answer, apply_to_all)) => Reply {
            answer: match answer.as_str() {
                "replace" => Answer::Replace,
                "keepBoth" => Answer::KeepBoth,
                _ => Answer::Skip,
            },
            apply_to_all,
        },
        // Cancelled: nothing has moved yet, and extract stops before it does.
        Err(_) => Reply {
            answer: Answer::Skip,
            apply_to_all: true,
        },
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TestParams {
    archive_id: String,
}

pub async fn start_test(
    ctx: Context,
    params: TestParams,
    archives: Arc<Archives>,
    jobs: Arc<Jobs>,
) -> Result<Started, RpcError> {
    let opened = archives.get(&params.archive_id)?;
    let project = project_of(&opened.uri);
    let title = format!("Testing {}", name_of(&opened.path));
    let job_id = jobs.start(ctx.client.clone(), title, project, move |worker| {
        let bad = unlocked(worker, &opened, |worker, password| {
            let mut reader = formats::open(&opened.path, password)?;
            if matches!(reader.format(), Format::Zip | Format::SevenZ | Format::Rar) {
                let entries = reader.entries()?;
                let files = entries.iter().filter(|e| e.kind == EntryKind::File);
                let bytes = files.map(|e| e.size.unwrap_or(0)).sum();
                worker.expect(bytes, entries.len() as u64);
                reader = formats::open(&opened.path, password)?;
            } else {
                worker.expect(0, 0);
            }
            verify(reader.as_mut(), worker.control())
        })?;
        Ok(Outcome {
            failed: !bad.is_empty(),
            skipped: bad
                .into_iter()
                .map(|(path, error)| Skipped {
                    path,
                    reason: error.to_string(),
                })
                .collect(),
            output: None,
        })
    });
    Ok(Started { job_id })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CompressParams {
    items: Vec<String>,
    #[serde(default = "yes")]
    leave_out_ignored: bool,
    format: String,
    level: Option<u32>,
    password: Option<String>,
    /// Not needed for an estimate.
    output: Option<String>,
}

fn yes() -> bool {
    true
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Sizes {
    files: u64,
    bytes: u64,
    left_out: u64,
    estimated_bytes: u64,
}

impl From<Estimate> for Sizes {
    fn from(e: Estimate) -> Self {
        Self {
            files: e.files,
            bytes: e.bytes,
            left_out: e.left_out,
            estimated_bytes: e.estimated_bytes,
        }
    }
}

fn format(name: &str) -> Result<Format, RpcError> {
    Ok(match name {
        "zip" => Format::Zip,
        "7z" => Format::SevenZ,
        "tar" => Format::Tar(None),
        "tar.gz" => Format::Tar(Some(Codec::Gzip)),
        "tar.bz2" => Format::Tar(Some(Codec::Bzip2)),
        "tar.xz" => Format::Tar(Some(Codec::Xz)),
        "tar.zst" => Format::Tar(Some(Codec::Zstd)),
        "gz" => Format::Single(Codec::Gzip),
        "bz2" => Format::Single(Codec::Bzip2),
        "xz" => Format::Single(Codec::Xz),
        "zst" => Format::Single(Codec::Zstd),
        _ => return Err(RpcError::new(ErrorCode::InvalidParams)),
    })
}

async fn prepare(
    ctx: &Context,
    params: &CompressParams,
) -> Result<(Vec<PathBuf>, Options, Estimate), RpcError> {
    if params.items.is_empty() {
        return Err(RpcError::new(ErrorCode::InvalidParams));
    }
    let mut items = Vec::new();
    for uri in &params.items {
        items.push(resolve(ctx, uri).await?);
    }
    let options = Options {
        format: format(&params.format)?,
        level: params.level,
        password: params.password.clone().filter(|p| !p.is_empty()),
        leave_out_ignored: params.leave_out_ignored,
    };
    let (walk, with) = (items.clone(), options.clone());
    let estimate =
        tokio::task::spawn_blocking(move || compress::estimate(&walk, &with, &Default::default()))
            .await
            .map_err(|_| RpcError::new(ErrorCode::InternalError))?
            .map_err(|e| rpc_error(&e))?;
    Ok((items, options, estimate))
}

pub async fn estimate(ctx: Context, params: CompressParams) -> Result<Sizes, RpcError> {
    let (_, _, estimate) = prepare(&ctx, &params).await?;
    Ok(estimate.into())
}

pub async fn start_compress(
    ctx: Context,
    params: CompressParams,
    jobs: Arc<Jobs>,
) -> Result<Value, RpcError> {
    let uri = params
        .output
        .clone()
        .ok_or_else(|| RpcError::new(ErrorCode::InvalidParams))?;
    let output = resolve_for_change(&ctx, &uri).await?;
    let (items, options, estimate) = prepare(&ctx, &params).await?;
    let (bytes, files) = (estimate.bytes, estimate.files);
    let title = format!("Compressing to {}", name_of(&output));
    let job_id = jobs.start(ctx.client.clone(), title, project_of(&uri), move |worker| {
        worker.expect(bytes, files);
        compress::compress(&items, &output, &options, worker.control())?;
        Ok(Outcome {
            output: Some(uri),
            ..Outcome::default()
        })
    });
    Ok(json!({ "jobId": job_id, "estimate": Sizes::from(estimate) }))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CancelParams {
    job_id: String,
}

pub async fn cancel(params: CancelParams, jobs: Arc<Jobs>) -> Result<Value, RpcError> {
    if jobs.cancel(&params.job_id) {
        Ok(Value::Null)
    } else {
        Err(RpcError::new(ErrorCode::NotFound))
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnswerParams {
    job_id: String,
    question_id: String,
    answer: String,
    #[serde(default)]
    apply_to_all: bool,
    #[serde(default)]
    remember: bool,
}

pub async fn answer(params: AnswerParams, jobs: Arc<Jobs>) -> Result<Value, RpcError> {
    let reply = Answered {
        value: params.answer,
        apply_to_all: params.apply_to_all,
        remember: params.remember,
    };
    if jobs.answer(&params.job_id, &params.question_id, reply) {
        Ok(Value::Null)
    } else {
        Err(RpcError::new(ErrorCode::NotFound))
    }
}
