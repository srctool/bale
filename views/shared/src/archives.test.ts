// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import { isArchive } from "./archives.js";

test("fr15 knows archive names", () => {
  for (const name of ["a.zip", "a.TAR.GZ", "a.7z", "a.rar", "a.tar.zst", "a.xz"]) {
    assert.ok(isArchive(name), name);
  }
  for (const name of ["a.txt", "zip", "a.zip.part"]) {
    assert.ok(!isArchive(name), name);
  }
});
