// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// What Bale opens, by name. The sidecar decides the real format from the bytes.
const NAMES = /\.(zip|7z|rar|tar|gz|tgz|zst|tzst|xz|txz|bz2|tbz2)$/i;

export function isArchive(name: string): boolean {
  return NAMES.test(name);
}
