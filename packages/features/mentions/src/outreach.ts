// SPDX-License-Identifier: Apache-2.0
// The threads sent pitches opened: where each stands, what is due, and the report over all of them.
import type { CsvRow } from '@ever-pinler/kit-ui';
import {
  type FollowUpSettings,
  getOutreachReport,
  type OutreachReportLine,
  type OutreachThread,
  type OutreachThreadState,
} from '@ever-pinler/runtime-api-client/api';
import { dayOf } from './lines.ts';
import { text } from './texts/texts.ts';

export const replyMaxLength = 20_000;
export const placementMaxLength = 2048;
export const followUpLimits = { minDays: 2, maxDays: 30, maxFollowUps: 2 };

export type SettableThreadState = Exclude<OutreachThreadState, 'redirected'>;
export const settableThreadStates: readonly SettableThreadState[] = [
  'sent',
  'replied',
  'needs-you',
  'agreed',
  'live',
  'removed',
  'declined',
  'no-answer',
];
const threadStates: readonly OutreachThreadState[] = [...settableThreadStates, 'redirected'];

/** A state a person can choose. A redirected thread goes on in the pitch to the new address, so it has none. */
export const settableState = (state: string) => settableThreadStates.find((one) => one === state);
export const threadStateLabel = (state: OutreachThreadState) => text(`thread.${state}`);

function followUpLine(thread: Pick<OutreachThread, 'readsAsNoAnswer' | 'followUpDue' | 'followUpDueAt'>): string | undefined {
  if (thread.readsAsNoAnswer) return text('followUpsUnanswered');
  if (thread.followUpDue) return text('followUpIsDue');
  return thread.followUpDueAt ? text('followUpDueOn', { day: dayOf(thread.followUpDueAt) }) : undefined;
}

/** Where a thread stands, with its follow-up while it still waits for an answer. */
export function threadLine(thread: Pick<OutreachThread, 'state' | 'readsAsNoAnswer' | 'followUpDue' | 'followUpDueAt'>): string {
  const state = text(`threadLine.${thread.state}`);
  const followUp = thread.state === 'sent' ? followUpLine(thread) : undefined;
  return followUp ? `${state} ${followUp}` : state;
}

/** Where a thread stands in two or three words. The server marks only a waiting thread as due or unanswered. */
export function threadBadge(thread: Pick<OutreachThread, 'state' | 'readsAsNoAnswer' | 'followUpDue'>): string {
  if (thread.followUpDue) return text('followUpDue');
  if (thread.readsAsNoAnswer) return text('noAnswerToFollowUps');
  return threadStateLabel(thread.state);
}

/** A follow-up is due only while the other side has not answered. */
export const isFollowUpDue = (thread: Pick<OutreachThread, 'state' | 'followUpDue'>) => thread.state === 'sent' && thread.followUpDue;

export function followUpSettingsLine({ days, limit }: FollowUpSettings): string {
  return limit === 0 ? text('followUpsOff') : text('followUpsSet', { days, limit });
}

export function preparedFollowUpsLine(count: number): string {
  return count === 1 ? text('preparedOne', { count }) : text('preparedSeveral', { count });
}

/** The page typed for the mention. An empty field removes it. */
export const placementValue = (typed: string) => typed.trim() || null;

/** How many threads of the report are in each state, in the order of the panel, without the empty ones. */
export function outreachReportCounts(lines: readonly Pick<OutreachReportLine, 'state'>[]) {
  return threadStates
    .map((state) => ({ state, count: lines.filter((line) => line.state === state).length }))
    .filter(({ count }) => count > 0);
}

export const outreachReportTitle = (product: string | undefined) =>
  product ? text('outreachReportOf', { product }) : text('outreachReport');

const reportPage = 100;

/** Every line of the report, read page by page. */
export async function everyReportLine(project: string, signal?: AbortSignal): Promise<OutreachReportLine[]> {
  const lines: OutreachReportLine[] = [];
  for (;;) {
    const input = { path: { id: project }, query: { limit: reportPage, offset: lines.length } };
    const page = await getOutreachReport(signal ? { ...input, signal } : input);
    lines.push(...page);
    if (page.length < reportPage) return lines;
  }
}

const reportColumns = [
  'page',
  'title',
  'recipient',
  'state',
  'sent_at',
  'follow_ups_sent',
  'last_reply_at',
  'placement_url',
  'placement_checked_at',
  'placement_problem',
  'updated_at',
  'thread_id',
];

/** The report as rows of a file: the names of the columns, then one row per thread. */
export function outreachReportRows(lines: readonly OutreachReportLine[]): CsvRow[] {
  const rows = lines.map(
    (line): CsvRow => [
      line.page,
      line.title,
      line.recipient,
      line.state.replaceAll('-', ' '),
      line.sentAt,
      line.followUpsSent,
      line.lastReplyAt,
      line.placementUrl,
      line.placementCheckedAt,
      line.placementProblem,
      line.updatedAt,
      line.threadId,
    ],
  );
  return [reportColumns, ...rows];
}
