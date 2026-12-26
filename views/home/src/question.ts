// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// A5 Overwrite and A7 Expansion warning: a running job asking. A6 is `bale-password`.
import { bytes, date, en, type Question } from "@srctool/bale-shared";
import { html, LitElement } from "lit";

import { dialogStyles } from "./dialog.js";

export class BaleQuestion extends LitElement {
  static override properties = { question: { attribute: false } };
  static override styles = dialogStyles;

  declare question: Question;

  override firstUpdated(): void {
    this.renderRoot.querySelector("dialog")?.showModal();
  }

  #answer(answer: string): void {
    const all = this.renderRoot.querySelector<HTMLInputElement>('input[type="checkbox"]');
    this.dispatchEvent(
      new CustomEvent("answer", { detail: { answer, applyToAll: all?.checked ?? false } }),
    );
  }

  /** Closing the dialog takes the careful way out: nothing replaced, nothing more unpacked. */
  #cancel(event: Event): void {
    event.preventDefault();
    this.#answer(this.question.kind === "overwrite" ? "skip" : "stop");
  }

  #overwrite() {
    const { path, existing, incoming } = this.question.detail;
    const about = (label: string, side: typeof existing) =>
      html`<p class="quiet">${label}: ${bytes(side?.size ?? null)}, ${date(side?.modified ?? null)}</p>`;
    return html`<strong>${en.exists(path ?? "")}</strong>
      ${about(en.existing, existing)} ${about(en.incoming, incoming)}
      <label><input type="checkbox" /> ${en.applyToAll}</label>
      <span class="actions">
        <button @click=${() => this.#answer("skip")}>${en.overwrite.skip}</button>
        <button @click=${() => this.#answer("keepBoth")}>${en.overwrite.keepBoth}</button>
        <button @click=${() => this.#answer("replace")}>${en.overwrite.replace}</button>
      </span>`;
  }

  #ratio() {
    const packed = this.question.detail.packedSize ?? null;
    return html`<strong>${en.expands}</strong>
      <p class="quiet">${en.expandsMore(bytes(packed))}</p>
      <span class="actions">
        <button @click=${() => this.#answer("stop")}>${en.stop}</button>
        <button @click=${() => this.#answer("continue")}>${en.goOn}</button>
      </span>`;
  }

  override render() {
    const ratio = this.question.kind === "ratio";
    return html`<dialog aria-label=${ratio ? en.expands : en.ifExists} @cancel=${this.#cancel}>
      <div>${ratio ? this.#ratio() : this.#overwrite()}</div>
    </dialog>`;
  }
}

customElements.define("bale-question", BaleQuestion);
