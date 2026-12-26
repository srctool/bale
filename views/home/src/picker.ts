// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// Chooses from the project: things to pack, a folder to unpack into, or an archive to open.
import { en, type Host, type Item, isArchive, listFolder, parentOf } from "@srctool/bale-shared";
import { css, html, LitElement, type PropertyValues } from "lit";

import { dialogStyles } from "./dialog.js";

export type PickMode = "items" | "folder" | "archive";

export class BalePicker extends LitElement {
  static override properties = {
    host: { attribute: false },
    root: { attribute: false },
    mode: { attribute: false },
    folder: { state: true },
    entries: { state: true },
    error: { state: true },
  };
  static override styles = [
    dialogStyles,
    css`
      ul { list-style: none; padding: 0; margin: 0; max-height: 50vh; overflow: auto; }
      li { display: flex; justify-content: space-between; gap: 8px; }
      li button { background: none; border: 0; color: inherit; cursor: pointer; text-align: start; }
    `,
  ];

  declare host: Host | undefined;
  declare root: string;
  declare mode: PickMode;
  declare folder: string;
  declare entries: Item[] | null;
  declare error: string | null;

  override willUpdate(changed: PropertyValues): void {
    if (changed.has("root")) void this.#go(this.root);
  }

  override firstUpdated(): void {
    this.renderRoot.querySelector("dialog")?.showModal();
  }

  async #go(folder: string): Promise<void> {
    this.folder = folder;
    this.entries = null;
    this.error = null;
    if (!this.host) return;
    try {
      const entries = await listFolder(this.host, folder);
      if (folder === this.folder) this.entries = entries;
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    }
  }

  #pick(item: Item): void {
    this.dispatchEvent(new CustomEvent("pick", { detail: item }));
  }

  #close(): void {
    this.dispatchEvent(new CustomEvent("dismiss"));
  }

  #row(item: Item) {
    const choose =
      this.mode === "items"
        ? html`<button @click=${() => this.#pick(item)}>${en.add}</button>`
        : null;
    const name = item.isDir
      ? html`<button @click=${() => this.#go(item.uri)}>📁 ${item.name}</button>`
      : html`<button @click=${() => this.#pick(item)}>📄 ${item.name}</button>`;
    return html`<li>${name}${choose}</li>`;
  }

  #shown(): Item[] {
    const entries = this.entries ?? [];
    if (this.mode === "folder") return entries.filter((e) => e.isDir);
    if (this.mode === "archive") return entries.filter((e) => e.isDir || isArchive(e.name));
    return entries;
  }

  override render() {
    const top = !this.folder || this.folder.replace(/\/$/, "") === this.root.replace(/\/$/, "");
    const where = this.folder?.slice(this.root.length).replace(/^\//, "") || en.root;
    return html`<dialog aria-label=${en.pick[this.mode]} @cancel=${this.#close}>
      <div>
        <strong>${en.pick[this.mode]}</strong>
        <label>
          <button ?disabled=${top} @click=${() => this.#go(parentOf(this.folder))}>${en.up}</button>
          <span class="quiet">${where}</span>
        </label>
        ${this.error ? html`<p role="alert">${this.error}</p>` : null}
        ${this.entries && !this.#shown().length ? html`<p class="quiet">${en.nothingHere}</p>` : null}
        <ul>${this.#shown().map((item) => this.#row(item))}</ul>
        <span class="actions">
          <button @click=${this.#close}>${this.mode === "items" ? en.finished : en.cancel}</button>
          ${
            this.mode === "folder"
              ? html`<button
                  @click=${() => this.#pick({ uri: this.folder, name: where, isDir: true })}
                >
                  ${en.chooseThis}
                </button>`
              : null
          }
        </span>
      </div>
    </dialog>`;
  }
}

customElements.define("bale-picker", BalePicker);
