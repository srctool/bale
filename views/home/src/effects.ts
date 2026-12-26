// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import {
  en,
  forgetPassword,
  type Host,
  isArchive,
  isLocked,
  openArchive,
  openEntry,
} from "@srctool/bale-shared";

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
    if (effect.type === "forget") {
      await forgetPassword(host, effect.uri);
      return null;
    }
    if (effect.type === "openEntry") {
      const { archiveId, path } = effect;
      try {
        const opened = await openEntry(host, archiveId, path);
        return opened ? { type: "done" } : { type: "failed", message: en.noOpener };
      } catch (error) {
        if (!isLocked(error)) throw error;
        return { type: "unlock", archiveId };
      }
    }
    const { item, password, remember, replaces } = effect;
    try {
      const summary = await openArchive(host, item.uri, password, remember);
      // A kept password that no longer works leaves the archive open but locked.
      return { type: "opened", item, summary, replaces };
    } catch (error) {
      if (!isLocked(error)) throw error;
      return { type: "locked", item, wrong: password !== undefined, replaces };
    }
  } catch (error) {
    return { type: "failed", message: message(error) };
  }
}
