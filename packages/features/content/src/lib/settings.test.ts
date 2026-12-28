// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import { externalLinksLabel, listProblem, paceLabel } from './settings.ts';

beforeAll(() => contentTexts.load());

test('the links setting names the sites that stay followed', () => {
  const followedDomains = ['partner.example', 'docs.vendor.example'];
  expect(externalLinksLabel({ nofollowExternalLinks: false, followedDomains: ['partner.example'] })).toBe('Followed');
  expect(externalLinksLabel({ nofollowExternalLinks: true, followedDomains: [] })).toBe('Marked nofollow');
  expect(externalLinksLabel({ nofollowExternalLinks: true, followedDomains })).toBe(
    'Marked nofollow, except partner.example, docs.vendor.example',
  );
});

test('the pace reads as a sentence and 0 says nothing is written on its own', () => {
  expect(paceLabel(0, 'week')).toBe('Nothing is written on its own');
  expect(paceLabel(1, 'day')).toBe('One article a day');
  expect(paceLabel(3, 'week')).toBe('3 articles a week');
});

test('a list with more entries than are kept is refused instead of cut', () => {
  expect(listProblem([])).toBeUndefined();
  expect(listProblem(Array<string>(50).fill('a'))).toBeUndefined();
  expect(listProblem(Array<string>(53).fill('a'))).toBe('Keep 50 entries at most: remove 3.');
});
