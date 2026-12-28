// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { gapsOf, huesOf, largest, lonePlaces, measuredPlaces, type Series, smallest } from './series.ts';

const series = (id: string, values: Series['values'], more: Partial<Series> = {}): Series => ({ id, label: id, values, ...more });

test('a series keeps its colour when another one leaves', () => {
  const all = [series('clicks', []), series('before', [], { tone: 'rest' }), series('visits', [], { slot: 2 })];
  expect([...huesOf(all).values()]).toEqual(['slot1', 'rest', 'slot2']);
  expect(huesOf(all.slice(2)).get('visits')).toBe('slot2');
});

test('a ninth series is refused', () => {
  const nine = Array.from({ length: 9 }, (_, index) => series(String(index), []));
  expect(() => huesOf(nine)).toThrow('eight series');
  expect(huesOf(nine.slice(0, 8)).size).toBe(8);
});

test('what nobody measured counts as nothing, and 0 counts', () => {
  expect(largest([null, 0, 3, null])).toBe(3);
  expect(smallest([null, 0, 3])).toBe(0);
  expect(largest([null])).toBeUndefined();
  expect(smallest([])).toBeUndefined();
});

test('a gap is where no series has a value', () => {
  const one = series('one', [1, null, null, 4, null]);
  const other = series('other', [1, 2, null, null, null]);
  expect(gapsOf(5, [one, other])).toEqual([
    { first: 2, last: 2 },
    { first: 4, last: 4 },
  ]);
  expect(measuredPlaces(5, [one, other])).toBe(3);
});

test('a value between two gaps stands alone', () => {
  expect(lonePlaces([null, 5, null, 1, 2, null, 7])).toEqual([1, 6]);
});
