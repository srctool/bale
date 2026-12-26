// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import type { Host } from "./host.js";
import type { Row } from "./list.js";
import { IMAGE_CAP, loadPreview } from "./preview.js";

const row = (path: string, size: number, isDir = false): Row => ({
  path,
  isDir,
  size,
  packed: size,
  modified: null,
  encrypted: false,
});

/** A sidecar that streams `content`, one byte a read. */
function host(content: string, size = content.length): Host {
  const left = [...content];
  return {
    request: async (method) => {
      if (method === "sidecar.call") return { streamId: "s1", size };
      const next = left.shift();
      return next === undefined ? { data: "", done: true } : { data: btoa(next), done: false };
    },
  };
}

test("fr3 text is read to the end of the stream", async () => {
  assert.deepEqual(await loadPreview(host("hi!"), "a1", row("a.txt", 3)), {
    kind: "text",
    text: "hi!",
    partial: false,
  });
});

test("fr3 a part of a longer file says so", async () => {
  const preview = await loadPreview(host("he", 5), "a1", row("a.txt", 5));
  assert.equal(preview.kind === "text" && preview.partial, true);
});

test("fr3 images, binary files, folders and large images", async () => {
  const image = await loadPreview(host("xy"), "a1", row("p.PNG", 2));
  assert.equal(image.kind === "image" && image.type, "image/png");
  assert.equal((await loadPreview(host("a\0b"), "a1", row("a.bin", 3))).kind, "binary");
  assert.equal((await loadPreview(host(""), "a1", row("d", 0, true))).kind, "folder");
  const large = row("p.png", IMAGE_CAP + 1);
  assert.equal((await loadPreview(host(""), "a1", large)).kind, "large");
});

test("fr8 a locked entry says it is locked", async () => {
  const locked: Host = {
    request: async () => {
      throw Object.assign(new Error("locked"), { code: -32012 });
    },
  };
  assert.equal((await loadPreview(locked, "a1", row("a.txt", 1))).kind, "locked");
});
