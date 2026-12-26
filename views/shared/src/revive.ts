// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// Croft stops an idle sidecar, and with it every open archive. A view keeps its ids: this opens
// the archive again behind them when a call finds it gone.
import type { Host } from "./host.js";

interface Call {
  method: string;
  params: { archiveId?: string; path?: string; password?: string };
}

const isGone = (error: unknown) =>
  (error as { data?: { code?: unknown } } | null)?.data?.code === "bale-archive-gone";

export function reviving(host: Host): Host {
  /** How each was opened. The password stays in this view's memory and is never stored here. */
  const opened = new Map<string, { path: string; password?: string | undefined }>();
  /** The sidecar's id for the one a view holds. */
  const current = new Map<string, string>();
  const opening = new Map<string, Promise<void>>();

  const reopen = (id: string, params: object) => {
    let running = opening.get(id);
    if (!running) {
      running = host
        .request("sidecar.call", { method: "bale.open", params })
        .then((summary) => {
          current.set(id, (summary as { archiveId: string }).archiveId);
        })
        .finally(() => opening.delete(id));
      opening.set(id, running);
    }
    return running;
  };

  return {
    async request(method, params) {
      if (method !== "sidecar.call") return host.request(method, params);
      const call = params as Call;
      const id = call.params.archiveId;
      const send = () =>
        host.request(
          method,
          id ? { ...call, params: { ...call.params, archiveId: current.get(id) ?? id } } : call,
        );
      try {
        const result = await send();
        if (call.method === "bale.open" && call.params.path) {
          const { path, password } = call.params;
          opened.set((result as { archiveId: string }).archiveId, { path, password });
        }
        return result;
      } catch (error) {
        const how = id ? opened.get(id) : undefined;
        if (!id || !how || !isGone(error)) throw error;
        // Nothing to close: it went with the sidecar.
        if (call.method === "bale.close") return null;
        await reopen(id, how);
        return send();
      }
    },
  };
}
