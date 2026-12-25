// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#[tokio::main(flavor = "current_thread")]
async fn main() {
    let jobs = std::sync::Arc::new(bale_sidecar::Jobs::default());
    let ran = bale_sidecar::sprout_with(jobs.clone()).run_stdio().await;
    // A job cut off mid-way would leave its staging folder or partial file behind.
    jobs.shut_down().await;
    match ran {
        Ok(exit) => std::process::exit(exit.code()),
        Err(error) => {
            eprintln!("bale sidecar: {error}");
            std::process::exit(2);
        }
    }
}
