// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import { en, type Host } from "@srctool/bale-shared";

import { run } from "./effects.js";

const effect = { type: "openEntry", archiveId: "a1", path: "b.txt" } as const;

test("fr4 the temporary file is handed to the opener", async () => {
  const asked: [string, unknown][] = [];
  const host: Host = {
    request: async (method, params) => {
      asked.push([method, params]);
      return method === "sidecar.call"
        ? { tempPath: "croft://local/p/.bale-temp/a1/b.txt" }
        : { opened: true };
    },
  };
  assert.deepEqual(await run(host, effect), { type: "done" });
  assert.deepEqual(asked.at(-1), ["openers.open", { uri: "croft://local/p/.bale-temp/a1/b.txt" }]);
});

test("fr4 says so when nothing opens the file, and asks for a password when locked", async () => {
  const none: Host = {
    request: async (method) => (method === "sidecar.call" ? { tempPath: "x" } : { opened: false }),
  };
  assert.deepEqual(await run(none, effect), { type: "failed", message: en.noOpener });
  const locked: Host = {
    request: async () => {
      throw Object.assign(new Error("locked"), { code: -32012 });
    },
  };
  assert.deepEqual(await run(locked, effect), { type: "unlock", archiveId: "a1" });
});
