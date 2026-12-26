// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// A4: Extract to… (FR-5).
import { en, type Host, type Item } from "@srctool/bale-shared";
import { html, LitElement, type PropertyValues } from "lit";

import { dialogStyles } from "./dialog.js";
import "./picker.js";

export class BaleExtract extends LitElement {
  static override properties = {
    host: { attribute: false },
    root: { attribute: false },
    beside: { attribute: false },
    name: { attribute: false },
    selected: { attribute: false },
    folder: { state: true },
    picking: { state: true },
  };
  static override styles = dialogStyles;

  declare host: Host | undefined;
  declare root: string;
  /** The folder the archive is in: where to unpack unless another is chosen. */
  declare beside: string;
  /** The new folder's suggested name. */
  declare name: string;
  declare selected: number;
  declare folder: string;
  declare picking: boolean;

  override willUpdate(changed: PropertyValues): void {
    if (changed.has("beside")) this.folder = this.beside;
  }

  override firstUpdated(): void {
    this.renderRoot.querySelector("dialog")?.showModal();
  }

  #close(): void {
    this.dispatchEvent(new CustomEvent("dismiss"));
  }

  #extract(): void {
    const input = this.renderRoot.querySelector<HTMLInputElement>('input[type="text"]');
    const select = this.renderRoot.querySelector("select");
    const sub = input?.value.trim() ?? "";
    if (sub.split(/[/\\]/).includes("..")) {
      input?.setCustomValidity(en.problems.badName);
      input?.reportValidity();
      return;
    }
    const target = sub ? `${this.folder.replace(/\/$/, "")}/${sub}` : this.folder;
    this.dispatchEvent(
      new CustomEvent("extract", { detail: { target, overwrite: select?.value ?? "ask" } }),
    );
  }

  override render() {
    const where = this.folder?.slice(this.root?.length ?? 0).replace(/^\//, "") || en.root;
    const title = this.selected ? en.extractSelected(this.selected) : en.extractAll;
    return html`<dialog aria-label=${title} @cancel=${this.#close}>
        <div>
          <strong>${title}</strong>
          <label>
            ${en.into}
            <button @click=${() => {
              this.picking = true;
            }}>📁 ${where}</button>
          </label>
          <label>${en.newFolder} <input type="text" .value=${this.name} /></label>
          <label>
            ${en.ifExists}
            <select>
              ${Object.entries(en.overwrite).map(
                ([value, label]) => html`<option value=${value}>${label}</option>`,
              )}
            </select>
          </label>
          <span class="actions">
            <button @click=${this.#close}>${en.cancel}</button>
            <button @click=${this.#extract}>${en.extract}</button>
          </span>
        </div>
      </dialog>
      ${
        this.picking
          ? html`<bale-picker
              .host=${this.host}
              .root=${this.root}
              .mode=${"folder"}
              @pick=${(e: CustomEvent<Item>) => {
                this.folder = e.detail.uri;
                this.picking = false;
              }}
              @dismiss=${() => {
                this.picking = false;
              }}
            ></bale-picker>`
          : null
      }`;
  }
}

customElements.define("bale-extract", BaleExtract);
