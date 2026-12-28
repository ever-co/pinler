// SPDX-License-Identifier: Apache-2.0
import { beforeAll, expect, test } from 'vitest';
import { contentTexts } from '../texts/texts.ts';
import {
  type ArticleCheck,
  type ArticleFacts,
  articleChanges,
  articleLine,
  checkKey,
  checksLabel,
  olderVersionLive,
  originLabel,
  sourcesProblem,
} from './articles.ts';
import { linesOf } from './headlines.ts';

beforeAll(() => contentTexts.load());

const article: ArticleFacts = { slug: 'salon-no-shows', wordCount: 1250, state: 'draft', revision: 2, publishedRevision: null };

test('article lines name the slug, words, state and version', () => {
  expect(articleLine(article)).toBe('/salon-no-shows · 1,250 words · Draft · version 2');
  const short: ArticleFacts = { ...article, wordCount: 1, state: 'approved', revision: 1 };
  expect(articleLine(short)).toBe('/salon-no-shows · 1 word · Approved · version 1');
});

test('article lines say which version sites show', () => {
  const live: ArticleFacts = { ...article, state: 'approved', publishedRevision: 2 };
  expect(articleLine(live)).toBe('/salon-no-shows · 1,250 words · Published · version 2');
  const edited: ArticleFacts = { ...live, state: 'draft', revision: 3 };
  expect(articleLine(edited)).toBe('/salon-no-shows · 1,250 words · Draft · version 3 · version 2 is live');
  expect(olderVersionLive(edited)).toBe(true);
  expect(olderVersionLive(live)).toBe(false);
  expect(olderVersionLive({ revision: 1, publishedRevision: null })).toBe(false);
});

test('each check of a list gets its own key, even when two share a code', () => {
  const quote = (passage: string): ArticleCheck => ({
    code: 'quote-not-on-page',
    severity: 'blocking',
    message: `Not on the page: ${passage}`,
  });
  const checks: ArticleCheck[] = [quote('a'), quote('b'), { code: 'long-pitch', severity: 'warning', message: 'Long.' }];
  expect(new Set(checks.map(checkKey)).size).toBe(checks.length);
});

test('checks read as what to fix and what to look at', () => {
  expect(checksLabel(0, 0)).toBe('All checks pass');
  expect(checksLabel(2, 1)).toBe('2 to fix, 1 warning');
  expect(checksLabel(0, 3)).toBe('3 warnings');
  expect(originLabel('agent')).toBe('your agent');
  expect(originLabel('pinler')).toBe('Pinler');
});

test('sources are one per line and only changed fields are saved', () => {
  expect(linesOf(' https://a.example \r\n\nhttps://b.example\n')).toEqual(['https://a.example', 'https://b.example']);
  const saved = { title: 'T', slug: 's', metaDescription: 'M', markdown: 'B', sources: ['https://a.example'] };
  expect(articleChanges(saved, { ...saved })).toEqual({});
  expect(articleChanges(saved, { ...saved, markdown: 'B2', sources: [] })).toEqual({ markdown: 'B2', sources: [] });
});

test('a form that only writes line breaks in its own way changed nothing', () => {
  const saved = { title: 'T', slug: 's', metaDescription: '', markdown: 'First.\r\n\r\nSecond.', sources: [] };
  expect(articleChanges(saved, { ...saved, markdown: 'First.\n\nSecond.' })).toEqual({});
  expect(articleChanges(saved, { ...saved, markdown: 'First.\nSecond.' })).toEqual({ markdown: 'First.\nSecond.' });
});

test('more than 50 sources are refused with a sentence', () => {
  const sources = Array.from({ length: 52 }, (_source, at) => `https://source-${at + 1}.example`);
  expect(sourcesProblem(sources.slice(0, 50))).toBeUndefined();
  expect(sourcesProblem(sources)).toBe('Keep 50 sources at most: remove 2.');
});
