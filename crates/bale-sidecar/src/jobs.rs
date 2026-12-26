// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

//! Background jobs (FR-14): progress, questions, cancel. Each one is mirrored to Croft's `jobs`
//! API for the status bar and told to the views as `srctool.bale.job.*` events.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use bale_core::control::Control;
use serde::Serialize;
use serde_json::{Value, json};
use srctool_sprout::{Client, ErrorCode, RpcError};
use tokio::sync::Semaphore;

use crate::rpc_error::rpc_error;

pub const TOPIC: &str = "srctool.bale.job";
const TICK: Duration = Duration::from_millis(200);
/// Croft stops a sidecar that has said nothing for five minutes, and a job waiting for an answer
/// would go with it.
const BEAT: Duration = Duration::from_secs(60);

fn due(changed: bool, quiet: Duration) -> bool {
    changed || quiet >= BEAT
}
/// Jobs running at once; more wait their turn, so memory stays bounded (NFR-3).
const AT_ONCE: usize = 2;

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Jobs {
    last: AtomicU64,
    running: Mutex<HashMap<String, Arc<Job>>>,
    permits: Arc<Semaphore>,
}

impl Default for Jobs {
    fn default() -> Self {
        Self {
            last: AtomicU64::new(0),
            running: Mutex::default(),
            permits: Arc::new(Semaphore::new(AT_ONCE)),
        }
    }
}

#[derive(Default)]
struct Job {
    control: Control,
    /// The project whose files the job works on.
    project: String,
    /// Croft's name for the job in the status bar.
    token: Mutex<Option<String>>,
    total_bytes: AtomicU64,
    total_entries: AtomicU64,
    answers: Mutex<Option<Sender<Answer>>>,
}

struct Answer {
    question: u64,
    reply: Reply,
}

/// What a view answered. No `Debug`: the value may be a password (NFR-5).
pub struct Reply {
    pub value: String,
    pub apply_to_all: bool,
    /// Keep a password that proves right.
    pub remember: bool,
}

#[derive(Debug, Serialize)]
pub struct Skipped {
    pub path: String,
    pub reason: String,
}

/// How a job that ran to its end turned out.
#[derive(Debug, Default)]
pub struct Outcome {
    pub skipped: Vec<Skipped>,
    /// The URI of what was made.
    pub output: Option<String>,
    /// Set for a test that found damaged entries.
    pub failed: bool,
}

/// What the working thread can do besides its work.
pub struct Worker {
    id: String,
    job: Arc<Job>,
    client: Client,
    runtime: tokio::runtime::Handle,
    answers: Receiver<Answer>,
    asked: u64,
    remember: bool,
}

impl Worker {
    pub fn control(&self) -> &Control {
        &self.job.control
    }

    /// What the progress bar counts towards; counting starts again from zero.
    pub fn expect(&self, bytes: u64, entries: u64) {
        self.job.control.progress.bytes.store(0, Ordering::Relaxed);
        self.job
            .control
            .progress
            .entries
            .store(0, Ordering::Relaxed);
        self.job.total_bytes.store(bytes, Ordering::Relaxed);
        self.job.total_entries.store(entries, Ordering::Relaxed);
    }

    /// Asks the views and waits. Returns the answer and whether it holds for the rest.
    pub fn ask(&mut self, kind: &str, detail: Value) -> bale_core::Result<(String, bool)> {
        self.asked += 1;
        let question = json!({
            "jobId": self.id,
            "questionId": self.asked.to_string(),
            "kind": kind,
            "detail": detail,
        });
        let client = self.client.clone();
        self.runtime
            .block_on(publish(&client, "question", question));
        loop {
            self.job.control.check()?;
            match self.answers.recv_timeout(Duration::from_millis(50)) {
                Ok(a) if a.question == self.asked => {
                    self.remember = a.reply.remember;
                    return Ok((a.reply.value, a.reply.apply_to_all));
                }
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(bale_core::Error::Cancelled),
            }
        }
    }

    /// Keeps the password last answered with, if the person asked for that.
    pub fn keep_if_wanted(&self, uri: &str, password: &str) {
        if self.remember {
            self.runtime
                .block_on(crate::passwords::keep(&self.client, uri, password));
        }
    }
}

async fn publish(client: &Client, event: &str, payload: Value) {
    let params = json!({ "topic": format!("{TOPIC}.{event}"), "payload": payload });
    // A view that cannot be told is no reason to stop the work.
    let _: Result<Value, RpcError> = client.call("events.publish", &params).await;
}

impl Jobs {
    /// Starts `work` on its own thread and returns the job's id at once.
    pub fn start<F>(
        self: &Arc<Self>,
        client: Client,
        title: String,
        project: String,
        work: F,
    ) -> String
    where
        F: FnOnce(&mut Worker) -> bale_core::Result<Outcome> + Send + 'static,
    {
        let id = format!("j{}", self.last.fetch_add(1, Ordering::Relaxed) + 1);
        let (tx, rx) = channel();
        let job = Arc::new(Job {
            project,
            answers: Mutex::new(Some(tx)),
            ..Job::default()
        });
        lock(&self.running).insert(id.clone(), Arc::clone(&job));
        let worker = Worker {
            id: id.clone(),
            job,
            client,
            runtime: tokio::runtime::Handle::current(),
            answers: rx,
            asked: 0,
            remember: false,
        };
        tokio::spawn(Arc::clone(self).run(worker, title, work));
        id
    }

    async fn run<F>(self: Arc<Self>, worker: Worker, title: String, work: F)
    where
        F: FnOnce(&mut Worker) -> bale_core::Result<Outcome> + Send + 'static,
    {
        let (id, job, client) = (
            worker.id.clone(),
            Arc::clone(&worker.job),
            worker.client.clone(),
        );
        let started: Result<Value, RpcError> = client
            .call(
                "jobs.start",
                &json!({ "title": title, "cancellable": true }),
            )
            .await;
        let token = started
            .ok()
            .and_then(|v| v["token"].as_str().map(str::to_string));
        lock(&job.token).clone_from(&token);
        let ticker = tokio::spawn(tick(id.clone(), Arc::clone(&job), client.clone()));
        let permit = Arc::clone(&self.permits).acquire_owned().await;
        let result = tokio::task::spawn_blocking(move || {
            let mut worker = worker;
            worker.job.control.check()?;
            work(&mut worker)
        })
        .await;
        drop(permit);
        ticker.abort();
        lock(&self.running).remove(&id);

        let (done, error) = match result {
            Ok(Ok(outcome)) => (
                json!({
                    "jobId": id,
                    "ok": !outcome.failed,
                    "skipped": outcome.skipped,
                    "output": outcome.output,
                }),
                outcome.failed.then(|| "Damaged entries".to_string()),
            ),
            failed => {
                let error = match failed {
                    Ok(Err(e)) => rpc_error(&e),
                    _ => RpcError::new(ErrorCode::InternalError),
                };
                let message = error.message.clone();
                (
                    json!({ "jobId": id, "ok": false, "skipped": [], "output": null,
                            "error": error }),
                    Some(message),
                )
            }
        };
        if let Some(token) = token {
            let mut finish = json!({ "token": token });
            if let Some(error) = error {
                finish["error"] = Value::String(error);
            }
            let _: Result<Value, RpcError> = client.call("jobs.finish", &finish).await;
        }
        publish(&client, "done", done).await;
    }

    pub fn cancel(&self, id: &str) -> bool {
        lock(&self.running).get(id).is_some_and(|job| {
            job.control.cancel.store(true, Ordering::Relaxed);
            true
        })
    }

    /// The status bar's Cancel names a job by Croft's token.
    pub fn cancel_token(&self, token: &str) {
        self.cancel_where(|job| lock(&job.token).as_deref() == Some(token));
    }

    pub fn cancel_project(&self, project: &str) {
        self.cancel_where(|job| job.project == project);
    }

    /// A project was brought to the front: work for any other stops.
    pub fn cancel_others(&self, project: &str) {
        self.cancel_where(|job| job.project != project);
    }

    fn cancel_where(&self, hit: impl Fn(&Job) -> bool) {
        for job in lock(&self.running).values() {
            if hit(job) {
                job.control.cancel.store(true, Ordering::Relaxed);
            }
        }
    }

    /// Cancels everything and gives the threads a moment to clean up, before the process ends.
    pub async fn shut_down(&self) {
        self.cancel_where(|_| true);
        let until = Instant::now() + Duration::from_secs(2);
        while !lock(&self.running).is_empty() && Instant::now() < until {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }

    pub fn answer(&self, id: &str, question: &str, reply: Reply) -> bool {
        let running = lock(&self.running);
        let Some(job) = running.get(id) else {
            return false;
        };
        let Ok(question) = question.parse() else {
            return false;
        };
        lock(&job.answers)
            .as_ref()
            .is_some_and(|tx| tx.send(Answer { question, reply }).is_ok())
    }
}

async fn tick(id: String, job: Arc<Job>, client: Client) {
    let started = Instant::now();
    let mut last = None;
    let mut told = started;
    loop {
        tokio::time::sleep(TICK).await;
        let bytes = job.control.progress.bytes.load(Ordering::Relaxed);
        let entries = job.control.progress.entries.load(Ordering::Relaxed);
        if !due(last != Some((bytes, entries)), told.elapsed()) {
            continue;
        }
        (last, told) = (Some((bytes, entries)), Instant::now());
        let total_bytes = job.total_bytes.load(Ordering::Relaxed);
        let total_entries = job.total_entries.load(Ordering::Relaxed);
        // By bytes where the format says how many there are, else by entries.
        let (done, total) = if total_bytes > 0 {
            (bytes, total_bytes)
        } else {
            (entries, total_entries)
        };
        let fraction = (total > 0).then(|| (done as f64 / total as f64).min(1.0));
        let eta = fraction
            .filter(|f| *f > 0.01)
            .map(|f| (started.elapsed().as_millis() as f64 * (1.0 - f) / f) as u64);
        let token = lock(&job.token).clone();
        if let Some(token) = &token {
            let mut update = json!({ "token": token });
            if let Some(fraction) = fraction {
                update["fraction"] = json!(fraction);
            }
            let _: Result<Value, RpcError> = client.call("jobs.update", &update).await;
        }
        publish(
            &client,
            "progress",
            json!({
                "jobId": id,
                "token": token,
                "bytes": bytes,
                "totalBytes": total_bytes,
                "entries": entries,
                "totalEntries": total_entries,
                "etaMs": eta,
            }),
        )
        .await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fr14_a_waiting_job_is_still_heard_from() {
        assert!(due(true, Duration::ZERO));
        assert!(!due(false, Duration::from_secs(59)));
        assert!(due(false, BEAT));
        // Well inside Croft's five idle minutes.
        assert!(BEAT < Duration::from_secs(5 * 60));
    }
}
