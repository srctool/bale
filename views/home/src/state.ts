// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// Event → Action → State + Effect (AGENTS.md §6).
import type { Row, Summary } from "@srctool/bale-shared";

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
  /** Whether the New archive tab is open. */
  builder: boolean;
  /** The open archive shown, by id; `null` is Home, `NEW` the builder. */
  active: string | null;
  opening: string | null;
  /** The entry to preview, of the archive it is in. */
  focused: { archiveId: string; row: Row } | null;
  /** The password being asked for; `replaces` is the open tab it unlocks. */
  prompt: { item: Item; wrong: boolean; replaces?: string | undefined } | null;
  error: string | null;
}

export type Action =
  | { type: "listed"; archives: Item[] }
  | { type: "noProject" }
  | { type: "chosen"; item: Item }
  | { type: "opened"; item: Item; summary: Summary; replaces?: string | undefined }
  | { type: "locked"; item: Item; wrong: boolean; replaces?: string | undefined }
  | { type: "unlock"; archiveId: string }
  | { type: "submit"; password: string; remember: boolean }
  | { type: "dismiss" }
  | { type: "compose" }
  | { type: "closeBuilder" }
  | { type: "openEntry"; archiveId: string; path: string }
  | { type: "done" }
  | { type: "focus"; archiveId: string; row: Row }
  | { type: "forget"; archiveId: string }
  | { type: "show"; archiveId: string | null }
  | { type: "closed"; archiveId: string }
  | { type: "failed"; message: string };

export type Effect =
  | {
      type: "open";
      item: Item;
      password?: string | undefined;
      remember?: boolean | undefined;
      replaces?: string | undefined;
    }
  | { type: "forget"; uri: string }
  | { type: "openEntry"; archiveId: string; path: string }
  | { type: "close"; archiveId: string };

/** The builder's place in `active`; no archive id looks like it. */
export const NEW = "new";

export const initial: State = {
  archives: null,
  noProject: false,
  tabs: [],
  builder: false,
  active: null,
  opening: null,
  focused: null,
  prompt: null,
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
      const old = state.tabs.findIndex((t) => t.summary.archiveId === action.replaces);
      const tabs = old < 0 ? [...state.tabs, tab] : state.tabs.map((t, i) => (i === old ? tab : t));
      return [
        { ...state, tabs, active: action.summary.archiveId, opening: null, prompt: null },
        old < 0 || !action.replaces ? [] : [{ type: "close", archiveId: action.replaces }],
      ];
    }
    case "locked": {
      const { item, wrong, replaces } = action;
      return [{ ...state, opening: null, prompt: { item, wrong, replaces } }, []];
    }
    case "unlock": {
      const tab = state.tabs.find((t) => t.summary.archiveId === action.archiveId);
      if (!tab) return [state, []];
      const item = { name: tab.name, uri: tab.uri };
      return [{ ...state, prompt: { item, wrong: false, replaces: action.archiveId } }, []];
    }
    case "submit": {
      if (!state.prompt) return [state, []];
      const { item, replaces } = state.prompt;
      const { password, remember } = action;
      return [
        { ...state, prompt: null, opening: item.uri, error: null },
        [{ type: "open", item, password, remember, replaces }],
      ];
    }
    case "focus":
      return [{ ...state, focused: { archiveId: action.archiveId, row: action.row } }, []];
    case "openEntry": {
      const { archiveId, path } = action;
      return [{ ...state, error: null }, [{ type: "openEntry", archiveId, path }]];
    }
    case "done":
      return [state, []];
    case "compose":
      return [{ ...state, builder: true, active: NEW }, []];
    case "closeBuilder": {
      const active = state.active === NEW ? null : state.active;
      return [{ ...state, builder: false, active }, []];
    }
    case "dismiss":
      return [{ ...state, prompt: null }, []];
    case "forget": {
      const tab = state.tabs.find((t) => t.summary.archiveId === action.archiveId);
      if (!tab) return [state, []];
      const tabs = state.tabs.map((t) =>
        t === tab ? { ...t, summary: { ...t.summary, remembered: false } } : t,
      );
      return [{ ...state, tabs }, [{ type: "forget", uri: tab.uri }]];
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
