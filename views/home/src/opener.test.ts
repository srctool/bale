// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import { itemOf, type Summary } from "@srctool/bale-shared";

import { initial, update } from "./state.js";

const summary: Summary = {
  archiveId: "a1",
  format: "zip",
  parts: 1,
  encrypted: false,
  totalSize: 0,
  packedSize: 22,
  entries: 0,
  comment: null,
  unlocked: false,
  remembered: false,
};

test("fr15 handed archive opens in a tab", () => {
  const item = itemOf("croft://local/p/a.zip");
  const [opening, effects] = update(initial, { type: "chosen", item });
  assert.deepEqual(effects, [{ type: "open", item }]);
  const [open] = update(opening, { type: "opened", item, summary });
  assert.equal(open.active, "a1");
  assert.equal(open.tabs[0]?.name, "a.zip");
  // Handed over again, it is shown and not opened twice.
  assert.deepEqual(update(open, { type: "chosen", item })[1], []);
});
