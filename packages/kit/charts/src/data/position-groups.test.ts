// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { countPositions, groupOf } from './position-groups.ts';

test('every position has one group, at its edges too', () => {
  expect([1, 3, 4, 10, 11, 20, 21, 50, 51, 100].map(groupOf)).toEqual([
    'top3', 'top3', 'top10', 'top10', 'top20', 'top20', 'top50', 'top50', 'top100', 'top100',
  ]);
  expect(groupOf(101)).toBeUndefined();
});

test('a keyword that was not found is counted apart', () => {
  expect(countPositions([1, 2, 9, null, 33, 140])).toEqual({ top3: 2, top10: 1, top20: 0, top50: 1, top100: 0, notFound: 2 });
});
