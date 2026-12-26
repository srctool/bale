// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { type Host, listEntries } from "@srctool/bale-shared";

import type { Action, Effect } from "./state.js";

export async function run(host: Host, effect: Effect): Promise<Action> {
  const { query, params } = effect;
  try {
    const { entries, total } = await listEntries(host, params);
    return { type: "page", query, from: params.from, entries, total };
  } catch (error) {
    return {
      type: "failed",
      query,
      message: error instanceof Error ? error.message : String(error),
    };
  }
}
