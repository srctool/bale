// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// What to show of one entry (FR-3): read over Croft's streams, nothing written anywhere.
import { type Host, isLocked } from "./host.js";
import type { Row } from "./list.js";

const IMAGES: Record<string, string> = {
  bmp: "image/bmp",
  gif: "image/gif",
  jpeg: "image/jpeg",
  jpg: "image/jpeg",
  png: "image/png",
  svg: "image/svg+xml",
  webp: "image/webp",
};

/** An image is shown whole or not at all; text shows its start. */
export const IMAGE_CAP = 10 * 1024 * 1024;
export const TEXT_CAP = 256 * 1024;

export type Preview =
  | { kind: "image"; type: string; data: Uint8Array<ArrayBuffer> }
  | { kind: "text"; text: string; partial: boolean }
  | { kind: "folder" | "binary" | "large" | "locked" }
  | { kind: "failed"; message: string };

export const imageType = (path: string): string | undefined =>
  IMAGES[path.slice(path.lastIndexOf(".") + 1).toLowerCase()];

async function readAll(host: Host, streamId: string): Promise<Uint8Array<ArrayBuffer>> {
  const chunks: string[] = [];
  for (;;) {
    const { data, done } = (await host.request("streams.read", {
      streamId,
      maxBytes: 1024 * 1024,
    })) as { data: string; done: boolean };
    if (data) chunks.push(atob(data));
    if (done) break;
  }
  const out = new Uint8Array(chunks.reduce((n, c) => n + c.length, 0));
  let at = 0;
  for (const chunk of chunks) {
    for (let i = 0; i < chunk.length; i++) out[at + i] = chunk.charCodeAt(i);
    at += chunk.length;
  }
  return out;
}

export async function loadPreview(host: Host, archiveId: string, row: Row): Promise<Preview> {
  if (row.isDir) return { kind: "folder" };
  const type = imageType(row.path);
  if (type && (row.size ?? 0) > IMAGE_CAP) return { kind: "large" };
  try {
    const { streamId, size } = (await host.request("sidecar.call", {
      method: "bale.entry.stream",
      params: { archiveId, path: row.path, maxBytes: type ? IMAGE_CAP : TEXT_CAP },
    })) as { streamId: string; size: number | null };
    const data = await readAll(host, streamId);
    const partial = size === null ? data.length >= TEXT_CAP : data.length < size;
    // A single compressed file only tells its size by being read.
    if (type) return partial && size !== null ? { kind: "large" } : { kind: "image", type, data };
    if (data.includes(0)) return { kind: "binary" };
    return { kind: "text", text: new TextDecoder().decode(data), partial };
  } catch (error) {
    if (isLocked(error)) return { kind: "locked" };
    return { kind: "failed", message: error instanceof Error ? error.message : String(error) };
  }
}
