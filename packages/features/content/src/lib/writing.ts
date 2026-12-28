// SPDX-License-Identifier: Apache-2.0
// Who can write for the project, what one attempt uses, how far it got, and when a screen has to look again.
import type { ConnectionsProvider, ContentWritingPrice, WritingJobState } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { text } from '../texts/texts.ts';

/** How long a page waits before it looks again at something a model is writing. */
export const whileWriting = 3000;

interface Job {
  state: WritingJobState;
  writerId: string;
}

interface Writer {
  id: string;
  name: string;
}

/** The writing models the workspace connected and left on. */
export function connectedWriters(providers: readonly Pick<ConnectionsProvider, 'id' | 'name' | 'kind' | 'configured'>[]): Writer[] {
  return providers.filter(({ kind, configured }) => kind === 'writing' && configured).map(({ id, name }) => ({ id, name }));
}

const usdWords = { style: 'currency', currency: 'USD', maximumFractionDigits: 4 } as const;

/** What one attempt uses at most, and what that costs. */
function priceLine({ most, mostUsd, service }: Pick<ContentWritingPrice, 'most' | 'mostUsd' | 'service'>): string {
  if (service === null) return text('priceOnThisComputer');
  const amounts = most.map(({ amount, unit }) => `${inBrowserLanguage.number(amount)} ${unit}`).join(', ');
  const used = text('priceMost', { amounts, service });
  if (mostUsd === null) return `${used} ${text('priceAtService')}`;
  return `${used} ${text('priceUsd', { usd: inBrowserLanguage.number(mostUsd, usdWords) })}`;
}

type Month = ContentWritingPrice['month'];

/** Whether the limit of the month keeps another attempt from starting. */
export function monthIsFull(month: Month): boolean {
  return month !== null && month.remaining !== null && month.remaining < month.units;
}

/** What the attempt counts in the month of the workspace, and what was used before it. */
function monthLine(month: NonNullable<Month>): string {
  const used = inBrowserLanguage.number(month.reservedUnits);
  if (month.limit === null) return text('monthWithoutLimit', { used });
  const limit = inBrowserLanguage.number(month.limit);
  return monthIsFull(month) ? text('monthFull', { limit }) : text('monthUsed', { used, limit });
}

/** Everything a person reads before they start an attempt. */
export function beforeStartLine(price: Pick<ContentWritingPrice, 'most' | 'mostUsd' | 'service' | 'month'>): string {
  if (price.month === null) return priceLine(price);
  if (monthIsFull(price.month)) return monthLine(price.month);
  return `${priceLine(price)} ${monthLine(price.month)}`;
}

export function writingUnderway(job: Pick<Job, 'state'> | null | undefined): boolean {
  return job?.state === 'queued' || job?.state === 'running';
}

/** What the person waits for. */
export function writingLine({ state, writerId }: Job, writers: readonly Writer[]): string {
  const name = writers.find(({ id }) => id === writerId)?.name ?? text('theModel');
  if (state === 'queued') return text('writingQueued', { name });
  if (state === 'running') return text('writingRunning', { name });
  if (state === 'done') return text('writingDone', { name });
  return text('writingFailed');
}

interface Queue {
  items: readonly { id: string; writing: Pick<Job, 'state'> | null }[];
}

/** The headlines of the queue a model is writing right now. */
export function beingWritten(queue: Queue | undefined): string[] {
  const items = queue?.items ?? [];
  return items.filter(({ writing }) => writingUnderway(writing)).map(({ id }) => id);
}

/** Whether a headline stopped being written since. It left a draft, or a failure, behind. */
export function finishedWriting(before: Queue | undefined, next: Queue): boolean {
  const still = new Set(beingWritten(next));
  return beingWritten(before).some((id) => !still.has(id));
}
