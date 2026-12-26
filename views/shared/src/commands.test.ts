// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { isArchive } from "./archives.js";
import { COMMANDS, itemOf } from "./commands.js";

const manifest = readFileSync(new URL("../../../sprout.toml", import.meta.url), "utf8");
const all = (pattern: RegExp) => [...manifest.matchAll(pattern)].map((m) => m[1] ?? "");

test("fr15 every command in the manifest is one the view knows, and has a menu place", () => {
  assert.deepEqual(all(/^id = "(bale\.[A-Za-z]+)"$/gm), [...COMMANDS]);
  assert.deepEqual(all(/^command = "(bale\.[A-Za-z]+)"$/gm), [...COMMANDS]);
});

test("fr15 the opener takes what Bale calls an archive", () => {
  const line = manifest.split("\n").find((l) => l.startsWith("patterns = "));
  assert.ok(line);
  const patterns = JSON.parse(line.slice("patterns = ".length)) as string[];
  assert.ok(patterns.length > 0);
  for (const pattern of patterns) assert.ok(isArchive(pattern.replace("*", "a")), pattern);
});

test("fr15 a handed address is named after its file", () => {
  assert.deepEqual(itemOf("croft://local/p/dir/a b.tar.gz"), {
    uri: "croft://local/p/dir/a b.tar.gz",
    name: "a b.tar.gz",
    isDir: false,
  });
});
