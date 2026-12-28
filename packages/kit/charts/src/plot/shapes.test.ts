// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { barPath } from './shapes.ts';

test('a bar is round at its end and square at its foot', () => {
  expect(barPath(10, 20, 12, 30, true)).toBe('M10,50 V24 Q10,20 14,20 H18 Q22,20 22,24 V50 Z');
  expect(barPath(10, 20, 12, 30, false)).toBe('M10,50 V20 Q10,20 10,20 H22 Q22,20 22,20 V50 Z');
});

test('a short bar keeps its corners inside', () => {
  expect(barPath(0, 0, 4, 1, true)).toBe('M0,1 V1 Q0,0 1,0 H3 Q4,0 4,1 V1 Z');
  expect(barPath(0, 0, 4, 0, true)).toBe('');
});
