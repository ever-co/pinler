// SPDX-License-Identifier: Apache-2.0
import { text } from './texts/texts.ts';

const dayLength = 24 * 60 * 60 * 1000;

/** How long the workspace of a visitor is still kept, in words. A day that has begun counts. */
export function keptFor(expiresAt: string, now: number = Date.now()): string {
  const left = new Date(expiresAt).getTime() - now;
  const days = Math.max(1, Math.ceil(left / dayLength));
  if (days === 1) return text('untilTomorrow');
  return text('forMoreDays', { days });
}
