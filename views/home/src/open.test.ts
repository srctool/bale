// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// The view's own logic against the real sidecar binary. This test plays Croft: `sprout dev
// --browser` cannot, since its fake host hands a sidecar paths that have no file behind them.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";

import type { Host } from "@srctool/bale-shared";
import { createSidecar, RpcError } from "@srctool/sprout/node";

import { run as listPage } from "./archive/effects.js";
import { list, run } from "./effects.js";
import { initial, update } from "./state.js";

const suffix = process.platform === "win32" ? ".exe" : "";
const binary = fileURLToPath(
  new URL(`../../../target/debug/bale-sidecar${suffix}`, import.meta.url),
);
// An empty ZIP: just the end-of-central-directory record.
const EMPTY_ZIP = Buffer.from([0x50, 0x4b, 0x05, 0x06, ...new Array(18).fill(0)]);
const uri = (name: string) => `croft://local/p/${name}`;

let folder: string;
let child: ReturnType<typeof spawn>;
let host: Host;

before(async () => {
  folder = await mkdtemp(join(tmpdir(), "bale-"));
  await writeFile(join(folder, "empty.zip"), EMPTY_ZIP);
  await writeFile(join(folder, "broken.zip"), "not an archive");
  child = spawn(binary, [], { stdio: ["pipe", "pipe", "inherit"] });
  const { stdout, stdin } = child;
  assert.ok(stdout && stdin);
  // The host end of the pipe is just another JSON-RPC peer.
  const sidecar = createSidecar({ input: stdout, output: stdin }).peer;
  sidecar.handle("fs.localPath", (params) => {
    const name = (params as { uri: string }).uri.slice(uri("").length);
    return { path: join(folder, name) };
  });
  host = {
    async request(method, params) {
      if (method === "projects.active") return { project: { id: "p" } };
      if (method === "projects.roots") return { roots: [uri("")] };
      if (method === "fs.list") {
        const names = ["empty.zip", "broken.zip", "notes.txt"];
        return { entries: names.map((name) => ({ name, kind: "file", uri: uri(name) })) };
      }
      if (method === "sidecar.call") {
        const call = params as { method: string; params: unknown };
        return sidecar.request(call.method as never, call.params as never);
      }
      throw new RpcError(-32601, method);
    },
  };
});

after(async () => {
  child.kill();
  await rm(folder, { recursive: true, force: true });
});

test("fr1 opens a listed archive through the sidecar", async () => {
  let [state] = update(initial, await list(host));
  assert.deepEqual(
    state.archives?.map((a) => a.name),
    ["empty.zip", "broken.zip"],
  );
  const item = state.archives?.[0];
  assert.ok(item);
  const [chosen, effects] = update(state, { type: "chosen", item });
  const action = effects[0] && (await run(host, effects[0]));
  assert.ok(action);
  [state] = update(chosen, action);
  assert.equal(state.error, null);
  const tab = state.tabs[0];
  assert.ok(tab);
  assert.equal(tab.summary.format, "zip");
  assert.equal(state.active, tab.summary.archiveId);
  const page = await listPage(host, {
    type: "fetch",
    query: 1,
    params: {
      archiveId: tab.summary.archiveId,
      dir: "",
      sort: "name",
      filter: "",
      from: 0,
      count: 200,
    },
  });
  assert.deepEqual(page, { type: "page", query: 1, from: 0, entries: [], total: 0 });
  // Choosing it again shows the tab instead of opening it twice.
  assert.deepEqual(update(state, { type: "chosen", item })[1], []);
});

test("fr1 shows why an archive cannot be read", async () => {
  const action = await run(host, {
    type: "open",
    item: { name: "broken.zip", uri: uri("broken.zip") },
  });
  assert.equal(action?.type, "failed");
});
