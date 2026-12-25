// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// Event → Action → State + Effect (AGENTS.md §6).
import type { Summary } from "@srctool/bale-shared";

export interface Item {
  name: string;
  uri: string;
}

export interface State {
  /** `null` until the project has been read. */
  archives: Item[] | null;
  noProject: boolean;
  opened: { name: string; summary: Summary } | null;
  error: string | null;
}

export type Action =
  | { type: "listed"; archives: Item[] }
  | { type: "noProject" }
  | { type: "chosen"; item: Item }
  | { type: "opened"; name: string; summary: Summary }
  | { type: "failed"; message: string };

export type Effect = { type: "open"; item: Item } | { type: "close"; archiveId: string };

export const initial: State = { archives: null, noProject: false, opened: null, error: null };

export function update(state: State, action: Action): [State, Effect[]] {
  switch (action.type) {
    case "listed":
      return [{ ...state, archives: action.archives, noProject: false }, []];
    case "noProject":
      return [{ ...state, archives: [], noProject: true }, []];
    case "chosen": {
      const effects: Effect[] = [{ type: "open", item: action.item }];
      if (state.opened) effects.push({ type: "close", archiveId: state.opened.summary.archiveId });
      return [{ ...state, opened: null, error: null }, effects];
    }
    case "opened":
      return [{ ...state, opened: { name: action.name, summary: action.summary } }, []];
    case "failed":
      return [{ ...state, error: action.message }, []];
  }
}
