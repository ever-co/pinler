// SPDX-License-Identifier: Apache-2.0
import type { NativeChoice } from '@ever-pinler/kit-ui';
import type { Schedule } from '@ever-pinler/runtime-api-client/api';
import { text } from './texts/texts.ts';

const known = ['60', '1440', '10080', '43200'] as const;
/** A check repeats every day unless a person picks another interval. */
export const usualInterval = '1440';

/** How often a check may repeat, in minutes, to pick from. */
export const intervalChoices = (): NativeChoice[] => known.map((minutes) => ({ value: minutes, label: text(`every.${minutes}`) }));

const hour = 60;
const day = 24 * hour;
const week = 7 * day;

export const isWholeDays = (minutes: number) => minutes % day === 0;
export const isWholeWeeks = (minutes: number) => minutes % week === 0;

/** How often a check repeats, as a person says it. */
export function intervalName(minutes: number): string {
  if (minutes === week) return text('eachWeek');
  if (isWholeDays(minutes)) return text('eachDays', { count: minutes / day });
  if (minutes % hour === 0) return text('eachHours', { count: minutes / hour });
  return text('eachMinutes', { count: minutes });
}

/** How often a schedule runs, with the hour and the day somebody chose for it. */
export function repeatName({ intervalMinutes, at }: Pick<Schedule, 'intervalMinutes' | 'at'>): string {
  const interval = intervalName(intervalMinutes);
  if (!at) return interval;
  if (!at.weekday) return text('intervalAt', { interval, time: at.time });
  return text('intervalOnDay', { interval, weekday: text(`weekday.${at.weekday}`), time: at.time });
}
