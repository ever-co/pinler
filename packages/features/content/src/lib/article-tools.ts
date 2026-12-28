// SPDX-License-Identifier: Apache-2.0
// The mini-tool of an article: its size, when it may run here, and how far a model got with it.
import { getContentArticleToolPage, type WritingJobState } from '@ever-pinler/runtime-api-client/api';
import { inEnglish } from '@ever-pinler/runtime-strings';
import { text } from '../texts/texts.ts';
import { type ArticleCheck, type ArticleOrigin, originLabel } from './articles.ts';
import { writingUnderway } from './writing.ts';

export const toolHeights = { min: 120, max: 2000, usual: 480 };
export const toolLimits = { title: 120, html: 100_000, description: 300 };

/** The height somebody typed. An empty one takes the usual height, anything else must be whole pixels in range. */
export function toolHeight(typed: string): number | undefined {
  const digits = typed.trim();
  if (!digits) return toolHeights.usual;
  if (!/^\d+$/.test(digits)) return undefined;
  const height = Number(digits);
  const fits = height >= toolHeights.min && height <= toolHeights.max;
  return fits ? height : undefined;
}

/** A tool with a check marked to fix may send what is typed into it elsewhere, so it does not run in the workspace. */
export function toolRuns(checks: readonly Pick<ArticleCheck, 'code' | 'severity'>[]): boolean {
  return !checks.some(({ code, severity }) => severity === 'blocking' && code.startsWith('tool-'));
}

/** What the tool is and who wrote it, whoever changed the text around it since. */
export function toolLine({ title, height }: { title: string; height: number }, origin: ArticleOrigin | null): string {
  const line = text('toolLine', { title, height });
  if (origin === null) return line;
  return `${line} · ${text('toolBy', { author: originLabel(origin) })}`;
}

export const toolCodeLine = (characters: number): string =>
  text('toolCode', { count: characters, characters: inEnglish.number(characters) });

/** The address of the page the tool runs in. This app's own pages allow no script of others, so a text would not run. */
export function toolPageAddress(project: string, article: { id: string; revision: number }): string {
  const path = { id: project, articleId: article.id };
  return getContentArticleToolPage({ path, query: { revision: article.revision } });
}

/** An attempt of a model to write the tool. */
export interface ToolWriting {
  state: WritingJobState;
  writerId: string;
  savedRevision: number | null;
  finishedAt: string | null;
  inputTokens: number | null;
  outputTokens: number | null;
}

interface Holder {
  toolWriting: Pick<ToolWriting, 'state'> | null;
}

/** Whether a tool stopped being written since. It left a new version, or a failure, behind. */
export function toolWritingFinished(before: Holder | undefined, next: Holder): boolean {
  return writingUnderway(before?.toolWriting) && !writingUnderway(next.toolWriting);
}

/** A finished attempt stays in view until the article moves on: past the version it wrote, or edited after it failed. */
export function toolWritingShown(
  job: Pick<ToolWriting, 'state' | 'savedRevision' | 'finishedAt'>,
  article: { revision: number; updatedAt: string },
): boolean {
  if (writingUnderway(job)) return true;
  if (job.state === 'done') return job.savedRevision === article.revision;
  if (!job.finishedAt) return false;
  return Date.parse(job.finishedAt) >= Date.parse(article.updatedAt);
}

export function toolWritingLine(
  { state, writerId, savedRevision }: Pick<ToolWriting, 'state' | 'writerId' | 'savedRevision'>,
  writers: readonly { id: string; name: string }[],
): string {
  const name = writers.find(({ id }) => id === writerId)?.name ?? text('theModel');
  if (state === 'queued') return text('toolQueued', { name });
  if (state === 'running') return text('toolRunning', { name });
  if (state === 'failed') return text('toolFailed');
  if (savedRevision === null) return text('toolWritten', { name });
  return text('toolWrittenIn', { name, version: savedRevision });
}

/** Only what the model account reported. Nothing is said when it reported nothing. */
export function toolWritingTokens({ inputTokens, outputTokens }: Pick<ToolWriting, 'inputTokens' | 'outputTokens'>): string | undefined {
  if (inputTokens === null && outputTokens === null) return undefined;
  const total = (inputTokens ?? 0) + (outputTokens ?? 0);
  return text('toolTokens', { tokens: inEnglish.number(total) });
}
