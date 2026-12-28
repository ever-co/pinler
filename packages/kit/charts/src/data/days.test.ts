// SPDX-License-Identifier: Apache-2.0
import { inEnglish } from '@ever-pinler/runtime-strings';
import { expect, test } from 'vitest';
import { addDays, dayIn, daysOf, hourIn, lastDays, nameOfDay, shortNameOfDay, valuesOn, weekdayOf } from './days.ts';

test('a moment belongs to the day of the place, not to the day of the computer', () => {
  const lateInUtc = '2026-12-08T23:30:00Z';
  expect(dayIn(lateInUtc, 'UTC')).toBe('2026-12-08');
  expect(dayIn(lateInUtc, 'Europe/Sofia')).toBe('2026-12-09');
  expect(dayIn('2026-12-08T03:00:00Z', 'America/Los_Angeles')).toBe('2026-12-07');
  expect(hourIn(lateInUtc, 'Europe/Sofia')).toBe(1);
  expect(hourIn('2026-12-08T00:10:00Z', 'UTC')).toBe(0);
});

test('a clock change makes no day longer, twice there or missing', () => {
  // Sofia moves its clocks on 25 October 2026 and on 28 March 2027.
  expect(daysOf({ from: '2026-10-24', to: '2026-10-27' })).toEqual(['2026-10-24', '2026-10-25', '2026-10-26', '2026-10-27']);
  expect(daysOf({ from: '2027-03-27', to: '2027-03-29' })).toEqual(['2027-03-27', '2027-03-28', '2027-03-29']);
  expect(dayIn('2026-10-25T00:30:00Z', 'Europe/Sofia')).toBe('2026-10-25');
  expect(dayIn('2026-10-25T01:30:00Z', 'Europe/Sofia')).toBe('2026-10-25');
});

test('weeks and months are named by their first day', () => {
  expect(daysOf({ from: '2026-11-30', to: '2026-12-20', step: 'week' })).toEqual(['2026-11-30', '2026-12-07', '2026-12-14']);
  expect(daysOf({ from: '2026-11-01', to: '2027-01-31', step: 'month' })).toEqual(['2026-11-01', '2026-12-01', '2027-01-01']);
});

test('the last days end yesterday, because today is not over', () => {
  expect(lastDays(7, 'UTC', '2026-12-20T10:00:00Z')).toEqual({ from: '2026-12-13', to: '2026-12-19' });
  expect(lastDays(1, 'Pacific/Auckland', '2026-12-20T12:00:00Z')).toEqual({ from: '2026-12-20', to: '2026-12-20' });
});

test('a day without a row is a gap and a row with 0 is a 0', () => {
  const days = daysOf({ from: '2026-12-01', to: '2026-12-04' });
  const rows = [
    { date: '2026-12-01', clicks: 4 },
    { date: '2026-12-03', clicks: 0 },
    { date: '2026-12-04', clicks: null },
  ];
  expect(valuesOn(days, rows, (row) => row.date, (row) => row.clicks)).toEqual([4, null, 0, null]);
});

test('names of days', () => {
  expect(nameOfDay('2026-12-08', 'day', inEnglish)).toBe('Dec 8, 2026');
  expect(nameOfDay('2026-12-01', 'month', inEnglish)).toBe('December 2026');
  expect(shortNameOfDay('2026-12-08', 'week', inEnglish)).toBe('Dec 8');
  expect(shortNameOfDay('2026-12-01', 'month', inEnglish)).toBe('Dec');
  expect(shortNameOfDay('2027-01-01', 'month', inEnglish)).toBe('2027');
  expect(weekdayOf('2026-12-07')).toBe(0);
  expect(weekdayOf('2026-12-13')).toBe(6);
  expect(addDays('2026-12-31', 1)).toBe('2027-01-01');
  expect(() => addDays('12/31/2026', 1)).toThrow('is not a day');
});
