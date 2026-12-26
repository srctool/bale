// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Croft, as far as the sidecar's tests need it: framed JSON-RPC over an in-memory pipe.

#![allow(dead_code, clippy::unwrap_used)] // each test file uses its own part

use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::time::Duration;

use bale_core::formats::{Entry, Format, WriteOptions, create};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt, DuplexStream};

pub const URI: &str = "croft://local/demo/a.zip";

/// The address of a file in the folder `Host::in_folder` stands for.
pub fn uri(name: &str) -> String {
    format!("croft://local/demo/{name}")
}

pub struct Host {
    pipe: DuplexStream,
    next: u64,
    /// What `fs.localPath` answers: a file, or a refusal.
    pub path: Option<PathBuf>,
    /// The folder of project `demo`; used instead of `path` when set.
    folder: Option<PathBuf>,
    /// Every request the sidecar made, in order.
    requests: Vec<(String, Value)>,
    events: VecDeque<(String, Value)>,
    answers: Vec<Value>,
    /// Croft's secrets store, as far as the sidecar has used it.
    pub secrets: HashMap<String, String>,
    /// Every message the sidecar sent, as text.
    pub sent: Vec<String>,
}

impl Host {
    pub fn start() -> Self {
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let (read, write) = tokio::io::split(theirs);
        tokio::spawn(bale_sidecar::sprout().serve(read, write));
        Self {
            pipe: ours,
            next: 0,
            path: None,
            folder: None,
            requests: Vec::new(),
            events: VecDeque::new(),
            answers: Vec::new(),
            secrets: HashMap::new(),
            sent: Vec::new(),
        }
    }

    pub fn in_folder(folder: &Path) -> Self {
        let mut host = Self::start();
        host.folder = Some(folder.to_path_buf());
        host
    }

    async fn send(&mut self, message: &Value) {
        let body = message.to_string();
        let framed = format!("Content-Length: {}\r\n\r\n{body}", body.len());
        self.pipe.write_all(framed.as_bytes()).await.unwrap();
    }

    async fn receive(&mut self) -> Value {
        let mut head = Vec::new();
        while !head.ends_with(b"\r\n\r\n") {
            head.push(self.pipe.read_u8().await.unwrap());
        }
        let head = String::from_utf8(head).unwrap();
        let length = head
            .lines()
            .find_map(|l| l.strip_prefix("Content-Length: "))
            .unwrap();
        let mut body = vec![0; length.trim().parse().unwrap()];
        self.pipe.read_exact(&mut body).await.unwrap();
        serde_json::from_slice(&body).unwrap()
    }

    pub async fn notify(&mut self, method: &str, params: Value) {
        self.send(&json!({"jsonrpc": "2.0", "method": method, "params": params}))
            .await;
    }

    /// Reads one message and does the host's part.
    async fn step(&mut self) {
        let message = self.receive().await;
        self.sent.push(message.to_string());
        let Some(method) = message["method"].as_str().map(str::to_string) else {
            self.answers.push(message);
            return;
        };
        let Some(id) = message.get("id").cloned() else {
            return;
        };
        let params = message["params"].clone();
        self.requests.push((method.clone(), params.clone()));
        let reply = match method.as_str() {
            "fs.localPath" => {
                let asked = params["uri"].as_str().unwrap().to_string();
                let found = match &self.folder {
                    Some(folder) => asked
                        .strip_prefix("croft://local/demo/")
                        .map(|rest| folder.join(rest)),
                    None => self.path.clone(),
                };
                match found {
                    Some(p) => json!({"jsonrpc": "2.0", "id": id, "result": {"path": p}}),
                    None => json!({"jsonrpc": "2.0", "id": id,
                        "error": {"code": -32000, "message": "That address is outside this project."}}),
                }
            }
            "secrets.get" => {
                let value = self.secrets.get(params["name"].as_str().unwrap());
                json!({"jsonrpc": "2.0", "id": id, "result": {"value": value}})
            }
            "secrets.set" => {
                let name = params["name"].as_str().unwrap().to_string();
                let value = params["value"].as_str().unwrap().to_string();
                self.secrets.insert(name, value);
                json!({"jsonrpc": "2.0", "id": id, "result": null})
            }
            "streams.open" => json!({"jsonrpc": "2.0", "id": id, "result": {"streamId": "s1"}}),
            "jobs.start" => json!({"jsonrpc": "2.0", "id": id, "result": {"token": "t1"}}),
            _ => {
                if method == "events.publish" {
                    let topic = params["topic"].as_str().unwrap().to_string();
                    self.events.push_back((topic, params["payload"].clone()));
                }
                json!({"jsonrpc": "2.0", "id": id, "result": null})
            }
        };
        self.send(&reply).await;
    }

    /// The result, or the error object.
    pub async fn call(&mut self, method: &str, params: Value) -> Result<Value, Value> {
        self.next += 1;
        let id = self.next;
        self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
            .await;
        tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                if let Some(at) = self.answers.iter().position(|a| a["id"] == id) {
                    let message = self.answers.remove(at);
                    return match message.get("error") {
                        Some(error) => Err(error.clone()),
                        None => Ok(message["result"].clone()),
                    };
                }
                self.step().await;
            }
        })
        .await
        .unwrap()
    }

    /// The next `srctool.bale.job.<name>` event's payload; others on the way are dropped.
    pub async fn event(&mut self, name: &str) -> Value {
        let topic = format!("srctool.bale.job.{name}");
        tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                while let Some((got, payload)) = self.events.pop_front() {
                    if got == topic {
                        return payload;
                    }
                }
                self.step().await;
            }
        })
        .await
        .unwrap()
    }

    /// The next job event, whichever it is: its name and payload.
    pub async fn job_event(&mut self) -> (String, Value) {
        tokio::time::timeout(Duration::from_secs(60), async {
            loop {
                while let Some((topic, payload)) = self.events.pop_front() {
                    if let Some(name) = topic.strip_prefix("srctool.bale.job.") {
                        return (name.to_string(), payload);
                    }
                }
                self.step().await;
            }
        })
        .await
        .unwrap()
    }

    /// Plays the host until the sidecar has made this request.
    pub async fn until(&mut self, method: &str) {
        tokio::time::timeout(Duration::from_secs(60), async {
            while self.seen(method).is_empty() {
                self.step().await;
            }
        })
        .await
        .unwrap()
    }

    pub fn seen(&self, method: &str) -> Vec<&Value> {
        self.requests
            .iter()
            .filter(|(m, _)| m == method)
            .map(|(_, p)| p)
            .collect()
    }
}

pub fn archive(dir: &Path, name: &str, format: Format, password: Option<&str>) -> PathBuf {
    let path = dir.join(name);
    let options = WriteOptions {
        password: password.map(str::to_string),
        ..Default::default()
    };
    let mut writer = create(&path, format, &options).unwrap();
    for (entry, data) in [("a.txt", "hello"), ("b.txt", "world!")] {
        writer
            .add(&Entry::file(entry, data.len() as u64), &mut data.as_bytes())
            .unwrap();
    }
    writer.finish().unwrap();
    path
}
