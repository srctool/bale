// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { css } from "lit";

/** What every dialog of Bale looks like. */
export const dialogStyles = css`
  dialog {
    color: var(--camo-color-on-surface, CanvasText);
    background: var(--camo-color-surface-container, Canvas);
    border: 1px solid var(--camo-color-outline-variant, #8884);
    border-radius: 8px;
    min-width: 24em;
    max-width: 90vw;
  }
  dialog > div { display: flex; flex-direction: column; gap: 8px; }
  button, input, select { font: inherit; padding: 4px 8px; }
  label { display: flex; gap: 8px; align-items: center; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; flex-wrap: wrap; }
  .quiet { color: var(--camo-color-on-surface-variant, GrayText); margin: 0; }
  [role="alert"] { color: var(--camo-color-error, #b3261e); margin: 0; }
`;
