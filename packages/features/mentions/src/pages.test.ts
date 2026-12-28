// SPDX-License-Identifier: Apache-2.0
import type { CitedPage, CitedPageCheck } from '@ever-pinler/runtime-api-client/api';
import { displayTime } from '@ever-pinler/runtime-strings';
import { beforeAll, expect, test } from 'vitest';
import {
  missesProduct,
  ownerLine,
  ownerOf,
  pageFacts,
  pageName,
  readingLines,
  whoseChoices,
  whoseLabel,
  whoseOf,
  windowOf,
} from './pages.ts';
import { mentionsTexts } from './texts/texts.ts';

beforeAll(() => mentionsTexts.load());

const reading = (change: Partial<CitedPageCheck>): CitedPageCheck => ({
  state: 'found',
  linksProduct: false,
  mentionsProduct: false,
  competitorsLinked: [],
  competitorsMentioned: [],
  checkedAt: '2026-12-08T10:00:00.000Z',
  ...change,
});
const citedAt = '2026-12-08T10:00:00.000Z';
const page: CitedPage = {
  pageId: 'a'.repeat(64),
  url: 'https://blog.example.org/best-booking',
  host: 'blog.example.org',
  title: 'The best booking apps',
  citations: 3,
  questionCount: 2,
  questions: [],
  engines: ['Search answers', 'Chat'],
  owner: 'other',
  competitor: null,
  firstCitedAt: citedAt,
  lastCitedAt: citedAt,
  evidence: { runId: 'r', observation: 0 },
  check: null,
};

test('a page reading says what it found about the product and its competitors', () => {
  const linked = reading({
    linksProduct: true,
    mentionsProduct: true,
    competitorsLinked: ['rival.example'],
    competitorsMentioned: ['rival.example', 'bookfast.example'],
  });
  expect(readingLines(linked, page.url)).toEqual(['Links to your product.', 'Links rival.example.', 'Names bookfast.example.']);
  expect(readingLines(reading({ mentionsProduct: true }), page.url)).toEqual(['Names your product without a link.']);
  expect(readingLines(reading({}), page.url)).toEqual(['Does not name or link your product.']);
  expect(readingLines(reading({ state: 'gone' }), page.url)).toEqual(['The page is gone: its site answers that it no longer exists.']);
  expect(readingLines(reading({ state: 'unreadable' }), page.url)).toEqual([
    'The page could not be read: its site refused, took too long or sent something other than a web page.',
  ]);
});

test('an http page reads as unreadable because Pinler reads only https pages', () => {
  const unreadable = reading({ state: 'unreadable' });
  const onlyHttps = ['Pinler reads only https pages, and this one is http. Open it to read it yourself.'];
  expect(readingLines(unreadable, 'http://blog.example.org/best-booking')).toEqual(onlyHttps);
  expect(readingLines(unreadable, 'HTTP://blog.example.org/')).toEqual(onlyHttps);
  expect(readingLines(reading({ state: 'gone' }), 'http://blog.example.org/')[0]).toMatch(/^The page is gone/);
});

test('a page misses the product when it names competitors and leaves the product out', () => {
  expect(missesProduct(reading({ competitorsMentioned: ['rival.example'] }))).toBe(true);
  expect(missesProduct(reading({ competitorsLinked: ['rival.example'], mentionsProduct: true }))).toBe(false);
  expect(missesProduct(reading({}))).toBe(false);
  expect(missesProduct(reading({ state: 'gone', competitorsLinked: ['rival.example'] }))).toBe(false);
  expect(missesProduct(null)).toBe(false);
});

test('the facts of a page name its site only beside a title', () => {
  const last = `Last cited ${displayTime(citedAt)}`;
  expect(pageFacts(page)).toBe(`blog.example.org · Cited 3 times for 2 questions · Search answers, Chat · ${last}`);
  const untitled = { ...page, title: null, citations: 1, questionCount: 1, engines: [] };
  expect(pageName(untitled)).toBe('blog.example.org');
  expect(pageFacts(untitled)).toBe(`Cited once for 1 question · ${last}`);
  expect(pageName({ ...untitled, host: null })).toBe(page.url);
});

test('a page says whose it is, and a competitor by its site', () => {
  expect(ownerLine(page)).toBe('Other site');
  expect(ownerLine({ owner: 'project', competitor: null })).toBe('Your site');
  expect(ownerLine({ owner: 'competitor', competitor: 'rival.example' })).toBe('Competitor · rival.example');
});

test('the filters start with every page of the last 90 days', () => {
  expect(whoseChoices.map(whoseLabel)).toEqual(['All pages', 'Other sites', 'Competitors', 'Your site']);
  expect(whoseOf('nobody')).toBe('');
  expect(ownerOf('')).toBeUndefined();
  expect(ownerOf('competitor')).toBe('competitor');
  expect(windowOf('')).toBe(90);
  expect(windowOf('365')).toBe(365);
});
