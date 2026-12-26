// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// A9: the jobs running and just finished (FR-14).
import { en, type Job } from "@srctool/bale-shared";
import { css, html, LitElement } from "lit";

export class BaleJobs extends LitElement {
  static override properties = { list: { attribute: false }, all: { type: Boolean } };
  static override styles = css`
    :host { display: block; padding: 4px 8px; max-height: 30vh; overflow: auto; }
    ul { list-style: none; padding: 0; margin: 0; }
    li { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
    progress { flex: 1; min-width: 8em; }
    button { font: inherit; padding: 2px 8px; }
    .failed { color: var(--camo-color-error, #b3261e); }
    .quiet { color: var(--camo-color-on-surface-variant, GrayText); }
    details { width: 100%; }
  `;

  declare list: Job[];
  /** Shown even when empty, on Home. */
  declare all: boolean;

  #fire(event: "cancel" | "dismiss", id: string): void {
    this.dispatchEvent(new CustomEvent(event, { detail: id }));
  }

  #state(job: Job) {
    if (job.state === "running") {
      return html`<progress
          aria-label=${job.title || en.job}
          value=${job.fraction ?? 0}
          max="1"
          ?data-unknown=${job.fraction === null}
        ></progress>
        <span class="quiet">${job.etaMs ? en.left(Math.ceil(job.etaMs / 1000)) : ""}</span>
        <button @click=${() => this.#fire("cancel", job.id)}>${en.cancel}</button>`;
    }
    return html`<span class=${job.state === "failed" ? "failed" : "quiet"}>
        ${job.state === "failed" ? (job.error ?? en.damagedEntries) : en.done}
      </span>
      <button aria-label=${en.dismiss} @click=${() => this.#fire("dismiss", job.id)}>×</button>
      ${
        job.skipped.length
          ? html`<details>
              <summary>${en.showLog} (${job.skipped.length})</summary>
              <ul>
                ${job.skipped.map((s) => html`<li>${s.path}: ${s.reason}</li>`)}
              </ul>
            </details>`
          : null
      }`;
  }

  override render() {
    if (!this.list.length) return this.all ? html`<p class="quiet">${en.noJobs}</p>` : null;
    return html`<ul>
      ${this.list.map(
        (job) =>
          html`<li><span class=${job.state === "failed" ? "failed" : ""}>${job.title}</span>${this.#state(job)}</li>`,
      )}
    </ul>`;
  }
}

customElements.define("bale-jobs", BaleJobs);
