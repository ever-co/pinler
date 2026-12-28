// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { kindLabel, kindWritten } from './kinds.ts';
import { visibilityTexts } from './texts/texts.ts';

beforeAll(() => visibilityTexts.load());

test('a kind saved as it is shown stays the kind it is', () => {
  for (const kind of ['directory', 'public', 'social', 'news', 'other', 'Partner sites']) {
    expect(kindWritten(kindLabel(kind))).toBe(kind);
  }
});

test('an empty field names no kind, and other words stand as written', () => {
  expect(kindWritten('  ')).toBeNull();
  expect(kindWritten(' Partner sites ')).toBe('Partner sites');
});
