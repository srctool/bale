// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

// Running and finished jobs, from the sidecar's events (FR-14).
export interface Question {
  jobId: string;
  questionId: string;
  kind: "overwrite" | "password" | "ratio";
  detail: {
    path?: string | null;
    packedSize?: number;
    existing?: { size: number | null; modified: number | null };
    incoming?: { size: number | null; modified: number | null };
  };
}

export interface Job {
  id: string;
  title: string;
  state: "running" | "done" | "failed";
  fraction: number | null;
  etaMs: number | null;
  error: string | null;
  skipped: { path: string; reason: string }[];
}

export interface Jobs {
  list: Job[];
  questions: Question[];
}

export type JobAction =
  | { type: "started"; id: string; title: string }
  | { type: "event"; topic: string; payload: unknown }
  | { type: "answered"; jobId: string; questionId: string }
  | { type: "dismiss"; id: string };

export const noJobs: Jobs = { list: [], questions: [] };

export const JOB_TOPICS = ["progress", "question", "done"].map((t) => `srctool.bale.job.${t}`);

const fresh = (id: string): Job => ({
  id,
  title: "",
  state: "running",
  fraction: null,
  etaMs: null,
  error: null,
  skipped: [],
});

/** An event can arrive before the answer that names the job, so either one may create it. */
function change(jobs: Jobs, id: string, with_: (job: Job) => Job): Jobs {
  const found = jobs.list.some((j) => j.id === id);
  const list = found ? jobs.list : [...jobs.list, fresh(id)];
  return { ...jobs, list: list.map((j) => (j.id === id ? with_(j) : j)) };
}

interface Progress {
  jobId: string;
  bytes: number;
  totalBytes: number;
  entries: number;
  totalEntries: number;
  etaMs: number | null;
}

interface Done {
  jobId: string;
  ok: boolean;
  skipped: Job["skipped"];
  error?: { message: string };
}

export function updateJobs(jobs: Jobs, action: JobAction): Jobs {
  switch (action.type) {
    case "started":
      return change(jobs, action.id, (j) => ({ ...j, title: action.title }));
    case "answered":
      return {
        ...jobs,
        questions: jobs.questions.filter(
          (q) => q.jobId !== action.jobId || q.questionId !== action.questionId,
        ),
      };
    case "dismiss":
      return { ...jobs, list: jobs.list.filter((j) => j.id !== action.id) };
    case "event": {
      if (action.topic === "srctool.bale.job.question") {
        return { ...jobs, questions: [...jobs.questions, action.payload as Question] };
      }
      if (action.topic === "srctool.bale.job.progress") {
        const p = action.payload as Progress;
        const [done, total] =
          p.totalBytes > 0 ? [p.bytes, p.totalBytes] : [p.entries, p.totalEntries];
        const fraction = total > 0 ? Math.min(1, done / total) : null;
        return change(jobs, p.jobId, (j) =>
          j.state === "running" ? { ...j, fraction, etaMs: p.etaMs } : j,
        );
      }
      if (action.topic === "srctool.bale.job.done") {
        const d = action.payload as Done;
        const next = change(jobs, d.jobId, (j) => ({
          ...j,
          state: d.ok ? "done" : "failed",
          error: d.error?.message ?? null,
          skipped: d.skipped,
        }));
        return { ...next, questions: next.questions.filter((q) => q.jobId !== d.jobId) };
      }
      return jobs;
    }
  }
}

/** `bale.job.answer`'s params. */
export function answerParams(
  question: Question,
  answer: string,
  applyToAll = false,
  remember = false,
) {
  const { jobId, questionId } = question;
  return { jobId, questionId, answer, applyToAll, remember };
}
