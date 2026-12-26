// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import { ROW, shown } from "./window.js";

test("fr2 only the rows in view are drawn", () => {
  assert.deepEqual(shown(0, 10 * ROW, 50_000), { first: 0, end: 20 });
  assert.deepEqual(shown(1000 * ROW, 10 * ROW, 50_000), { first: 990, end: 1020 });
  assert.deepEqual(shown(0, 10 * ROW, 3), { first: 0, end: 3 });
  // Scrolled past the end of a list that just became shorter.
  assert.deepEqual(shown(1000 * ROW, 10 * ROW, 3), { first: 3, end: 3 });
});
