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
  /** Locked, and the password at hand opens it. */
  unlocked: boolean;
  /** A password for this archive is kept. */
  remembered: boolean;
}

export async function openArchive(
  host: Host,
  uri: string,
  password?: string,
  remember?: boolean,
): Promise<Summary> {
  return (await host.request("sidecar.call", {
    method: "bale.open",
    params: { path: uri, password, remember },
  })) as Summary;
}

export async function forgetPassword(host: Host, uri: string): Promise<void> {
  await host.request("sidecar.call", { method: "bale.forgetPassword", params: { path: uri } });
}

/** Unpacks one entry and hands it to whichever sprout opens that kind (FR-4). */
export async function openEntry(host: Host, archiveId: string, path: string): Promise<boolean> {
  const { tempPath } = (await host.request("sidecar.call", {
    method: "bale.entry.openTemp",
    params: { archiveId, path },
  })) as { tempPath: string };
  const { opened } = (await host.request("openers.open", { uri: tempPath })) as {
    opened: boolean;
  };
  return opened;
}

/** The archive is locked and the password at hand, if any, does not open it. */
export const isLocked = (error: unknown) => (error as { code?: unknown } | null)?.code === -32012;
