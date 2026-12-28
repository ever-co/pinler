// SPDX-License-Identifier: Apache-2.0
import type { NativeChoice } from '@ever-pinler/kit-ui';
import { text } from './texts/texts.ts';

const known = ['60', '1440', '10080', '43200'] as const;
/** A check repeats every day unless a person picks another interval. */
export const usualInterval = '1440';

/** How often a check may repeat, in minutes, to pick from. */
export const intervalChoices = (): NativeChoice[] => known.map((minutes) => ({ value: minutes, label: text(`every.${minutes}`) }));

const hour = 60;
const day = 24 * hour;
const week = 7 * day;

/** How often a check repeats, as a person says it. */
export function intervalName(minutes: number): string {
  if (minutes === week) return text('eachWeek');
  if (minutes % day === 0) return text('eachDays', { count: minutes / day });
  if (minutes % hour === 0) return text('eachHours', { count: minutes / hour });
  return text('eachMinutes', { count: minutes });
}
