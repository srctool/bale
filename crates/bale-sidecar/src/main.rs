// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

#[tokio::main(flavor = "current_thread")]
async fn main() {
    match bale_sidecar::sprout().run_stdio().await {
        Ok(exit) => std::process::exit(exit.code()),
        Err(error) => {
            eprintln!("bale sidecar: {error}");
            std::process::exit(2);
        }
    }
}
