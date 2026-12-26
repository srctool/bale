// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

export const en = {
  title: "Bale",
  intro: "Archives in this project",
  empty: "No archives at the top of this project.",
  noProject: "Open a project to see its archives.",
  entries: (n: number) => (n === 1 ? "1 entry" : `${n} entries`),
  locked: "locked",
  home: "Home",
  closeTab: (name: string) => `Close ${name}`,
  tabs: "Open archives",
  root: "Top",
  path: "Folder",
  filter: "Filter by name",
  columns: { name: "Name", size: "Size", packed: "Packed", ratio: "Ratio", modified: "Modified" },
  entryList: "Entries",
  emptyArchive: "This archive is empty.",
  noMatch: "Nothing here matches.",
  loading: "Reading the archive…",
  damaged: "Bale couldn't read this archive.",
  folder: "folder",
  selected: (n: number) => (n === 1 ? "1 selected" : `${n} selected`),
};
