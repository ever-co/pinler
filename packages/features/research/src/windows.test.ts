// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { offsetOf, problemOf, recentWindows, type Windows } from './windows.ts';

const windows: Windows = {
  baselineFrom: '2025-01-01',
  baselineTo: '2025-01-31',
  currentFrom: '2025-02-01',
  currentTo: '2025-02-28',
};

test('the first comparison takes the last two whole weeks', () => {
  expect(recentWindows(Date.parse('2025-03-15T00:30:00Z'))).toEqual({
    baselineFrom: '2025-03-01',
    baselineTo: '2025-03-07',
    currentFrom: '2025-03-08',
    currentTo: '2025-03-14',
  });
});

test.each([
  ['no day', { baselineFrom: '' }, 'windowDates'],
  ['a day the month does not have', { baselineTo: '2025-02-30' }, 'windowDates'],
  ['the year 0', { baselineFrom: '0000-01-01' }, 'windowDates'],
  ['a baseline that ends before it starts', { baselineTo: '2024-12-31' }, 'baselineBackwards'],
  ['a current window that ends before it starts', { currentTo: '2025-01-31' }, 'currentBackwards'],
  ['a baseline of 366 days', { baselineFrom: '2024-02-01' }, 'windowTooLong'],
  ['a current window of 366 days', { currentTo: '2026-02-01' }, 'windowTooLong'],
  ['two windows with a day in common', { baselineTo: '2025-02-01' }, 'windowsMeet'],
] as const)('refuses %s', (_what, change, problem) => {
  expect(problemOf({ ...windows, ...change })).toBe(problem);
});

test('takes windows of one day and of 365, both ends counted', () => {
  expect(problemOf(windows)).toBeUndefined();
  expect(problemOf({ ...windows, baselineFrom: '2025-01-31' })).toBeUndefined();
  expect(problemOf({ ...windows, baselineFrom: '2024-02-02' })).toBeUndefined();
});

test.each([
  [undefined, 0],
  ['20', 20],
  ['-10', 0],
  ['1.5', 0],
  ['next', 0],
])('the offset %s in an address is %s', (given, offset) => {
  expect(offsetOf(given)).toBe(offset);
});
