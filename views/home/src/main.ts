// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { connectView } from "@srctool/sprout";

import type { BaleHome } from "./home.js";
import "./home.js";
import { applyTheme } from "./theme.js";

const croft = connectView();
croft.onNotification("events.event", ({ topic, payload }) => {
  if (topic === "theme.changed") {
    applyTheme((payload as { tokens?: unknown }).tokens, document.documentElement);
  }
});
const { theme } = await croft.ready;
applyTheme(theme, document.documentElement);
const home = document.querySelector("bale-home") as BaleHome;
await home.connect({
  request: (method, params) => croft.request(method as never, params as never),
});
