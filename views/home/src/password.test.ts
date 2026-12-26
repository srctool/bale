// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import type { Summary } from "@srctool/bale-shared";

import { run } from "./effects.js";
import { initial, type State, update } from "./state.js";

const item = { name: "a.zip", uri: "croft://local/p/a.zip" };
const summary = (archiveId: string, unlocked: boolean): Summary => ({
  archiveId,
  format: "zip",
  parts: 1,
  encrypted: true,
  totalSize: 1,
  packedSize: 1,
  entries: 1,
  comment: null,
  unlocked,
  remembered: false,
});

const lockedOpen = async (password?: string) =>
  run(
    {
      request: async () => {
        throw Object.assign(new Error("the password is wrong or missing"), { code: -32012 });
      },
    },
    { type: "open", item, password },
  );

test("fr8 a locked archive asks for its password, and says when it was wrong", async () => {
  const first = await lockedOpen();
  assert.ok(first);
  const [asked] = update(initial, first);
  assert.deepEqual(asked.prompt, { item, wrong: false, replaces: undefined });
  const again = await lockedOpen("nope");
  assert.ok(again);
  assert.equal(update(asked, again)[0].prompt?.wrong, true);
});

test("fr8 the password goes to the sidecar and is not held by the view", () => {
  const asked: State = { ...initial, prompt: { item, wrong: false } };
  const [state, effects] = update(asked, { type: "submit", password: "s3cret", remember: true });
  assert.equal(state.prompt, null);
  assert.ok(!JSON.stringify(state).includes("s3cret"));
  assert.deepEqual(effects, [
    { type: "open", item, password: "s3cret", remember: true, replaces: undefined },
  ]);
});

test("fr8 unlocking an open archive keeps its tab", () => {
  let [state] = update(initial, { type: "opened", item, summary: summary("a1", false) });
  [state] = update(state, { type: "unlock", archiveId: "a1" });
  const [, effects] = update(state, { type: "submit", password: "p", remember: false });
  assert.equal(effects[0]?.type === "open" && effects[0].replaces, "a1");
  const [after, closing] = update(state, {
    type: "opened",
    item,
    summary: summary("a2", true),
    replaces: "a1",
  });
  assert.deepEqual(
    after.tabs.map((t) => t.summary.archiveId),
    ["a2"],
  );
  assert.equal(after.active, "a2");
  assert.deepEqual(closing, [{ type: "close", archiveId: "a1" }]);
});

test("fr8 forget password", () => {
  const [open] = update(initial, {
    type: "opened",
    item,
    summary: { ...summary("a1", true), remembered: true },
  });
  const [state, effects] = update(open, { type: "forget", archiveId: "a1" });
  assert.equal(state.tabs[0]?.summary.remembered, false);
  assert.deepEqual(effects, [{ type: "forget", uri: item.uri }]);
});
