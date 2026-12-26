// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! `bale.entry.stream`: one entry to the preview, over Croft's streams (FR-3).

use std::sync::Arc;

use bale_core::entry::read_entry;
use bale_core::formats;
use base64::Engine;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use srctool_sprout::{Client, Context, ErrorCode, RpcError};

use crate::open::Archives;
use crate::rpc_error::rpc_error;

/// What a preview gets unless it asks for less; more would be for opening, not previewing.
const MOST: u64 = 16 * 1024 * 1024;
const CHUNK: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StreamParams {
    archive_id: String,
    path: String,
    max_bytes: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Stream {
    stream_id: String,
    /// The whole entry's, so a part can be told from all of it.
    size: Option<u64>,
}

pub async fn stream(
    ctx: Context,
    params: StreamParams,
    archives: Arc<Archives>,
) -> Result<Stream, RpcError> {
    let opened = archives.get(&params.archive_id)?;
    let max = params.max_bytes.unwrap_or(MOST).min(MOST);
    // Read before the stream is opened, so a locked or damaged entry is this call's error.
    let part = tokio::task::spawn_blocking(move || {
        let mut reader = formats::open(&opened.path, opened.password().as_deref())?;
        read_entry(reader.as_mut(), &params.path, max)
    })
    .await
    .map_err(|_| RpcError::new(ErrorCode::InternalError))?
    .map_err(|e| rpc_error(&e))?
    .ok_or_else(|| RpcError::new(ErrorCode::NotFound))?;
    let got: Value = ctx
        .client
        .call("streams.open", &json!({ "kind": "bale-preview" }))
        .await?;
    let stream_id = got["streamId"]
        .as_str()
        .ok_or_else(|| RpcError::new(ErrorCode::InternalError))?
        .to_string();
    // Written after answering: the host holds little, and the view reads once it has the id.
    tokio::spawn(write(ctx.client.clone(), stream_id.clone(), part.data));
    Ok(Stream {
        stream_id,
        size: part.size,
    })
}

async fn write(client: Client, stream_id: String, data: Vec<u8>) {
    for chunk in data.chunks(CHUNK) {
        let params = json!({ "streamId": stream_id, "data": BASE64.encode(chunk) });
        // A view that has gone away stops reading, and the host then refuses the write.
        let written: Result<Value, RpcError> = client.call("streams.write", &params).await;
        if written.is_err() {
            break;
        }
    }
    let _: Result<Value, RpcError> = client
        .call("streams.close", &json!({ "streamId": stream_id }))
        .await;
}
