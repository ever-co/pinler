// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { rowHeight, windowOf } from './window.ts';

test('a short table is drawn in full', () => {
  expect(windowOf(80, 500, 600)).toEqual({ first: 0, end: 80, above: 0, below: 0 });
});

test('a long table draws what is seen and a few rows around it', () => {
  const window = windowOf(10_000, 400 * rowHeight, 640);
  expect(window).toEqual({ first: 388, end: 428, above: 388 * rowHeight, below: (10_000 - 428) * rowHeight });
});

test('the top and the end of a long table', () => {
  expect(windowOf(10_000, 0, 640)).toMatchObject({ first: 0, end: 28, above: 0 });
  const end = windowOf(10_000, 9_990 * rowHeight, 640);
  expect(end).toMatchObject({ end: 10_000, below: 0 });
  expect(end.first).toBeLessThan(10_000 - 16);
});
