// SPDX-License-Identifier: Apache-2.0
import { expect, test } from 'vitest';
import { beginningOf } from './long.ts';

test('a value a person reads at a glance stands there whole', () => {
  expect(beginningOf('Harbor Cafe')).toBeUndefined();
  expect(beginningOf('x'.repeat(480))).toBeUndefined();
  expect(beginningOf('😀'.repeat(480)), 'counted by character').toBeUndefined();
});

test('a long value says how much of it is not on the screen yet', () => {
  expect(beginningOf('x'.repeat(481))).toEqual({ beginning: 'x'.repeat(400), more: 81 });
  expect(beginningOf(`${'x'.repeat(398)}  ${'y'.repeat(1000)}`)).toEqual({ beginning: 'x'.repeat(398), more: 1000 });
  expect(beginningOf('😀'.repeat(500))?.beginning, 'no emoji is cut in half').toBe('😀'.repeat(400));
});
