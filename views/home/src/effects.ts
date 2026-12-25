// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { type Host, isArchive, openArchive } from "@srctool/bale-shared";

import type { Action, Effect } from "./state.js";

const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/** The archives at the top of the active project. M1-11 adds browsing folders. */
export async function list(host: Host): Promise<Action> {
  try {
    const { project } = (await host.request("projects.active")) as {
      project: { id: string } | null;
    };
    if (!project) return { type: "noProject" };
    const { roots } = (await host.request("projects.roots", { projectId: project.id })) as {
      roots: string[];
    };
    const { entries } = (await host.request("fs.list", { uri: roots[0] })) as {
      entries: { name: string; uri: string; kind: string }[];
    };
    const archives = entries
      .filter((e) => e.kind === "file" && isArchive(e.name))
      .map(({ name, uri }) => ({ name, uri }));
    return { type: "listed", archives };
  } catch (error) {
    return { type: "failed", message: message(error) };
  }
}

export async function run(host: Host, effect: Effect): Promise<Action | null> {
  try {
    if (effect.type === "close") {
      await host.request("sidecar.call", {
        method: "bale.close",
        params: { archiveId: effect.archiveId },
      });
      return null;
    }
    const summary = await openArchive(host, effect.item.uri);
    return { type: "opened", name: effect.item.name, summary };
  } catch (error) {
    return { type: "failed", message: message(error) };
  }
}
