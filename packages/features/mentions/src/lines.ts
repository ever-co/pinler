// SPDX-License-Identifier: Apache-2.0
import { inBrowserLanguage } from '@ever-pinler/runtime-strings';
import { text } from './texts/texts.ts';

/** What a person typed one item per line, without blank lines and the spaces around each. */
export function linesOf(typed: string): string[] {
  return typed
    .split(/\r?\n/)
    .map((line) => line.trim())
    .filter(Boolean);
}

/** A day as the browser of the person writes it, such as "Dec 20, 2026". */
export const dayOf = (moment: string | number) => inBrowserLanguage.moment(new Date(moment), { dateStyle: 'medium' });

/** The entries one page of a list shows. */
export const pageSize = 20;

/** Which entries of a list are in view, such as "21–40 of 45". Nothing for an empty page. */
export function pageRange(list: { offset: number; total: number }, shown: number): string {
  if (shown === 0) return '';
  return text('pageRange', { first: list.offset + 1, last: list.offset + shown, total: list.total });
}
