// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// One archive tab: Event → Action → State + Effect (AGENTS.md §6).
import type { Query, Row } from "@srctool/bale-shared";

export const PAGE = 200;

export type Column = "name" | "size" | "packed" | "ratio" | "modified";

export interface State {
  archiveId: string;
  dir: string;
  sort: string;
  filter: string;
  /** Goes up whenever the rows asked for change, so a late answer is dropped. */
  query: number;
  /** One slot per row; `undefined` until its page has arrived. */
  rows: (Row | undefined)[];
  /** `null` until the first answer. */
  total: number | null;
  asked: Set<number>;
  selected: Set<string>;
  anchor: number | null;
  error: string | null;
}

export type Action =
  | { type: "load" }
  | { type: "page"; query: number; from: number; entries: Row[]; total: number }
  | { type: "goTo"; dir: string }
  | { type: "sortBy"; column: Column }
  | { type: "filter"; text: string }
  | { type: "visible"; first: number; last: number }
  | { type: "select"; index: number; how: "one" | "toggle" | "range" }
  | { type: "failed"; query: number; message: string };

export type Effect = { type: "fetch"; query: number; params: Query };

export function initial(archiveId: string): State {
  return {
    archiveId,
    dir: "",
    sort: "name",
    filter: "",
    query: 0,
    rows: [],
    total: null,
    asked: new Set(),
    selected: new Set(),
    anchor: null,
    error: null,
  };
}

function fetch(state: State, page: number): Effect {
  const { archiveId, dir, sort, filter, query } = state;
  return {
    type: "fetch",
    query,
    params: { archiveId, dir, sort, filter, from: page * PAGE, count: PAGE },
  };
}

/** Starts the rows over: another folder, order or filter. */
function restart(state: State, change: Partial<State>): [State, Effect[]] {
  const next: State = {
    ...state,
    ...change,
    query: state.query + 1,
    rows: [],
    total: null,
    asked: new Set([0]),
    anchor: null,
    error: null,
  };
  return [next, [fetch(next, 0)]];
}

export function update(state: State, action: Action): [State, Effect[]] {
  switch (action.type) {
    case "load":
      return restart(state, {});
    case "goTo":
      return restart(state, { dir: action.dir, filter: "", selected: new Set() });
    case "sortBy": {
      const sort = state.sort === action.column ? `-${action.column}` : action.column;
      return restart(state, { sort });
    }
    case "filter":
      return restart(state, { filter: action.text, selected: new Set() });
    case "page": {
      if (action.query !== state.query) return [state, []];
      const rows =
        state.total === action.total
          ? state.rows.slice()
          : Array.from<Row | undefined>({ length: action.total });
      action.entries.forEach((row, i) => {
        rows[action.from + i] = row;
      });
      return [{ ...state, rows, total: action.total }, []];
    }
    case "visible": {
      if (state.total === null) return [state, []];
      const asked = new Set(state.asked);
      const effects: Effect[] = [];
      const last = Math.min(action.last, state.total - 1);
      for (let page = Math.floor(Math.max(action.first, 0) / PAGE); page * PAGE <= last; page++) {
        if (!asked.has(page)) {
          asked.add(page);
          effects.push(fetch(state, page));
        }
      }
      return effects.length ? [{ ...state, asked }, effects] : [state, []];
    }
    case "select": {
      const row = state.rows[action.index];
      if (!row) return [state, []];
      if (action.how === "range" && state.anchor !== null) {
        const [a, b] = [state.anchor, action.index].sort((x, y) => x - y) as [number, number];
        const selected = new Set<string>();
        for (const r of state.rows.slice(a, b + 1)) if (r) selected.add(r.path);
        return [{ ...state, selected }, []];
      }
      const selected = new Set(action.how === "toggle" ? state.selected : []);
      if (selected.has(row.path)) selected.delete(row.path);
      else selected.add(row.path);
      return [{ ...state, selected, anchor: action.index }, []];
    }
    case "failed":
      if (action.query !== state.query) return [state, []];
      return [{ ...state, error: action.message, total: state.total ?? 0 }, []];
  }
}
