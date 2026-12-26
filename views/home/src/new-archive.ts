// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// A3: the New archive builder (FR-12).
import {
  type Builder,
  type BuilderAction,
  bytes,
  compressParams,
  en,
  FORMATS,
  type Format,
  type Host,
  type Item,
  newBuilder,
  problem,
  type Sizes,
  takesPassword,
  updateBuilder,
} from "@srctool/bale-shared";
import { css, html, LitElement, type PropertyValues } from "lit";

import "./picker.js";

const LEVELS = [null, 1, 6, 9] as const;

export class BaleNewArchive extends LitElement {
  static override properties = {
    host: { attribute: false },
    root: { attribute: false },
    builder: { state: true },
    picking: { state: true },
    error: { state: true },
  };
  static override styles = css`
    :host { display: block; padding: 16px; overflow: auto; }
    form { display: flex; flex-direction: column; gap: 12px; max-width: 40em; }
    label { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
    button, input, select { font: inherit; padding: 4px 8px; }
    input[type="password"], input[type="text"] { min-width: 14em; }
    ul { list-style: none; padding: 0; margin: 0; }
    li { display: flex; justify-content: space-between; gap: 8px; }
    .quiet { color: var(--camo-color-on-surface-variant, GrayText); margin: 0; }
    [role="alert"] { color: var(--camo-color-error, #b3261e); margin: 0; }
  `;

  declare host: Host | undefined;
  declare root: string;
  declare builder: Builder;
  declare picking: "items" | "folder" | null;
  declare error: string | null;

  constructor() {
    super();
    this.builder = newBuilder("");
    this.picking = null;
    this.error = null;
  }

  override willUpdate(changed: PropertyValues): void {
    if (changed.has("root") && !this.builder.folder) this.#do({ type: "folder", uri: this.root });
  }

  #do(action: BuilderAction): void {
    const before = this.builder.generation;
    this.builder = updateBuilder(this.builder, action);
    if (this.builder.generation !== before && this.builder.counting) void this.#estimate();
  }

  async #estimate(): Promise<void> {
    const { generation } = this.builder;
    let sizes: Sizes | null = null;
    try {
      sizes = (await this.host?.request("sidecar.call", {
        method: "bale.estimate",
        params: { ...compressParams(this.builder, ""), output: null },
      })) as Sizes;
      this.error = null;
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    }
    this.#do({ type: "estimated", generation, sizes });
  }

  async #create(event: Event): Promise<void> {
    event.preventDefault();
    if (problem(this.builder) || !this.host) return;
    const input = this.renderRoot.querySelector<HTMLInputElement>('input[type="password"]');
    const params = compressParams(this.builder, input?.value ?? "");
    try {
      const { jobId } = (await this.host.request("sidecar.call", {
        method: "bale.compress",
        params,
      })) as { jobId: string };
      if (input) input.value = "";
      const title = en.compressing(params.output.slice(params.output.lastIndexOf("/") + 1));
      this.dispatchEvent(new CustomEvent("started", { detail: { id: jobId, title } }));
    } catch (error) {
      this.error = error instanceof Error ? error.message : String(error);
    }
  }

  #items() {
    const { items } = this.builder;
    return html`<fieldset>
      <legend>${en.items}</legend>
      ${items.length ? null : html`<p class="quiet">${en.addItems}</p>`}
      <ul>
        ${items.map(
          (item) => html`<li>
            <span>${item.isDir ? "📁" : "📄"} ${item.name}</span>
            <button type="button" @click=${() => this.#do({ type: "remove", uri: item.uri })}>
              ${en.remove}
            </button>
          </li>`,
        )}
      </ul>
      <button type="button" @click=${() => {
        this.picking = "items";
      }}>${en.add}…</button>
    </fieldset>`;
  }

  #estimateLine() {
    const { counting, estimate } = this.builder;
    if (counting) return en.counting;
    if (!estimate) return "";
    return en.estimate(
      estimate.files,
      bytes(estimate.bytes),
      bytes(estimate.estimatedBytes),
      estimate.leftOut,
    );
  }

  #picker() {
    if (!this.picking) return null;
    const mode = this.picking;
    return html`<bale-picker
      .host=${this.host}
      .root=${this.root}
      .mode=${mode}
      @pick=${(e: CustomEvent<Item>) => {
        if (mode === "items") this.#do({ type: "add", item: e.detail });
        else {
          this.#do({ type: "folder", uri: e.detail.uri });
          this.picking = null;
        }
      }}
      @dismiss=${() => {
        this.picking = null;
      }}
    ></bale-picker>`;
  }

  override render() {
    const { format, level, leaveOut, name, folder } = this.builder;
    const wrong = problem(this.builder);
    const locked = takesPassword(format);
    const where = folder.slice(this.root?.length ?? 0).replace(/^\//, "") || en.root;
    return html`<h2>${en.newArchive}</h2>
      <form @submit=${this.#create}>
        ${this.#items()}
        <label>
          <input
            type="checkbox"
            .checked=${leaveOut}
            @change=${(e: Event) =>
              this.#do({ type: "leaveOut", on: (e.target as HTMLInputElement).checked })}
          />
          ${en.leaveOut}
        </label>
        <label>
          ${en.format}
          <select
            @change=${(e: Event) =>
              this.#do({ type: "format", format: (e.target as HTMLSelectElement).value as Format })}
          >
            ${FORMATS.map((f) => html`<option value=${f} ?selected=${f === format}>${f}</option>`)}
          </select>
          ${en.level}
          <select
            @change=${(e: Event) => {
              const value = (e.target as HTMLSelectElement).value;
              this.#do({ type: "level", level: value ? Number(value) : null });
            }}
          >
            ${LEVELS.map(
              (l) =>
                html`<option value=${l ?? ""} ?selected=${l === level}>${en.levels[String(l)]}</option>`,
            )}
          </select>
        </label>
        <label>
          ${en.password}
          <input type="password" autocomplete="off" ?disabled=${!locked} />
        </label>
        <p class="quiet">
          ${!locked ? en.noPasswordFor(format) : format === "7z" ? en.hidesNames : en.showsNames}
        </p>
        <label>
          ${en.saveAs}
          <button type="button" @click=${() => {
            this.picking = "folder";
          }}>📁 ${where}</button>
          <input
            type="text"
            aria-label=${en.saveAs}
            .value=${name}
            @input=${(e: Event) =>
              this.#do({ type: "name", name: (e.target as HTMLInputElement).value })}
          />.${format}
        </label>
        <p role="status" class="quiet">${this.#estimateLine()}</p>
        ${this.error ? html`<p role="alert">${this.error}</p>` : null}
        ${wrong && wrong !== "noItems" ? html`<p role="alert">${en.problems[wrong]}</p>` : null}
        <span><button type="submit" ?disabled=${wrong !== null}>${en.create}</button></span>
      </form>
      ${this.#picker()}`;
  }
}

customElements.define("bale-new-archive", BaleNewArchive);
