// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { en, type Host } from "@srctool/bale-shared";
import { css, html, LitElement } from "lit";

import { list, run } from "./effects.js";
import { type Action, type Item, initial, type State, update } from "./state.js";

export class BaleHome extends LitElement {
  static override properties = { state: { state: true } };
  static override styles = css`
    :host { display: block; padding: 16px; }
    button { font: inherit; color: inherit; background: none; border: 0; padding: 4px 0; cursor: pointer; }
    ul { list-style: none; padding: 0; }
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

  override render() {
    const { archives, noProject, opened, error } = this.state;
    return html`
      <h1>${en.title}</h1>
      ${noProject ? html`<p>${en.noProject}</p>` : null}
      ${archives && !noProject && archives.length === 0 ? html`<p>${en.empty}</p>` : null}
      ${
        archives && archives.length > 0
          ? html`<h2>${en.intro}</h2>
              <ul>${archives.map((item) => this.#row(item))}</ul>`
          : null
      }
      ${
        opened
          ? html`<p role="status">
              ${opened.name}: ${opened.summary.format}, ${en.entries(opened.summary.entries)}
              ${opened.summary.encrypted ? `, ${en.locked}` : ""}
            </p>`
          : null
      }
      ${error ? html`<p role="alert">${error}</p>` : null}
    `;
  }
}

customElements.define("bale-home", BaleHome);
