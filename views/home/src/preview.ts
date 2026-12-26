// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import { en, type Host, loadPreview, name, type Preview, type Row } from "@srctool/bale-shared";
import { css, html, LitElement, type PropertyValues } from "lit";

export class BalePreview extends LitElement {
  static override properties = {
    host: { attribute: false },
    archiveId: { attribute: false },
    row: { attribute: false },
    preview: { state: true },
  };
  static override styles = css`
    :host {
      display: block;
      overflow: auto;
      padding: 8px;
      border-inline-start: 1px solid var(--camo-color-outline-variant, #8884);
    }
    strong { display: block; margin-bottom: 8px; word-break: break-all; }
    img { max-width: 100%; }
    pre { font: 12px var(--camo-font-mono, monospace); white-space: pre-wrap; word-break: break-word; }
    .quiet { color: var(--camo-color-on-surface-variant, GrayText); }
    button { font: inherit; }
  `;

  declare host: Host | undefined;
  declare archiveId: string;
  declare row: Row | null;
  declare preview: (Preview & { url?: string }) | null;
  /** So that an answer for a row no longer shown is dropped. */
  #asked = 0;

  override willUpdate(changed: PropertyValues): void {
    if (changed.has("row") || changed.has("archiveId")) void this.#load();
  }

  override disconnectedCallback(): void {
    super.disconnectedCallback();
    this.#show(null);
  }

  async #load(): Promise<void> {
    const asked = ++this.#asked;
    this.#show(null);
    const { host, row, archiveId } = this;
    if (!host || !row) return;
    const preview = await loadPreview(host, archiveId, row);
    if (asked === this.#asked) this.#show(preview);
  }

  #show(preview: Preview | null): void {
    if (this.preview?.url) URL.revokeObjectURL(this.preview.url);
    this.preview =
      preview?.kind === "image"
        ? {
            ...preview,
            url: URL.createObjectURL(new Blob([preview.data], { type: preview.type })),
          }
        : preview;
  }

  #content() {
    const preview = this.preview;
    if (!this.row) return html`<p class="quiet">${en.previewNothing}</p>`;
    if (!preview) return html`<p class="quiet">${en.loading}</p>`;
    switch (preview.kind) {
      case "image":
        return html`<img src=${preview.url ?? ""} alt=${name(this.row.path)} />`;
      case "text":
        return html`${preview.partial ? html`<p class="quiet">${en.previewPartial}</p>` : null}
          <pre>${preview.text}</pre>`;
      case "locked":
        return html`<p>${en.previewLocked}</p>
          <button @click=${() => this.dispatchEvent(new CustomEvent("unlock"))}>${en.unlock}</button>`;
      case "failed":
        return html`<p role="alert">${preview.message}</p>`;
      case "folder":
        return html`<p class="quiet">${en.previewFolder}</p>`;
      case "large":
        return html`<p class="quiet">${en.previewLarge}</p>`;
      case "binary":
        return html`<p class="quiet">${en.previewBinary}</p>`;
    }
  }

  override render() {
    return html`<section aria-label=${en.preview}>
      ${this.row ? html`<strong>${name(this.row.path)}</strong>` : null}
      ${
        this.row && !this.row.isDir
          ? html`<button
              @click=${() => this.dispatchEvent(new CustomEvent("open", { detail: this.row }))}
            >
              ${en.openEntry}
            </button>`
          : null
      }
      ${this.#content()}
    </section>`;
  }
}

customElements.define("bale-preview", BalePreview);
