// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// A6: asks for a password. It leaves the dialog in an event and is not held anywhere else.
import { en } from "@srctool/bale-shared";
import { css, html, LitElement } from "lit";

export class BalePassword extends LitElement {
  static override properties = { name: { attribute: false }, wrong: { attribute: false } };
  static override styles = css`
    dialog {
      color: var(--camo-color-on-surface, CanvasText);
      background: var(--camo-color-surface-container, Canvas);
      border: 1px solid var(--camo-color-outline-variant, #8884);
      border-radius: 8px;
      min-width: 20em;
    }
    form { display: flex; flex-direction: column; gap: 8px; }
    input[type="password"], button { font: inherit; padding: 4px 8px; }
    .actions { display: flex; justify-content: flex-end; gap: 8px; }
    [role="alert"] { color: var(--camo-color-error, #b3261e); margin: 0; }
  `;

  declare name: string;
  declare wrong: boolean;

  override firstUpdated(): void {
    this.renderRoot.querySelector("dialog")?.showModal();
    this.renderRoot.querySelector("input")?.focus();
  }

  #submit(event: Event): void {
    event.preventDefault();
    const form = event.target as HTMLFormElement;
    const password = form.querySelector<HTMLInputElement>('input[type="password"]');
    const remember = form.querySelector<HTMLInputElement>('input[type="checkbox"]');
    if (!password?.value) return;
    const detail = { password: password.value, remember: remember?.checked ?? false };
    password.value = "";
    this.dispatchEvent(new CustomEvent("answer", { detail }));
  }

  #dismiss(): void {
    this.dispatchEvent(new CustomEvent("dismiss"));
  }

  override render() {
    return html`<dialog aria-label=${en.passwordFor(this.name)} @cancel=${this.#dismiss}>
      <form @submit=${this.#submit}>
        <strong>${en.passwordFor(this.name)}</strong>
        ${this.wrong ? html`<p role="alert">${en.wrongPassword}</p>` : null}
        <input type="password" aria-label=${en.password} autocomplete="off" />
        <label><input type="checkbox" checked /> ${en.remember}</label>
        <span class="actions">
          <button type="button" @click=${this.#dismiss}>${en.cancel}</button>
          <button type="submit">${en.open}</button>
        </span>
      </form>
    </dialog>`;
  }
}

customElements.define("bale-password", BalePassword);
