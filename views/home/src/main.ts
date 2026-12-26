// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { JOB_TOPICS } from "@srctool/bale-shared";
import { connectView } from "@srctool/sprout";

import type { BaleHome } from "./home.js";
import "./home.js";
import { applyTheme } from "./theme.js";

const croft = connectView();
let home: BaleHome | undefined;
croft.onNotification("events.event", ({ topic, payload }) => {
  if (JOB_TOPICS.includes(topic)) {
    home?.event(topic, payload);
  } else if (topic === "theme.changed") {
    applyTheme((payload as { tokens?: unknown }).tokens, document.documentElement);
  }
});
const { theme } = await croft.ready;
applyTheme(theme, document.documentElement);
home = document.querySelector("bale-home") as BaleHome;
for (const topic of JOB_TOPICS) {
  await croft.request("events.subscribe", { topic });
}
await home.connect({
  request: (method, params) => croft.request(method as never, params as never),
});
