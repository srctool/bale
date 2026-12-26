// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import type { Host } from "./host.js";
import { reviving } from "./revive.js";

/** A sidecar that knows only the ids of its current run. */
function sidecar() {
  let run = 1;
  let known = new Set<string>();
  const calls: string[] = [];
  const host: Host = {
    request: async (_, params) => {
      const call = params as { method: string; params: { archiveId?: string } };
      calls.push(call.method);
      if (call.method === "bale.open") {
        const archiveId = `a${run}-${known.size}`;
        known.add(archiveId);
        return { archiveId };
      }
      if (!known.has(call.params.archiveId ?? "")) {
        throw Object.assign(new Error("gone"), { data: { code: "bale-archive-gone" } });
      }
      return call.params.archiveId;
    },
  };
  const restart = () => {
    run += 1;
    known = new Set();
  };
  return { host, restart, calls };
}

const call = (method: string, params: object) => ({ method, params });

test("fr2 an open tab outlives the sidecar", async () => {
  const { host, restart, calls } = sidecar();
  const view = reviving(host);
  const { archiveId } = (await view.request(
    "sidecar.call",
    call("bale.open", { path: "croft://local/p/a.zip" }),
  )) as { archiveId: string };
  restart();
  calls.length = 0;
  const list = () => view.request("sidecar.call", call("bale.list", { archiveId }));
  // Two at once open it again once.
  assert.deepEqual(await Promise.all([list(), list()]), ["a2-0", "a2-0"]);
  assert.equal(calls.filter((c) => c === "bale.open").length, 1);
  assert.equal(await list(), "a2-0");
});

test("fr2 closing what the sidecar forgot is not a failure", async () => {
  const { host, restart, calls } = sidecar();
  const view = reviving(host);
  const { archiveId } = (await view.request(
    "sidecar.call",
    call("bale.open", { path: "croft://local/p/a.zip" }),
  )) as { archiveId: string };
  restart();
  calls.length = 0;
  assert.equal(await view.request("sidecar.call", call("bale.close", { archiveId })), null);
  assert.deepEqual(calls, ["bale.close"]);
});

test("fr2 a locked tab comes back with the password it was opened with", async () => {
  const { host, restart } = sidecar();
  const seen: unknown[] = [];
  const view = reviving({
    request: (method, params) => {
      seen.push(params);
      return host.request(method, params);
    },
  });
  const open = { path: "croft://local/p/a.zip", password: "test-pw", remember: true };
  const { archiveId } = (await view.request("sidecar.call", call("bale.open", open))) as {
    archiveId: string;
  };
  restart();
  await view.request("sidecar.call", call("bale.list", { archiveId }));
  assert.deepEqual(seen[2], call("bale.open", { path: open.path, password: "test-pw" }));
});
