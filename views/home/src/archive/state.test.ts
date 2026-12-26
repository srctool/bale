// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import type { Row } from "@srctool/bale-shared";

import { initial, PAGE, type State, update } from "./state.js";

const row = (path: string): Row => ({
  path,
  isDir: false,
  size: 1,
  packed: 1,
  modified: null,
  encrypted: false,
});

const loaded = (total: number): State => {
  const [state] = update(initial("a1"), { type: "load" });
  const entries = Array.from({ length: Math.min(total, PAGE) }, (_, i) => row(`f${i}`));
  return update(state, { type: "page", query: state.query, from: 0, entries, total })[0];
};

test("fr2 a column sorts up, then down", () => {
  const [bySize, effects] = update(loaded(3), { type: "sortBy", column: "size" });
  assert.equal(bySize.sort, "size");
  assert.equal(effects[0]?.params.sort, "size");
  assert.equal(update(bySize, { type: "sortBy", column: "size" })[0].sort, "-size");
});

test("fr2 a late answer for an old filter is dropped", () => {
  const [filtered] = update(loaded(3), { type: "filter", text: "x" });
  const [after] = update(filtered, {
    type: "page",
    query: filtered.query - 1,
    from: 0,
    entries: [row("old")],
    total: 1,
  });
  assert.equal(after.total, null);
});

test("fr2 only the pages in view are asked for, once", () => {
  const state = loaded(50_000);
  const [next, effects] = update(state, { type: "visible", first: 390, last: 420 });
  assert.deepEqual(
    effects.map((e) => e.params.from),
    [PAGE, 2 * PAGE],
  );
  assert.equal(update(next, { type: "visible", first: 390, last: 420 })[1].length, 0);
  assert.equal(state.rows.length, 50_000);
});

test("fr5 rows are selected one, by toggle and by range", () => {
  const select = (state: State, index: number, how: "one" | "toggle" | "range") =>
    update(state, { type: "select", index, how })[0];
  let state = select(loaded(5), 1, "one");
  state = select(state, 3, "range");
  assert.deepEqual([...state.selected], ["f1", "f2", "f3"]);
  state = select(state, 2, "toggle");
  assert.deepEqual([...state.selected], ["f1", "f3"]);
  assert.deepEqual([...select(state, 0, "one").selected], ["f0"]);
});
