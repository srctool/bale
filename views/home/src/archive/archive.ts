// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { bytes, date, en, type Host, name, type Row, ratio } from "@srctool/bale-shared";
import { css, html, LitElement, type PropertyValues } from "lit";

import { run } from "./effects.js";
import { type Action, type Column, initial, type State, update } from "./state.js";
import { ROW, shown } from "./window.js";

const COLUMNS: Column[] = ["name", "size", "packed", "ratio", "modified"];

export class BaleArchive extends LitElement {
  static override properties = {
    host: { attribute: false },
    archiveId: { attribute: false },
    state: { state: true },
    top: { state: true },
    height: { state: true },
  };
  static override styles = css`
    :host { display: flex; flex-direction: column; min-height: 0; flex: 1; }
    button, input { font: inherit; color: inherit; }
    button { background: none; border: 0; padding: 4px 6px; cursor: pointer; }
    .actions { display: flex; gap: 8px; padding: 0 8px; }
    .actions button { border: 1px solid var(--camo-color-outline-variant, #8884); border-radius: 4px; }
    .bar { display: flex; gap: 8px; align-items: center; justify-content: space-between; padding: 4px 8px; }
    nav { display: flex; flex-wrap: wrap; align-items: center; }
    input {
      background: var(--camo-color-surface, Canvas);
      border: 1px solid var(--camo-color-outline-variant, #8884);
      border-radius: 4px;
      padding: 4px 8px;
    }
    [role="table"] { display: flex; flex-direction: column; flex: 1; min-height: 0; }
    [role="row"] {
      display: grid;
      grid-template-columns: minmax(12em, 1fr) 7em 7em 5em 11em;
      width: 100%;
      box-sizing: border-box;
      padding: 0 8px;
      height: 26px;
      line-height: 26px;
      white-space: nowrap;
    }
    [role="cell"], [role="columnheader"] { overflow: hidden; text-overflow: ellipsis; text-align: end; }
    [role="cell"]:first-child, [role="columnheader"]:first-child { text-align: start; }
    .head { border-bottom: 1px solid var(--camo-color-outline-variant, #8884); }
    .head button { width: 100%; text-align: inherit; font-weight: 600; }
    .row[aria-selected="true"] { background: var(--camo-color-surface-container-high, #8883); }
    .row { cursor: default; user-select: none; }
    .body { flex: 1; min-height: 120px; overflow: auto; }
    .space { position: relative; }
    .slice { position: absolute; inset-inline: 0; }
    p { padding: 0 8px; }
  `;

  declare host: Host | undefined;
  declare archiveId: string;
  declare state: State;
  declare top: number;
  declare height: number;
  #size = new ResizeObserver(([entry]) => {
    this.height = entry?.contentRect.height ?? 0;
  });

  constructor() {
    super();
    this.top = 0;
    this.height = 0;
  }

  override firstUpdated(): void {
    const body = this.renderRoot.querySelector(".body");
    if (body) this.#size.observe(body);
  }

  override disconnectedCallback(): void {
    super.disconnectedCallback();
    this.#size.disconnect();
  }

  override willUpdate(changed: PropertyValues): void {
    if (changed.has("archiveId")) {
      this.state = initial(this.archiveId);
      this.#dispatch({ type: "load" });
    }
  }

  override updated(changed: PropertyValues): void {
    const before = changed.get("state") as State | undefined;
    // Another folder, order or filter starts at its first row.
    if (before && before.query !== this.state.query) {
      this.renderRoot.querySelector(".body")?.scrollTo(0, 0);
      this.top = 0;
    }
    const { first, end } = this.#window();
    // Asks for the pages behind the rows just drawn; each is asked for once.
    if (end > first) this.#dispatch({ type: "visible", first, last: end - 1 });
  }

  #window() {
    return shown(this.top, this.height, this.state.total ?? 0);
  }

  #dispatch(action: Action): void {
    const [state, effects] = update(this.state, action);
    this.state = state;
    const host = this.host;
    if (!host) return;
    for (const effect of effects) {
      void run(host, effect).then((next) => this.#dispatch(next));
    }
  }

  /** The selection, or `null` for everything. */
  get selection(): string[] | null {
    return this.state.selected.size ? [...this.state.selected] : null;
  }

  #open(row: Row): void {
    if (row.isDir) {
      this.#dispatch({ type: "goTo", dir: row.path });
      return;
    }
    this.dispatchEvent(new CustomEvent("open-entry", { detail: row }));
  }

  #click(event: MouseEvent, index: number): void {
    const how = event.shiftKey ? "range" : event.metaKey || event.ctrlKey ? "toggle" : "one";
    this.#dispatch({ type: "select", index, how });
    const row = this.state.rows[index];
    if (row && how === "one") {
      this.dispatchEvent(new CustomEvent("focus-entry", { detail: row }));
    }
  }

  #key(event: KeyboardEvent, index: number): void {
    const row = this.state.rows[index];
    if (!row) return;
    if (event.key === "Enter") this.#open(row);
    else if (event.key === " ") {
      this.#dispatch({ type: "select", index, how: "one" });
      this.dispatchEvent(new CustomEvent("focus-entry", { detail: row }));
    } else if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      const next = index + (event.key === "ArrowDown" ? 1 : -1);
      this.renderRoot.querySelector<HTMLElement>(`[data-index="${next}"]`)?.focus();
    } else return;
    event.preventDefault();
  }

  #row(row: Row | undefined, index: number) {
    if (!row) return html`<div role="row" class="row" data-index=${index}>…</div>`;
    return html`<div
      role="row"
      class="row"
      data-index=${index}
      tabindex="0"
      aria-selected=${this.state.selected.has(row.path)}
      @click=${(e: MouseEvent) => this.#click(e, index)}
      @dblclick=${() => this.#open(row)}
      @keydown=${(e: KeyboardEvent) => this.#key(e, index)}
    >
      <span role="cell">${row.isDir ? "📁" : "📄"} ${name(row.path)}${row.encrypted ? " 🔒" : ""}</span>
      <span role="cell">${bytes(row.size)}</span>
      <span role="cell">${bytes(row.packed)}</span>
      <span role="cell">${ratio(row.packed, row.size)}</span>
      <span role="cell">${date(row.modified)}</span>
    </div>`;
  }

  #path() {
    const parts = this.state.dir ? this.state.dir.split("/") : [];
    return html`<nav aria-label=${en.path}>
      <button @click=${() => this.#dispatch({ type: "goTo", dir: "" })}>${en.root}</button>
      ${parts.map(
        (part, i) =>
          html`<span aria-hidden="true">›</span
            ><button @click=${() => this.#dispatch({ type: "goTo", dir: parts.slice(0, i + 1).join("/") })}>
              ${part}
            </button>`,
      )}
    </nav>`;
  }

  #head() {
    const { sort } = this.state;
    return html`<div role="row" class="head">
      ${COLUMNS.map((column) => {
        const order = sort === column ? "ascending" : sort === `-${column}` ? "descending" : "none";
        const mark = order === "ascending" ? " ▲" : order === "descending" ? " ▼" : "";
        return html`<span role="columnheader" aria-sort=${order}>
          <button @click=${() => this.#dispatch({ type: "sortBy", column })}>
            ${en.columns[column]}${mark}
          </button>
        </span>`;
      })}
    </div>`;
  }

  override render() {
    const { total, filter, dir, rows, error, selected } = this.state;
    const { first, end } = this.#window();
    const act = (name: "extract" | "test", paths: string[] | null = null) =>
      this.dispatchEvent(new CustomEvent(name, { detail: paths }));
    return html`
      <div class="actions">
        <button @click=${() => act("extract")}>${en.extractAll}</button>
        ${
          selected.size
            ? html`<button @click=${() => act("extract", this.selection)}>
                ${en.extractSelected(selected.size)}
              </button>`
            : null
        }
        <button @click=${() => act("test")}>${en.test}</button>
      </div>
      <div class="bar">
        ${this.#path()}
        <span role="status">${selected.size ? en.selected(selected.size) : ""}</span>
        <input
          type="search"
          aria-label=${en.filter}
          placeholder=${en.filter}
          .value=${filter}
          @input=${(e: Event) =>
            this.#dispatch({ type: "filter", text: (e.target as HTMLInputElement).value })}
        />
      </div>
      ${error ? html`<p role="alert">${en.damaged} ${error}</p>` : null}
      ${total === null ? html`<p>${en.loading}</p>` : null}
      ${total === 0 && !error ? html`<p>${filter || dir ? en.noMatch : en.emptyArchive}</p>` : null}
      <div role="table" aria-label=${en.entryList} aria-rowcount=${(total ?? 0) + 1}>
        ${this.#head()}
        <div
          class="body"
          role="rowgroup"
          @scroll=${(e: Event) => {
            this.top = (e.target as HTMLElement).scrollTop;
          }}
        >
          <div class="space" style="height: ${rows.length * ROW}px">
            <div class="slice" style="top: ${first * ROW}px">
              ${rows.slice(first, end).map((row, i) => this.#row(row, first + i))}
            </div>
          </div>
        </div>
      </div>
    `;
  }
}

customElements.define("bale-archive", BaleArchive);
