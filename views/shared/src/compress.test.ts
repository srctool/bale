// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import { compressParams, newBuilder, problem, takesPassword, updateBuilder } from "./compress.js";

const file = { uri: "croft://local/p/notes.txt", name: "notes.txt", isDir: false };
const folder = { uri: "croft://local/p/src", name: "src", isDir: true };
const start = () => newBuilder("croft://local/p/");

test("fr12 builder disables password for tar", () => {
  let builder = updateBuilder(start(), { type: "add", item: file });
  assert.equal(takesPassword("zip"), true);
  assert.equal(compressParams(builder, "pw").password, "pw");
  builder = updateBuilder(builder, { type: "format", format: "tar.gz" });
  assert.equal(takesPassword(builder.format), false);
  assert.equal(compressParams(builder, "pw").password, null);
});

test("fr12 the name follows what is added until one is typed", () => {
  let builder = updateBuilder(start(), { type: "add", item: file });
  assert.equal(compressParams(builder, "").output, "croft://local/p/notes.zip");
  builder = updateBuilder(builder, { type: "add", item: folder });
  assert.equal(builder.name, "archive");
  builder = updateBuilder(builder, { type: "name", name: "mine" });
  builder = updateBuilder(builder, { type: "remove", uri: file.uri });
  assert.equal(builder.name, "mine");
});

test("fr12 says what stops it from being made", () => {
  assert.equal(problem(start()), "noItems");
  let builder = updateBuilder(start(), { type: "add", item: folder });
  assert.equal(problem(builder), null);
  builder = updateBuilder(builder, { type: "format", format: "gz" });
  assert.equal(problem(builder), "oneFile");
  builder = updateBuilder(start(), { type: "add", item: file });
  assert.equal(problem(updateBuilder(builder, { type: "name", name: "../x" })), "badName");
});

test("fr12 an estimate for an older choice is dropped", () => {
  const first = updateBuilder(start(), { type: "add", item: file });
  const second = updateBuilder(first, { type: "leaveOut", on: false });
  const sizes = { files: 1, bytes: 1, leftOut: 0, estimatedBytes: 1 };
  const late = updateBuilder(second, {
    type: "estimated",
    generation: first.generation,
    sizes,
  });
  assert.equal(late.estimate, null);
  assert.equal(late.counting, true);
});
