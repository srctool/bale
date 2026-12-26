// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import {
  answerParams,
  bytes,
  type Command,
  en,
  type Host,
  type JobAction,
  type Jobs,
  noJobs,
  type Item as Picked,
  parentOf,
  projectRoot,
  type Question,
  type Row,
  reviving,
  updateJobs,
} from "@srctool/bale-shared";
import { css, html, LitElement } from "lit";
import { repeat } from "lit/directives/repeat.js";

import type { BaleArchive } from "./archive/archive.js";
import "./archive/archive.js";
import "./extract.js";
import "./jobs.js";
import "./new-archive.js";
import "./password.js";
import "./preview.js";
import "./question.js";
import { list, run } from "./effects.js";
import { type Action, type Item, initial, NEW, type State, type Tab, update } from "./state.js";

export class BaleHome extends LitElement {
  static override properties = {
    state: { state: true },
    jobs: { state: true },
    root: { state: true },
    dialog: { state: true },
  };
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
    bale-new-archive[hidden] { display: none; }
    .start { display: flex; gap: 8px; }
    .start button { border: 1px solid var(--camo-color-outline-variant, #8884); border-radius: 4px; }
    ul { list-style: none; padding: 0; }
    .about { padding: 4px 8px; color: var(--camo-color-on-surface-variant, GrayText); }
    [role="alert"] { color: var(--camo-color-error, #b3261e); padding: 0 8px; }
  `;

  declare state: State;
  declare jobs: Jobs;
  declare root: string;
  /** Extract to…, or picking an archive to open. */
  declare dialog: { tab: Tab; paths: string[] | null } | "open" | null;
  #host: Host | undefined;

  constructor() {
    super();
    this.state = initial;
    this.jobs = noJobs;
    this.root = "";
    this.dialog = null;
  }

  async connect(croft: Host): Promise<void> {
    // Croft stops an idle sidecar; open tabs come back through this.
    const host = reviving(croft);
    this.#host = host;
    this.#dispatch(await list(host));
    this.root = (await projectRoot(host).catch(() => null)) ?? "";
  }

  /** Something Croft handed over to be opened (FR-15). */
  open(item: Item): void {
    this.#dispatch({ type: "chosen", item });
  }

  /** A command of the Bale menu. One that needs an archive does nothing without one. */
  command(id: Command): void {
    if (id === "bale.newArchive") {
      this.#dispatch({ type: "compose" });
      return;
    }
    if (id === "bale.openArchive") {
      this.dialog = "open";
      return;
    }
    if (id === "bale.showJobs") {
      this.#dispatch({ type: "show", archiveId: null });
      return;
    }
    const tab = this.state.tabs.find((t) => t.summary.archiveId === this.state.active);
    if (!tab) return;
    if (id === "bale.test") {
      this.#test(tab);
      return;
    }
    const views = this.renderRoot.querySelectorAll<BaleArchive>("bale-archive");
    const view = [...views].find((v) => v.archiveId === tab.summary.archiveId);
    const paths = id === "bale.extractSelected" ? (view?.selection ?? null) : null;
    if (id === "bale.extractAll" || paths) this.dialog = { tab, paths };
  }

  #test(tab: Tab): void {
    const params = { archiveId: tab.summary.archiveId };
    void this.#start("bale.test", params, en.testing(tab.name));
  }

  /** A `srctool.bale.job.*` event. */
  event(topic: string, payload: unknown): void {
    this.#job({ type: "event", topic, payload });
    // Something new may be in the project.
    if (topic.endsWith(".done") && this.#host) {
      void list(this.#host).then((action) => this.#dispatch(action));
    }
  }

  #job(action: JobAction): void {
    this.jobs = updateJobs(this.jobs, action);
  }

  async #call(method: string, params: unknown): Promise<unknown> {
    try {
      return await this.#host?.request("sidecar.call", { method, params });
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      this.#dispatch({ type: "failed", message });
      return null;
    }
  }

  async #start(method: string, params: unknown, title: string): Promise<void> {
    const started = (await this.#call(method, params)) as { jobId: string } | null;
    if (started) this.#job({ type: "started", id: started.jobId, title });
  }

  #answer(question: Question, answer: string, applyToAll = false, remember = false): void {
    this.#job({ type: "answered", jobId: question.jobId, questionId: question.questionId });
    void this.#call("bale.job.answer", answerParams(question, answer, applyToAll, remember));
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
      ${
        this.state.builder
          ? html`<span class="tab" ?data-active=${active === NEW}>
              <button
                role="tab"
                aria-selected=${active === NEW}
                @click=${() => this.#dispatch({ type: "show", archiveId: NEW })}
              >
                ${en.newArchive}
              </button>
              <button
                aria-label=${en.closeNew}
                @click=${() => this.#dispatch({ type: "closeBuilder" })}
              >
                ×
              </button>
            </span>`
          : null
      }
    </div>`;
  }

  #home() {
    const { archives, noProject } = this.state;
    return html`<main>
      <h1>${en.title}</h1>
      ${noProject ? html`<p>${en.noProject}</p>` : null}
      ${
        this.root
          ? html`<p class="start">
              <button @click=${() => this.#dispatch({ type: "compose" })}>${en.compress}</button>
              <button
                @click=${() => {
                  this.dialog = "open";
                }}
              >
                ${en.openOrExtract}
              </button>
            </p>`
          : null
      }
      ${archives && !noProject && archives.length === 0 ? html`<p>${en.empty}</p>` : null}
      ${
        archives && archives.length > 0
          ? html`<h2>${en.intro}</h2>
              <ul>${archives.map((item) => this.#row(item))}</ul>`
          : null
      }
      <h2>${en.jobs}</h2>
      ${this.#jobs(true)}
    </main>`;
  }

  #jobs(all: boolean) {
    return html`<bale-jobs
      .list=${this.jobs.list}
      ?all=${all}
      @cancel=${(e: CustomEvent<string>) => void this.#call("bale.job.cancel", { jobId: e.detail })}
      @dismiss=${(e: CustomEvent<string>) => this.#job({ type: "dismiss", id: e.detail })}
    ></bale-jobs>`;
  }

  #dialogs() {
    const dialog = this.dialog;
    const close = () => {
      this.dialog = null;
    };
    if (dialog === "open") {
      return html`<bale-picker
        .host=${this.#host}
        .root=${this.root}
        .mode=${"archive"}
        @pick=${(e: CustomEvent<Picked>) => {
          close();
          this.#dispatch({ type: "chosen", item: e.detail });
        }}
        @dismiss=${close}
      ></bale-picker>`;
    }
    if (!dialog) return null;
    const { tab, paths } = dialog;
    return html`<bale-extract
      .host=${this.#host}
      .root=${this.root}
      .beside=${parentOf(tab.uri)}
      .name=${tab.name.replace(/(\.tar)?\.[^.]+$/i, "")}
      .selected=${paths?.length ?? 0}
      @dismiss=${close}
      @extract=${(e: CustomEvent<{ target: string; overwrite: string }>) => {
        close();
        const params = { archiveId: tab.summary.archiveId, paths, ...e.detail };
        void this.#start("bale.extract", params, en.extracting(tab.name));
      }}
    ></bale-extract>`;
  }

  /** The oldest question a job is waiting on. */
  #question() {
    const [question] = this.jobs.questions;
    if (!question) return null;
    if (question.kind === "password") {
      return html`<bale-password
        .name=${question.detail.path ?? this.jobs.list.find((j) => j.id === question.jobId)?.title}
        .wrong=${false}
        @answer=${(e: CustomEvent<{ password: string; remember: boolean }>) =>
          this.#answer(question, e.detail.password, false, e.detail.remember)}
        @dismiss=${() => this.#answer(question, "")}
      ></bale-password>`;
    }
    return html`${repeat(
      [question],
      (q) => `${q.jobId}/${q.questionId}`,
      (q) => html`<bale-question
        .question=${q}
        @answer=${(e: CustomEvent<{ answer: string; applyToAll: boolean }>) =>
          this.#answer(q, e.detail.answer, e.detail.applyToAll)}
      ></bale-question>`,
    )}`;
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
      ${shown ? this.#about(shown) : active === NEW ? null : this.#home()}
      ${
        this.state.builder
          ? html`<bale-new-archive
              ?hidden=${active !== NEW}
              .host=${this.#host}
              .root=${this.root}
              @started=${(e: CustomEvent<{ id: string; title: string }>) => {
                this.#job({ type: "started", ...e.detail });
                this.#dispatch({ type: "show", archiveId: null });
              }}
            ></bale-new-archive>`
          : null
      }
      ${this.#prompt()} ${this.#dialogs()} ${this.#question()}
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
            @extract=${(e: CustomEvent<string[] | null>) => {
              this.dialog = { tab: t, paths: e.detail };
            }}
            @test=${() => this.#test(t)}
            @focus-entry=${(e: CustomEvent<Row>) =>
              this.#dispatch({ type: "focus", archiveId: t.summary.archiveId, row: e.detail })}
          ></bale-archive>`,
        )}
        ${shown ? this.#preview(shown) : null}
      </div>
      ${shown ? this.#jobs(false) : null}
    `;
  }
}

customElements.define("bale-home", BaleHome);
