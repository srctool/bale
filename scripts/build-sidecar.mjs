// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// Builds the sidecar for this computer and puts it where `sprout.toml` looks for it.
import { execFileSync } from "node:child_process";
import { copyFileSync, mkdirSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const run = (command, args) => execFileSync(command, args, { cwd: root, encoding: "utf8" });

execFileSync("cargo", ["build", "--release", "--locked", "-p", "bale-sidecar"], {
  cwd: root,
  stdio: "inherit",
});
const target = /^host: (.+)$/m.exec(run("rustc", ["-vV"]))[1].trim();
const built = JSON.parse(run("cargo", ["metadata", "--no-deps", "--format-version=1"]));
const name = `bale-sidecar${process.platform === "win32" ? ".exe" : ""}`;
const into = join(root, "sidecar", target);
mkdirSync(into, { recursive: true });
copyFileSync(join(built.target_directory, "release", name), join(into, name));
