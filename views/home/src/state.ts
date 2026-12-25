// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// Event → Action → State + Effect (AGENTS.md §6).
import type { Summary } from "@srctool/bale-shared";

export interface Item {
  name: string;
  uri: string;
}

export interface Tab {
  name: string;
  uri: string;
  summary: Summary;
}

export interface State {
  /** `null` until the project has been read. */
  archives: Item[] | null;
  noProject: boolean;
  tabs: Tab[];
  /** The open archive shown, by id; `null` is Home. */
  active: string | null;
  opening: string | null;
  error: string | null;
}

export type Action =
  | { type: "listed"; archives: Item[] }
  | { type: "noProject" }
  | { type: "chosen"; item: Item }
  | { type: "opened"; item: Item; summary: Summary }
  | { type: "show"; archiveId: string | null }
  | { type: "closed"; archiveId: string }
  | { type: "failed"; message: string };

export type Effect = { type: "open"; item: Item } | { type: "close"; archiveId: string };

export const initial: State = {
  archives: null,
  noProject: false,
  tabs: [],
  active: null,
  opening: null,
  error: null,
};

export function update(state: State, action: Action): [State, Effect[]] {
  switch (action.type) {
    case "listed":
      return [{ ...state, archives: action.archives, noProject: false }, []];
    case "noProject":
      return [{ ...state, archives: [], noProject: true }, []];
    case "chosen": {
      const open = state.tabs.find((t) => t.uri === action.item.uri);
      if (open) return [{ ...state, active: open.summary.archiveId, error: null }, []];
      // A second click while it is still being read would open it twice.
      if (state.opening === action.item.uri) return [state, []];
      return [
        { ...state, opening: action.item.uri, error: null },
        [{ type: "open", item: action.item }],
      ];
    }
    case "opened": {
      const { name, uri } = action.item;
      const tab: Tab = { name, uri, summary: action.summary };
      return [
        { ...state, tabs: [...state.tabs, tab], active: action.summary.archiveId, opening: null },
        [],
      ];
    }
    case "show":
      return [{ ...state, active: action.archiveId }, []];
    case "closed": {
      const tabs = state.tabs.filter((t) => t.summary.archiveId !== action.archiveId);
      const active = state.active === action.archiveId ? null : state.active;
      return [{ ...state, tabs, active }, [{ type: "close", archiveId: action.archiveId }]];
    }
    case "failed":
      return [{ ...state, error: action.message, opening: null }, []];
  }
}
