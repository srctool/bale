// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Passwords the person chose to keep (FR-8). They live in Croft's secrets store, which is the
//! system keychain, and never in a file or a log (NFR-5).

use std::fmt::Write;
use std::sync::LazyLock;

use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use srctool_sprout::{Client, Context, RpcError};
use tokio::sync::Mutex;

/// One secret for all of them: a sprout names its secrets in the manifest, ahead of time.
const NAME: &str = "archive-passwords";
/// Windows keeps no larger secret than about this.
const LIMIT: usize = 2048;

/// `[hash of the archive's URI, password]`, the newest last.
type Kept = Vec<(String, String)>;

/// Two changes at once would each load, change and save, and one of them would be lost.
static WRITING: LazyLock<Mutex<()>> = LazyLock::new(Mutex::default);

/// The store is not told which files were opened, only their hashes.
fn key(uri: &str) -> String {
    Sha256::digest(uri.as_bytes())
        .iter()
        .fold(String::new(), |mut hex, byte| {
            let _ = write!(hex, "{byte:02x}");
            hex
        })
}

/// A store that cannot be read is a store with nothing in it: the person is asked instead.
async fn load(client: &Client) -> Kept {
    let got: Result<Value, RpcError> = client.call("secrets.get", &json!({ "name": NAME })).await;
    got.ok()
        .and_then(|v| serde_json::from_str(v["value"].as_str()?).ok())
        .unwrap_or_default()
}

/// Whether it was written. The oldest are dropped to stay within [`LIMIT`].
async fn save(client: &Client, mut kept: Kept) -> bool {
    let value = loop {
        let value = json!(kept).to_string();
        if value.len() <= LIMIT || kept.is_empty() {
            break value;
        }
        kept.remove(0);
    };
    let set: Result<Value, RpcError> = client
        .call("secrets.set", &json!({ "name": NAME, "value": value }))
        .await;
    set.is_ok()
}

pub async fn kept(client: &Client, uri: &str) -> Option<String> {
    let key = key(uri);
    let kept = load(client).await;
    kept.into_iter().find(|(k, _)| *k == key).map(|(_, p)| p)
}

/// Whether it is now kept: one too long for the store is not.
pub async fn keep(client: &Client, uri: &str, password: &str) -> bool {
    let key = key(uri);
    let _one_at_a_time = WRITING.lock().await;
    let mut kept = load(client).await;
    kept.retain(|(k, _)| *k != key);
    kept.push((key.clone(), password.to_string()));
    let fits = json!([[key, password]]).to_string().len() <= LIMIT;
    fits && save(client, kept).await
}

pub async fn forget(client: &Client, uri: &str) {
    let key = key(uri);
    let _one_at_a_time = WRITING.lock().await;
    let mut kept = load(client).await;
    let before = kept.len();
    kept.retain(|(k, _)| *k != key);
    if kept.len() != before {
        save(client, kept).await;
    }
}

/// No `Debug` anywhere near a password; this one only names the archive.
#[derive(Deserialize)]
pub struct ForgetParams {
    path: String,
}

pub async fn forget_password(ctx: Context, params: ForgetParams) -> Result<Value, RpcError> {
    forget(&ctx.client, &params.path).await;
    Ok(Value::Null)
}
