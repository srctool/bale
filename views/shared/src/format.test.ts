// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import { bytes, name, ratio } from "./format.js";

test("fr2 sizes and ratios read as people write them", () => {
  assert.deepEqual(
    [bytes(0), bytes(1023), bytes(1536), bytes(20 * 1024 ** 2), bytes(null)],
    ["0 B", "1023 B", "1.5 KB", "20 MB", "—"],
  );
  assert.deepEqual([ratio(1, 4), ratio(1, 0), ratio(null, 4)], ["25%", "—", "—"]);
  assert.equal(name("a/b/c.txt"), "c.txt");
});
