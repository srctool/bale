// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// The New archive builder (FR-12): what was chosen, and what that asks of the sidecar.
export const FORMATS = [
  "zip",
  "7z",
  "tar",
  "tar.gz",
  "tar.bz2",
  "tar.xz",
  "tar.zst",
  "gz",
  "bz2",
  "xz",
  "zst",
] as const;
export type Format = (typeof FORMATS)[number];

export const takesPassword = (format: Format) => format === "zip" || format === "7z";
/** Holds one file and no folders. */
export const isSingle = (format: Format) => ["gz", "bz2", "xz", "zst"].includes(format);

export interface Item {
  uri: string;
  name: string;
  isDir: boolean;
}

export interface Sizes {
  files: number;
  bytes: number;
  leftOut: number;
  estimatedBytes: number;
}

export interface Builder {
  items: Item[];
  leaveOut: boolean;
  format: Format;
  level: number | null;
  /** The folder the archive is saved in. */
  folder: string;
  /** Without the extension, which follows the format. */
  name: string;
  /** Whether the name was typed, and so is not to be suggested again. */
  named: boolean;
  estimate: Sizes | null;
  counting: boolean;
  /** Goes up with every change that alters the estimate. */
  generation: number;
}

export type BuilderAction =
  | { type: "add"; item: Item }
  | { type: "remove"; uri: string }
  | { type: "format"; format: Format }
  | { type: "leaveOut"; on: boolean }
  | { type: "level"; level: number | null }
  | { type: "name"; name: string }
  | { type: "folder"; uri: string }
  | { type: "estimated"; generation: number; sizes: Sizes | null };

export function newBuilder(folder: string): Builder {
  return {
    items: [],
    leaveOut: true,
    format: "zip",
    level: null,
    folder,
    name: "",
    named: false,
    estimate: null,
    counting: false,
    generation: 0,
  };
}

/** After one item, else `archive`. */
function suggest(items: Item[]): string {
  const [only, ...more] = items;
  if (!only) return "";
  if (more.length) return "archive";
  const dot = only.name.lastIndexOf(".");
  return only.isDir || dot <= 0 ? only.name : only.name.slice(0, dot);
}

/** Recounts, since what was asked about has changed. */
function recount(builder: Builder): Builder {
  return {
    ...builder,
    name: builder.named ? builder.name : suggest(builder.items),
    estimate: null,
    counting: builder.items.length > 0,
    generation: builder.generation + 1,
  };
}

export function updateBuilder(builder: Builder, action: BuilderAction): Builder {
  switch (action.type) {
    case "add":
      if (builder.items.some((i) => i.uri === action.item.uri)) return builder;
      return recount({ ...builder, items: [...builder.items, action.item] });
    case "remove":
      return recount({ ...builder, items: builder.items.filter((i) => i.uri !== action.uri) });
    case "format":
      return recount({ ...builder, format: action.format });
    case "leaveOut":
      return recount({ ...builder, leaveOut: action.on });
    case "level":
      return recount({ ...builder, level: action.level });
    case "name":
      return { ...builder, name: action.name, named: true };
    case "folder":
      return { ...builder, folder: action.uri };
    case "estimated":
      if (action.generation !== builder.generation) return builder;
      return { ...builder, estimate: action.sizes, counting: false };
  }
}

export type Problem = "noItems" | "oneFile" | "badName";

export function problem(builder: Builder): Problem | null {
  const { items, format, name } = builder;
  if (!items.length) return "noItems";
  if (isSingle(format) && (items.length > 1 || items[0]?.isDir)) return "oneFile";
  if (!name.trim() || /[/\\]/.test(name) || name === "." || name === "..") return "badName";
  return null;
}

export function compressParams(builder: Builder, password: string) {
  const { items, leaveOut, format, level, folder, name } = builder;
  return {
    items: items.map((i) => i.uri),
    leaveOutIgnored: leaveOut,
    format,
    level,
    password: takesPassword(format) && password ? password : null,
    output: `${folder.replace(/\/$/, "")}/${name.trim()}.${format}`,
  };
}
