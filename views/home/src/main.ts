// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { isCommand, itemOf, JOB_TOPICS } from "@srctool/bale-shared";
import { connectView } from "@srctool/sprout";

import type { BaleHome } from "./home.js";
import "./home.js";
import { applyTheme } from "./theme.js";

const croft = connectView();
const home = document.querySelector("bale-home") as BaleHome;
// Croft may hand something over while the view is still starting.
let ready = () => {};
const started = new Promise<void>((resolve) => {
  ready = resolve;
});

croft.onNotification("events.event", ({ topic, payload }) => {
  if (JOB_TOPICS.includes(topic)) {
    home.event(topic, payload);
  } else if (topic === "theme.changed") {
    applyTheme((payload as { tokens?: unknown }).tokens, document.documentElement);
  }
});
croft.onNotification("commands.execute", ({ id }) => {
  if (isCommand(id)) void started.then(() => home.command(id));
});
croft.handle("openers.handle", ({ uris }) => {
  void started.then(() => {
    for (const uri of uris) home.open(itemOf(uri));
  });
  return { handled: true };
});

const { theme } = await croft.ready;
applyTheme(theme, document.documentElement);
for (const topic of JOB_TOPICS) {
  await croft.request("events.subscribe", { topic });
}
await home.connect({
  request: (method, params) => croft.request(method as never, params as never),
});
ready();
