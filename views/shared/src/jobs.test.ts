// SPDX-License-Identifier: MPL-2.0
// Copyright (C) 2026 Bale contributors

import assert from "node:assert/strict";
import { test } from "node:test";

import { answerParams, type Jobs, noJobs, type Question, updateJobs } from "./jobs.js";

const event = (jobs: Jobs, name: string, payload: unknown) =>
  updateJobs(jobs, { type: "event", topic: `srctool.bale.job.${name}`, payload });

const question: Question = { jobId: "j1", questionId: "1", kind: "overwrite", detail: {} };

test("fr5 apply to all goes with the answer", () => {
  assert.deepEqual(answerParams(question, "skip", true), {
    jobId: "j1",
    questionId: "1",
    answer: "skip",
    applyToAll: true,
    remember: false,
  });
});

test("fr14 a job is followed from progress to its end", () => {
  // The event can be first: the answer naming the job may still be on its way.
  let jobs = event(noJobs, "progress", {
    jobId: "j1",
    bytes: 1,
    totalBytes: 4,
    entries: 0,
    totalEntries: 2,
    etaMs: 300,
  });
  jobs = updateJobs(jobs, { type: "started", id: "j1", title: "Testing a.zip" });
  assert.equal(jobs.list.length, 1);
  assert.equal(jobs.list[0]?.fraction, 0.25);
  jobs = event(jobs, "question", question);
  jobs = event(jobs, "done", { jobId: "j1", ok: false, skipped: [], error: { message: "no" } });
  assert.equal(jobs.list[0]?.state, "failed");
  assert.equal(jobs.list[0]?.error, "no");
  assert.equal(jobs.questions.length, 0);
});

test("fr14 an answered question goes away", () => {
  const asked = event(noJobs, "question", question);
  const after = updateJobs(asked, { type: "answered", jobId: "j1", questionId: "1" });
  assert.equal(after.questions.length, 0);
});
