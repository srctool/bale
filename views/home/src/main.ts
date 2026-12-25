// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { connectView } from "@srctool/sprout";

import type { BaleHome } from "./home.js";
import "./home.js";

const croft = connectView();
await croft.ready;
const home = document.querySelector("bale-home") as BaleHome;
await home.connect({
  request: (method, params) => croft.request(method as never, params as never),
});
