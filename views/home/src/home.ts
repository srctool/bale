// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { bytes, en, type Host, type Row } from "@srctool/bale-shared";
import { css, html, LitElement } from "lit";
import { repeat } from "lit/directives/repeat.js";

import "./archive/archive.js";
import "./password.js";
import "./preview.js";
import { list, run } from "./effects.js";
import { type Action, type Item, initial, type State, type Tab, update } from "./state.js";

export class BaleHome extends LitElement {
  static override properties = { state: { state: true } };
  static override styles = css`
    :host {
      display: flex;
      flex-direction: column;
      height: 100vh;
      color: var(--camo-color-on-surface, CanvasText);
      background: var(--camo-color-surface, Canvas);
    }
    button { font: inherit; color: inherit; background: none; border: 0; padding: 4px 6px; cursor: pointer; }
    button:focus-visible { outline: 2px solid var(--camo-color-primary, Highlight); }
    [role="tablist"] { display: flex; border-bottom: 1px solid var(--camo-color-outline-variant, #8884); }
    .tab { display: flex; align-items: center; border-bottom: 2px solid transparent; }
    .tab[data-active] { border-color: var(--camo-color-primary, Highlight); }
    main { padding: 16px; overflow: auto; }
    .split { display: flex; flex: 1; min-height: 0; }
    .split[hidden] { display: none; }
    bale-archive[hidden] { display: none; }
    bale-preview { width: 30%; min-width: 14em; }
    ul { list-style: none; padding: 0; }
    .about { padding: 4px 8px; color: var(--camo-color-on-surface-variant, GrayText); }
    [role="alert"] { color: var(--camo-color-error, #b3261e); padding: 0 8px; }
  `;

  declare state: State;
  #host: Host | undefined;

  constructor() {
    super();
    this.state = initial;
  }

  async connect(host: Host): Promise<void> {
    this.#host = host;
    this.#dispatch(await list(host));
  }

  #dispatch(action: Action): void {
    const [state, effects] = update(this.state, action);
    this.state = state;
    const host = this.#host;
    if (!host) return;
    for (const effect of effects) {
      void run(host, effect).then((next) => {
        if (next) this.#dispatch(next);
      });
    }
  }

  #row(item: Item) {
    return html`<li>
      <button @click=${() => this.#dispatch({ type: "chosen", item })}>${item.name}</button>
    </li>`;
  }

  #tabs() {
    const { tabs, active } = this.state;
    const tab = (id: string | null, label: string) => html`<span
      class="tab"
      ?data-active=${active === id}
    >
      <button
        role="tab"
        aria-selected=${active === id}
        @click=${() => this.#dispatch({ type: "show", archiveId: id })}
      >
        ${label}
      </button>
      ${
        id === null
          ? null
          : html`<button
              aria-label=${en.closeTab(label)}
              @click=${() => this.#dispatch({ type: "closed", archiveId: id })}
            >
              ×
            </button>`
      }
    </span>`;
    return html`<div role="tablist" aria-label=${en.tabs}>
      ${tab(null, en.home)} ${tabs.map((t) => tab(t.summary.archiveId, t.name))}
    </div>`;
  }

  #home() {
    const { archives, noProject } = this.state;
    return html`<main>
      <h1>${en.title}</h1>
      ${noProject ? html`<p>${en.noProject}</p>` : null}
      ${archives && !noProject && archives.length === 0 ? html`<p>${en.empty}</p>` : null}
      ${
        archives && archives.length > 0
          ? html`<h2>${en.intro}</h2>
              <ul>${archives.map((item) => this.#row(item))}</ul>`
          : null
      }
    </main>`;
  }

  /** What the archive is (FR-7), and what can be done about its password (FR-8). */
  #about({ summary }: Tab) {
    const { archiveId, format, parts, entries, totalSize, packedSize, comment } = summary;
    const facts = [
      format,
      en.entries(entries),
      en.sizes(bytes(totalSize), bytes(packedSize)),
      parts > 1 ? en.parts(parts) : null,
      summary.encrypted ? (summary.unlocked ? en.unlocked : en.locked) : null,
      comment,
    ];
    return html`<p class="about">
      ${facts.filter(Boolean).join(" · ")}
      ${
        summary.encrypted && !summary.unlocked
          ? html`<button @click=${() => this.#dispatch({ type: "unlock", archiveId })}>
              ${en.unlock}
            </button>`
          : null
      }
      ${
        summary.remembered
          ? html`<button @click=${() => this.#dispatch({ type: "forget", archiveId })}>
              ${en.forgetPassword}
            </button>`
          : null
      }
    </p>`;
  }

  #openEntry({ summary }: Pick<Tab, "summary">, row: Row): void {
    this.#dispatch({ type: "openEntry", archiveId: summary.archiveId, path: row.path });
  }

  #preview({ summary }: Tab) {
    const { focused } = this.state;
    const { archiveId } = summary;
    return html`<bale-preview
      .host=${this.#host}
      .archiveId=${archiveId}
      .row=${focused?.archiveId === archiveId ? focused.row : null}
      @unlock=${() => this.#dispatch({ type: "unlock", archiveId })}
      @open=${(e: CustomEvent<Row>) => this.#openEntry({ summary }, e.detail)}
    ></bale-preview>`;
  }

  #prompt() {
    const { prompt } = this.state;
    if (!prompt) return null;
    return html`<bale-password
      .name=${prompt.item.name}
      .wrong=${prompt.wrong}
      @answer=${(e: CustomEvent<{ password: string; remember: boolean }>) =>
        this.#dispatch({ type: "submit", ...e.detail })}
      @dismiss=${() => this.#dispatch({ type: "dismiss" })}
    ></bale-password>`;
  }

  override render() {
    const { tabs, active, error } = this.state;
    const shown = tabs.find((t) => t.summary.archiveId === active);
    return html`
      ${this.#tabs()}
      ${error ? html`<p role="alert">${error}</p>` : null}
      ${shown ? this.#about(shown) : this.#home()}
      ${this.#prompt()}
      <div class="split" ?hidden=${!shown}>
        ${repeat(
          tabs,
          (t) => t.summary.archiveId,
          // Kept while hidden, so a tab is where it was left.
          (t) => html`<bale-archive
            .host=${this.#host}
            .archiveId=${t.summary.archiveId}
            ?hidden=${t.summary.archiveId !== active}
            @open-entry=${(e: CustomEvent<Row>) => this.#openEntry(t, e.detail)}
            @focus-entry=${(e: CustomEvent<Row>) =>
              this.#dispatch({ type: "focus", archiveId: t.summary.archiveId, row: e.detail })}
          ></bale-archive>`,
        )}
        ${shown ? this.#preview(shown) : null}
      </div>
    `;
  }
}

customElements.define("bale-home", BaleHome);
