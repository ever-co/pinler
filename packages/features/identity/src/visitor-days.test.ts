// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { identityTexts } from './texts/texts.ts';
import { keptFor } from './visitor-days.ts';

beforeAll(() => identityTexts.load());

const now = Date.parse('2026-12-22T10:00:00Z');

test.each([
  ['2026-12-29T09:59:58Z', 'for 7 more days'],
  ['2026-12-24T10:00:00Z', 'for 2 more days'],
  ['2026-12-23T10:00:01Z', 'for 2 more days'],
  ['2026-12-23T10:00:00Z', 'until tomorrow'],
  ['2026-12-22T10:40:00Z', 'until tomorrow'],
  ['2026-12-22T09:00:00Z', 'until tomorrow'],
])('a workspace that ends at %s is kept %s', (expiresAt, words) => {
  expect(keptFor(expiresAt, now)).toBe(words);
});
