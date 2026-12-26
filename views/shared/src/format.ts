// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

const UNITS = ["B", "KB", "MB", "GB", "TB"];

export function bytes(n: number | null): string {
  if (n === null) return "—";
  let value = n;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return `${unit === 0 ? value : value.toFixed(value < 10 ? 1 : 0)} ${UNITS[unit]}`;
}

/** Packed as a share of the unpacked size. */
export function ratio(packed: number | null, size: number | null): string {
  if (packed === null || size === null || size === 0) return "—";
  return `${Math.round((packed / size) * 100)}%`;
}

export function date(millis: number | null): string {
  if (millis === null) return "—";
  const d = new Date(millis);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}`;
}

export const name = (path: string): string => path.slice(path.lastIndexOf("/") + 1);
