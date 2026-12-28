// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { cut, noteOf } from './prospect-note.ts';
import { visibilityTexts } from './texts/texts.ts';

beforeAll(() => visibilityTexts.load());

test('the note of a prospect holds the prompt and the passage, and never more than a prospect keeps', () => {
  expect(noteOf('Best salon app', ' Birch  leads\nthe list. ')).toBe('Cited for "Best salon app". The answer says: "Birch leads the list."');
  expect(noteOf('Best salon app')).toBe('Cited for "Best salon app", in an answer that names a competitor and not you.');
  const long = noteOf('word '.repeat(80), 'passage '.repeat(200));
  expect(long.length).toBeLessThanOrEqual(300);
  expect(long).toMatch(/passage…"$/);
});

test('a text is cut after a whole word, and inside one that is too long itself', () => {
  expect(cut('one two three', 9)).toBe('one two…');
  expect(cut('a'.repeat(20), 10)).toBe(`${'a'.repeat(9)}…`);
});
