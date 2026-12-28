// SPDX-License-Identifier: Apache-2.0
import type { SiteAuthority } from '@ever-pinler/runtime-api-client/api';
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

type Reading = SiteAuthority['latest'];

/** A score reads against its scale. One without a scale says nothing. */
export function scoreText({ rank, rankScale }: Pick<Reading, 'rank' | 'rankScale'>): string {
  const highest = rankScale?.[1];
  if (rank === null || rank === undefined || highest === undefined) return text('notReported');
  return text('outOf', { value: inBrowserLanguage.number(rank), whole: inBrowserLanguage.number(highest) });
}

/** A count the supplier left out is not a zero. */
export function countText(count: number | null | undefined): string {
  if (count === null || count === undefined) return text('notReported');
  return inBrowserLanguage.number(count);
}

/** A change since the reading before, with its sign. Nothing to compare with is a dash. */
export function changeText(change: number | null | undefined): string {
  if (change === null || change === undefined) return '—';
  const sign = change > 0 ? '+' : '';
  return `${sign}${inBrowserLanguage.number(change)}`;
}

const dayWords = { dateStyle: 'medium', timeZone: 'UTC' } as const;

/** Which site was measured, when and by whom. The day is the one of UTC, as the supplier dates it. */
export function measuredLine({ site, latest }: Pick<SiteAuthority, 'site' | 'latest'>, supplier: string): string {
  return text('measuredOn', { site, day: inBrowserLanguage.moment(latest.measuredAt, dayWords), supplier });
}
