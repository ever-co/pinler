// SPDX-License-Identifier: Apache-2.0
// The made-up writing model of the stand-in: what one attempt uses, and the attempts somebody asked for. It writes
// nothing by itself: a test says when an attempt is done, as the worker of the server ends one.
import type { ContentWritingPrice, ToolWritingJob, WriteArticleToolInput, WritingJob } from '@ever-pinler/runtime-api-client/api';

const now = '2026-12-20T09:30:00.000Z';
const refusedTool = 'The model answered with something other than a page. Ask again.';
export const refusedArticle = 'Made-up Models answered that the account has no credit left.';

/** A calculator that works with what a visitor types and nothing else. */
export const calculator = [
  '<label>Empty chairs a week <input id="chairs" type="number" value="4"></label>',
  '<button type="button" id="count">Work it out</button><p id="answer"></p>',
  '<script>count.onclick = () => { answer.textContent = "About " + Number(chairs.value) * 35 * 52 + " a year"; };</script>',
].join('\n');

let made = 0;

function nextId() {
  made += 1;
  return `00000000-0000-4000-a000-${String(made).padStart(12, '0')}`;
}

/** What one attempt uses. A longer request sends more, so a price shows which request it is for. */
export function writingPrice(writerId: string, asked: string): ContentWritingPrice {
  const most = [{ amount: 32_000, unit: 'tokens in the answer' }];
  const month = { month: '2026-12', units: 1, reservedUnits: 7, limit: 10, remaining: 3 };
  return { writerId, charactersSent: 6_000 + asked.length, longestSeconds: 900, most, mostUsd: 0.48, service: 'Made-up Models', month };
}

/** Everything one click started, by its request key: a repeated request reads the attempt of the first one. */
export type Asked = Map<string, unknown>;

export function once<Job>(asked: Asked, key: string | undefined, start: () => Job): Job {
  const answered = key === undefined ? undefined : asked.get(key);
  if (answered) return answered as Job;
  const job = start();
  if (key !== undefined) asked.set(key, job);
  return job;
}

const begun = { error: null, model: null, inputTokens: null, outputTokens: null, requestedAt: now, startedAt: null, finishedAt: null };

export const articleJob = (headlineId: string, writerId: string): WritingJob => ({
  ...begun,
  id: nextId(),
  headlineId,
  writerId,
  articleId: null,
  state: 'queued',
});

export const toolJob = (articleId: string, revision: number, { writerId, description, height }: WriteArticleToolInput): ToolWritingJob => ({
  ...begun,
  id: nextId(),
  articleId,
  revision,
  writerId,
  description,
  height: height ?? null,
  checks: [],
  savedRevision: null,
  state: 'queued',
});

const used = { model: 'made-up-writer-2', inputTokens: 1200, outputTokens: 2400, startedAt: now, finishedAt: now };

export const doneTool = (job: ToolWritingJob, savedRevision: number): ToolWritingJob => ({ ...job, ...used, state: 'done', savedRevision });
export const failedTool = (job: ToolWritingJob): ToolWritingJob => ({ ...job, ...used, state: 'failed', error: refusedTool });
