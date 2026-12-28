// SPDX-License-Identifier: Apache-2.0
// Days as plain text, `2026-12-08`. A day belongs to the calendar of a place, so the place is asked once, when a moment
// becomes a day. From then on a day is only a name: no clock change can make one longer, twice there or missing.
import type { Formats } from '@ever-pinler/runtime-strings';

/** `2026-12-08`. A week is named by its first day, and so is a month. */
export type Day = string;

/** How far apart two places of a time axis are. */
export type Step = 'day' | 'week' | 'month';

export interface Span {
  from: Day;
  to: Day;
  step?: Step;
}

const dayLength = 86_400_000;
const written = /^\d{4}-\d{2}-\d{2}$/;

function timeOf(day: Day): Date {
  const time = new Date(`${day}T00:00:00Z`);
  const isDay = written.test(day) && !Number.isNaN(time.getTime());
  if (!isDay) throw new Error(`"${day}" is not a day like 2026-12-08.`);
  return time;
}

const dayAt = (time: Date): Day => time.toISOString().slice(0, 10);

export function addDays(day: Day, count: number): Day {
  return dayAt(new Date(timeOf(day).getTime() + count * dayLength));
}

/** The day after the last one of this step, which begins the next step. */
function next(day: Day, step: Step): Day {
  if (step === 'day') return addDays(day, 1);
  if (step === 'week') return addDays(day, 7);
  const time = timeOf(day);
  return dayAt(new Date(Date.UTC(time.getUTCFullYear(), time.getUTCMonth() + 1, 1)));
}

/** Every place of the axis from the first to the last, whether something was measured there or not. */
export function daysOf({ from, to, step = 'day' }: Span): Day[] {
  const last = timeOf(to).getTime();
  const days: Day[] = [];
  for (let day = from; timeOf(day).getTime() <= last; day = next(day, step)) days.push(day);
  return days;
}

const calendars = new Map<string, Intl.DateTimeFormat>();

function calendarOf(timeZone: string): Intl.DateTimeFormat {
  let calendar = calendars.get(timeZone);
  if (!calendar) {
    const parts = { year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', hourCycle: 'h23' } as const;
    calendar = new Intl.DateTimeFormat('en-US', { ...parts, timeZone });
    calendars.set(timeZone, calendar);
  }
  return calendar;
}

function partsOf(moment: string | number | Date, timeZone: string) {
  const parts = calendarOf(timeZone).formatToParts(new Date(moment));
  return new Map(parts.map(({ type, value }) => [type, value]));
}

/** The day a moment falls on in a place, such as `Europe/Sofia`. */
export function dayIn(moment: string | number | Date, timeZone: string): Day {
  const parts = partsOf(moment, timeZone);
  return `${parts.get('year')}-${parts.get('month')}-${parts.get('day')}`;
}

/** The hour of the day, 0 to 23, that a moment falls on in a place. */
export function hourIn(moment: string | number | Date, timeZone: string): number {
  return Number(partsOf(moment, timeZone).get('hour'));
}

/** 0 for Monday to 6 for Sunday. */
export function weekdayOf(day: Day): number {
  return (timeOf(day).getUTCDay() + 6) % 7;
}

/** The last `count` whole days of a place. Today is not over, so it is left out. */
export function lastDays(count: number, timeZone: string, now: string | number | Date = Date.now()): Span {
  const yesterday = addDays(dayIn(now, timeZone), -1);
  return { from: addDays(yesterday, 1 - count), to: yesterday };
}

/**
 * What was measured on each day, in the order of the days. A day without a row is `null`, which every chart draws as a
 * gap. A count of nothing is a row with 0.
 */
export function valuesOn<Row>(
  days: readonly Day[],
  rows: readonly Row[],
  day: (row: Row) => Day,
  value: (row: Row) => number | null | undefined,
): (number | null)[] {
  const byDay = new Map(rows.map((row) => [day(row), value(row) ?? null]));
  return days.map((one) => byDay.get(one) ?? null);
}

// A day has no time of its own, so it is written in the calendar it is kept in.
const asKept = { timeZone: 'UTC' } as const;
const inFull = { ...asKept, year: 'numeric', month: 'short', day: 'numeric' } as const;
const monthInFull = { ...asKept, year: 'numeric', month: 'long' } as const;
const shortForms = {
  day: { ...asKept, month: 'short', day: 'numeric' },
  week: { ...asKept, month: 'short', day: 'numeric' },
  month: { ...asKept, month: 'short' },
} as const;

/** A day as a tooltip and a table name it: `Dec 8, 2026`, or `December 2026` for a month. */
export function nameOfDay(day: Day, step: Step, formats: Formats): string {
  const form = step === 'month' ? monthInFull : inFull;
  return formats.moment(timeOf(day), form);
}

/** A day as an axis names it: `Dec 8`, or `Dec` for a month. January says which year it begins. */
export function shortNameOfDay(day: Day, step: Step, formats: Formats): string {
  const beginsYear = step === 'month' && day.slice(5, 7) === '01';
  const form = beginsYear ? { ...asKept, year: 'numeric' } as const : shortForms[step];
  return formats.moment(timeOf(day), form);
}
