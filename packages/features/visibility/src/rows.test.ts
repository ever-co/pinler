// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { sorted } from './rows.ts';

const figure = (value: number) => ({ value, low: value, high: value, answers: 90, pairs: 3, few: false, before: value, changed: false });
const names: Record<string, string> = { CH: 'Switzerland', DE: 'Germany', US: 'United States' };
const rows = [
  { key: 'CH', answers: 12, visibility: null },
  { key: 'US', answers: 90, visibility: figure(0) },
  { key: 'DE', answers: 90, visibility: figure(0.4) },
];
const keys = (order: Parameters<typeof sorted>[1]) => sorted(rows, order, (row) => names[row.key] ?? row.key).map((row) => row.key);

test('a row nobody has read stands last whichever share comes first', () => {
  expect(keys('most')).toEqual(['DE', 'US', 'CH']);
  expect(keys('least')).toEqual(['US', 'DE', 'CH']);
});

test('the order by name follows the names a person reads, not the codes behind them', () => {
  expect(keys('name')).toEqual(['DE', 'CH', 'US']);
});
