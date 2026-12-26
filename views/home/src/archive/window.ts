// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

/** Every row is this tall, so where one is can be worked out instead of measured. */
export const ROW = 26;
/** Rows kept above and below what shows, so a quick scroll does not flash empty. */
const SPARE = 10;

/** The rows to draw, `first` up to but not including `end`. */
export function shown(scrollTop: number, height: number, total: number) {
  const first = Math.max(0, Math.min(total, Math.floor(scrollTop / ROW) - SPARE));
  const end = Math.min(total, Math.ceil((scrollTop + height) / ROW) + SPARE);
  return { first, end };
}
