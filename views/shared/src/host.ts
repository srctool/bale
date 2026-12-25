// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

/** What a view needs of the plugin API; `connectView()` gives it, and tests stand in. */
export interface Host {
  request(method: string, params?: unknown): Promise<unknown>;
}

/** `bale.open`'s result (Protocol note). */
export interface Summary {
  archiveId: string;
  format: string;
  parts: number;
  encrypted: boolean;
  totalSize: number | null;
  packedSize: number;
  entries: number;
  comment: string | null;
}

export async function openArchive(host: Host, uri: string): Promise<Summary> {
  return (await host.request("sidecar.call", {
    method: "bale.open",
    params: { path: uri },
  })) as Summary;
}
