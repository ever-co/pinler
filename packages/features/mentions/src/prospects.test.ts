// SPDX-License-Identifier: Apache-2.0
import type { Prospect, ProspectReading } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import {
  importLine,
  importProblem,
  languageLine,
  languageList,
  languageProblem,
  movedLine,
  prospectLines,
  prospectName,
  reasonKinds,
  reasonLabel,
  reasonOf,
  refreshLine,
  stateOf,
  targetingKinds,
} from './prospects.ts';
import { mentionsTexts } from './texts/texts.ts';

beforeAll(() => mentionsTexts.load());

const reading = (change: Partial<ProspectReading>): ProspectReading => ({
  state: 'found',
  linksProduct: false,
  mentionsProduct: false,
  competitorsLinked: [],
  competitorsMentioned: [],
  language: 'en',
  checkedAt: '2026-12-08T12:00:00.000Z',
  ...change,
});
const prospect = (change: Partial<Prospect>): Prospect => ({
  id: 'p',
  address: 'https://blog.example.org/best-tools',
  host: 'blog.example.org',
  site: false,
  title: null,
  state: 'open',
  skipReason: null,
  reasons: [],
  reading: null,
  createdAt: '',
  updatedAt: '',
  ...change,
});

test('a search for prospects says what it found, or where prospects come from', () => {
  expect(refreshLine({ added: 4, updated: 0, leftOut: 0 })).toBe('Found 4 new prospects.');
  expect(refreshLine({ added: 1, updated: 1, leftOut: 2 })).toBe(
    'Found 1 new prospect. 1 known prospect has a new reason or reading. Skipped 2 open prospects your targeting leaves out.',
  );
  expect(refreshLine({ added: 0, updated: 3, leftOut: 0 })).toBe('3 known prospects have a new reason or reading.');
  expect(refreshLine({ added: 0, updated: 0, leftOut: 0 })).toBe(
    'No new prospects. Pinler finds them in the pages answers cite, link gap runs and search result runs: run more of those, then look again.',
  );
});

test('an import says what was added and what was refused', () => {
  expect(importLine({ added: 2, updated: 1, refused: [] })).toBe('Added 2 prospects. 1 address was already a prospect.');
  expect(importLine({ added: 0, updated: 2, refused: [] })).toBe('2 addresses were already a prospect.');
  expect(importLine({ added: 0, updated: 0, refused: [{ line: 'x', reason: 'Not a web address.' }] })).toBe('Refused 1 line:');
  expect(importLine({ added: 0, updated: 0, refused: [] })).toBe('Nothing to import.');
});

test('an import of nothing or of more than 200 lines is held back', () => {
  const lines = (count: number) => Array.from({ length: count }, (_line, place) => `site-${place}.example`);
  expect(importProblem([])).toBe('Paste at least one address.');
  expect(importProblem(lines(200))).toBeUndefined();
  expect(importProblem(lines(203))).toBe('Import 200 addresses at most at a time: remove 3.');
});

test('the targeting offers every reason but the one that follows a reading, and the filter offers them all', () => {
  expect(targetingKinds).toEqual(['cited', 'link-gap', 'ranking-list', 'imported']);
  expect(reasonKinds).toEqual(['cited', 'leaves-you-out', 'link-gap', 'ranking-list', 'imported']);
  expect(reasonKinds.map(reasonLabel)).toEqual(['Cited by answers', 'Leaves you out', 'Links to a competitor', 'Ranks as a list', 'Imported']);
  expect(reasonOf('leaves-you-out')).toBe('leaves-you-out');
  expect(reasonOf('')).toBeUndefined();
  expect(stateOf('')).toBe('open');
});

test('languages are typed as codes, with commas or spaces', () => {
  expect(languageList(' EN, fr  de,,en ')).toEqual(['en', 'fr', 'de']);
  expect(languageList('')).toEqual([]);
  expect(languageProblem(['en', 'fr'])).toBeUndefined();
  expect(languageProblem(['en', 'english'])).toBe(
    'Give each language as its two or three letter code, such as en or fr. "english" is not one.',
  );
  const codes = Array.from({ length: 21 }, (_code, place) => `a${String.fromCharCode(97 + place)}`);
  expect(languageProblem(codes)).toBe('Keep 20 languages at most.');
});

test('a reading says its language', () => {
  expect(languageLine(reading({}))).toBe('Written in en.');
  expect(languageLine(reading({ language: null }))).toBeUndefined();
  expect(languageLine(reading({ state: 'gone' }))).toBeUndefined();
  expect(prospectLines(reading({}), 'https://blog.example.org/')).toEqual(['Does not name or link your product.', 'Written in en.']);
});

test('a prospect that changes state says where it went', () => {
  expect(movedLine(prospect({ state: 'shortlisted', title: 'Best tools' }))).toBe('Shortlisted Best tools. It is under Shortlisted now.');
  expect(movedLine(prospect({ state: 'skipped' }))).toBe('Skipped blog.example.org/best-tools. It is under Skipped now.');
  expect(movedLine(prospect({ state: 'open' }))).toBe('Reopened blog.example.org/best-tools. It is under Open now.');
});

test('a prospect reads as its title, its site or its address', () => {
  expect(prospectName(prospect({ title: 'Best tools' }))).toBe('Best tools');
  expect(prospectName(prospect({ site: true, address: 'https://example.org/', host: 'example.org' }))).toBe('example.org');
  expect(prospectName(prospect({}))).toBe('blog.example.org/best-tools');
});
