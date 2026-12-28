// SPDX-License-Identifier: Apache-2.0
import { inEnglish } from '@ever-pinler/runtime-strings';
import { expect, test } from 'vitest';
import { axisNumbers, differenceOf, inFull, inShort, positions, shares } from './numbers.ts';

test('one axis writes all its numbers the same way', () => {
  expect(axisNumbers([0, 500, 1000], inEnglish)).toEqual(['0', '500', '1,000']);
  expect(axisNumbers([0, 5000, 10000], inEnglish)).toEqual(['0', '5K', '10K']);
  expect(axisNumbers([0, 0.25, 0.5], inEnglish, shares)).toEqual(['0%', '25%', '50%']);
  expect(axisNumbers([0, 0.005, 0.01], inEnglish, shares)).toEqual(['0%', '0.5%', '1%']);
});

test('a value nobody measured is a dash and never 0', () => {
  expect(inFull(null, inEnglish)).toBe('—');
  expect(inFull(0, inEnglish)).toBe('0');
  expect(inFull(0.4567, inEnglish, shares)).toBe('45.7%');
  expect(inShort(12_940, inEnglish)).toBe('12.9K');
});

test('a difference is a part of the earlier value, or the plain number', () => {
  expect(differenceOf(200, 224, 'relative', inEnglish)).toEqual({ direction: 'up', amount: '12%' });
  expect(differenceOf(1000, 985, 'relative', inEnglish)).toEqual({ direction: 'down', amount: '1.5%' });
  expect(differenceOf(8.4, 6.1, 'plain', inEnglish, positions)).toEqual({ direction: 'down', amount: '2.3' });
  expect(differenceOf(5, 5, 'relative', inEnglish)).toEqual({ direction: 'same', amount: '0%' });
  expect(differenceOf(0, 12, 'relative', inEnglish)).toEqual({ direction: 'up', amount: '12' });
});

test('two values that read the same are the same, and a small difference is never told as 0', () => {
  expect(differenceOf(0.0312, 0.0313, 'plain', inEnglish, shares).direction).toBe('same');
  expect(differenceOf(0.0314, 0.0316, 'plain', inEnglish, shares)).toEqual({ direction: 'up', amount: '0.02%' });
  expect(differenceOf(14.24, 14.26, 'plain', inEnglish, positions)).toEqual({ direction: 'up', amount: '0.02' });
  expect(differenceOf(100_000, 99_980, 'relative', inEnglish)).toEqual({ direction: 'down', amount: '0.02%' });
});
