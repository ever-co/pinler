// SPDX-License-Identifier: Apache-2.0
// The rules and the lines of what the articles cover, apart from their screen.
import type { ContentPeriod, ContentSettings } from '@ever-pinler/runtime-api-client/api';
import { text } from '../texts/texts.ts';

export const contentPeriods = ['day', 'week', 'month'] as const satisfies readonly ContentPeriod[];

/** How many entries a list of the settings holds. */
export const mostEntries = 50;

/** What a person typed between commas, without the spaces around each. */
export function listFrom(typed: string): string[] {
  return typed
    .split(',')
    .map((entry) => entry.trim())
    .filter(Boolean);
}

/** What keeps a list from being saved, or nothing. */
export function listProblem(entries: readonly string[]): string | undefined {
  const extra = entries.length - mostEntries;
  if (extra <= 0) return undefined;
  return text('tooManyEntries', { extra });
}

export function paceLabel(count: number, period: ContentPeriod): string {
  if (count === 0) return text('paceNone');
  return text('paceOf', { count, period: text(`each.${period}`) });
}

type LinkChoice = Pick<ContentSettings, 'nofollowExternalLinks' | 'followedDomains'>;

export function externalLinksLabel({ nofollowExternalLinks, followedDomains }: LinkChoice): string {
  if (!nofollowExternalLinks) return text('linksFollowed');
  if (followedDomains.length === 0) return text('linksNofollow');
  return text('linksNofollowExcept', { sites: followedDomains.join(', ') });
}
