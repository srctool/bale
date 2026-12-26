// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// Looking through the project: Croft 0.8 has no file picker to ask (srctool/croft#315).
import type { Item } from "./compress.js";
import type { Host } from "./host.js";

/** Bale's own folders are not offered. */
const OURS = /^\.bale-(temp|staging|partial)/;

export async function projectRoot(host: Host): Promise<string | null> {
  const { project } = (await host.request("projects.active")) as { project: { id: string } | null };
  if (!project) return null;
  const { roots } = (await host.request("projects.roots", { projectId: project.id })) as {
    roots: string[];
  };
  return roots[0] ?? null;
}

/** What is in a folder: folders first, each part by name. */
export async function listFolder(host: Host, uri: string): Promise<Item[]> {
  const { entries } = (await host.request("fs.list", { uri })) as {
    entries: { name: string; uri: string; kind: string }[];
  };
  return entries
    .filter((e) => !OURS.test(e.name))
    .map(({ name, uri, kind }) => ({ name, uri, isDir: kind === "dir" }))
    .sort((a, b) => Number(b.isDir) - Number(a.isDir) || a.name.localeCompare(b.name));
}

export const parentOf = (uri: string) => uri.replace(/\/$/, "").replace(/\/[^/]*$/, "");
