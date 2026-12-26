// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import type { Host } from "./host.js";

/** A row of `bale.list` (Protocol note). */
export interface Row {
  path: string;
  isDir: boolean;
  size: number | null;
  packed: number | null;
  modified: number | null;
  encrypted: boolean;
}

export interface Query {
  archiveId: string;
  dir: string;
  /** A column, with `-` in front for descending. */
  sort: string;
  filter: string;
  from: number;
  count: number;
}

export async function listEntries(
  host: Host,
  query: Query,
): Promise<{ entries: Row[]; total: number }> {
  return (await host.request("sidecar.call", { method: "bale.list", params: query })) as {
    entries: Row[];
    total: number;
  };
}
