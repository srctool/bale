// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

/** Puts Croft's `--camo-*` tokens on the page, so it wears the field's look. */
export function applyTheme(tokens: unknown, root: { style: CSSStyleDeclaration }): void {
  if (!tokens || typeof tokens !== "object") return;
  for (const [token, value] of Object.entries(tokens)) {
    if (token.startsWith("--camo-") && typeof value === "string") {
      root.style.setProperty(token, value);
    }
  }
}
