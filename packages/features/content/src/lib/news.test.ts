// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import { newsWords, storyFacts, storyRefusal } from './news.ts';

beforeAll(() => contentTexts.load());

test('the news search runs on the first topic the site covers, or on the project name', () => {
  expect(newsWords([' ', ' salon no-shows '], 'Slotwise')).toBe('salon no-shows');
  expect(newsWords([], 'Slotwise')).toBe('Slotwise');
});

test('a story shows its publisher and day, and why it cannot be planned', () => {
  expect(storyFacts({ publisher: 'Example News', publishedAt: '2026-12-07T23:30:00Z' })).toBe('Example News · Dec 7, 2026');
  expect(storyFacts({ publisher: null, publishedAt: 'yesterday' })).toBe('');
  expect(storyFacts({ publisher: 'Example News', publishedAt: null })).toBe('Example News');
  const excluded = { excludedCompetitor: 'Acme Salons', headlineId: null };
  expect(storyRefusal(excluded)).toBe('From or about Acme Salons, which the content settings exclude.');
  expect(storyRefusal({ excludedCompetitor: null, headlineId: 'h1' })).toBe('Already in the writing queue.');
  expect(storyRefusal({ excludedCompetitor: null, headlineId: null })).toBeUndefined();
});
