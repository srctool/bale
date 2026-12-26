// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { bytes, en, type Host } from "@srctool/bale-shared";
import { css, html, LitElement } from "lit";
import { repeat } from "lit/directives/repeat.js";

import "./archive/archive.js";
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
    bale-archive[hidden] { display: none; }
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

  #about({ summary }: Tab) {
    return `${summary.format} · ${en.entries(summary.entries)} · ${bytes(summary.packedSize)}${
      summary.encrypted ? ` · ${en.locked}` : ""
    }`;
  }

  override render() {
    const { tabs, active, error } = this.state;
    const shown = tabs.find((t) => t.summary.archiveId === active);
    return html`
      ${this.#tabs()}
      ${error ? html`<p role="alert">${error}</p>` : null}
      ${shown ? html`<p class="about">${this.#about(shown)}</p>` : this.#home()}
      ${repeat(
        tabs,
        (t) => t.summary.archiveId,
        // Kept while hidden, so a tab is where it was left.
        (t) => html`<bale-archive
          .host=${this.#host}
          .archiveId=${t.summary.archiveId}
          ?hidden=${t.summary.archiveId !== active}
        ></bale-archive>`,
      )}
    `;
  }
}

customElements.define("bale-home", BaleHome);
