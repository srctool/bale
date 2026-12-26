// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// The Bale menu and what Croft hands over to be opened (FR-15). The ids are those of
// `sprout.toml`.
import type { Item } from "./compress.js";

export const COMMANDS = [
  "bale.newArchive",
  "bale.openArchive",
  "bale.extractAll",
  "bale.extractSelected",
  "bale.test",
  "bale.showJobs",
] as const;
export type Command = (typeof COMMANDS)[number];

export const isCommand = (id: string): id is Command =>
  (COMMANDS as readonly string[]).includes(id);

/** A handed address as something to open. */
export function itemOf(uri: string): Item {
  return { uri, name: uri.slice(uri.lastIndexOf("/") + 1), isDir: false };
}
