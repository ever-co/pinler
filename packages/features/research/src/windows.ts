// SPDX-License-Identifier: Apache-2.0

/** The four days that bound the two windows of a comparison, in the order they are asked. */
export const windowKeys = ['baselineFrom', 'baselineTo', 'currentFrom', 'currentTo'] as const;

/** Two windows of days in UTC, each with its first and its last day. */
export type Windows = Record<(typeof windowKeys)[number], string>;

const day = 86_400_000;
const longestWindow = 365;

const dayOf = (moment: number) => new Date(moment).toISOString().slice(0, 10);
const startOf = (date: string) => Date.parse(`${date}T00:00:00Z`);

/** The last seven whole days, and the seven before them. Today is not over yet, so it is in neither. */
export function recentWindows(now = Date.now()): Windows {
  const daysAgo = (days: number) => dayOf(now - days * day);
  return { baselineFrom: daysAgo(14), baselineTo: daysAgo(8), currentFrom: daysAgo(7), currentTo: daysAgo(1) };
}

/** A day of the calendar, written as the address has it. `2025-02-30` is none. */
function isDay(date: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(date) || date.startsWith('0000-')) return false;
  const start = startOf(date);
  return Number.isFinite(start) && dayOf(start) === date;
}

/** The keys of the sentences that say what is wrong with two windows. */
export type WindowProblem = 'windowDates' | 'baselineBackwards' | 'currentBackwards' | 'windowTooLong' | 'windowsMeet';

/** What is wrong with two windows. Nothing when they can be compared. */
export function problemOf(windows: Windows): WindowProblem | undefined {
  if (!windowKeys.every((key) => isDay(windows[key]))) return 'windowDates';
  const { baselineFrom, baselineTo, currentFrom, currentTo } = windows;
  const isTooLong = (from: string, to: string) => startOf(to) - startOf(from) >= longestWindow * day;
  if (baselineTo < baselineFrom) return 'baselineBackwards';
  if (isTooLong(baselineFrom, baselineTo)) return 'windowTooLong';
  if (currentTo < currentFrom) return 'currentBackwards';
  if (isTooLong(currentFrom, currentTo)) return 'windowTooLong';
  if (baselineTo >= currentFrom) return 'windowsMeet';
  return undefined;
}

/** How many groups to skip, as an address says it. Anything but a whole number from zero is the first page. */
export function offsetOf(given: string | undefined): number {
  const offset = Number(given ?? 0);
  return Number.isSafeInteger(offset) && offset >= 0 ? offset : 0;
}
