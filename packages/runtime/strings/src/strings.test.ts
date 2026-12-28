// SPDX-License-Identifier: Apache-2.0
import { describe, expect, test, vi } from 'vitest';
import { defineTexts, displayTime, fill, inBrowserLanguage, inEnglish, safeUrl } from './index.ts';

const entries = {
  plain: 'Loading projects…',
  named: '{owner}’s workspace',
  counted: { one: '{count} project', other: '{count} projects' },
} as const;

describe('texts', () => {
  test('are read after they are loaded, once', async () => {
    const fetchEnglish = vi.fn(async () => ({ default: entries }));
    const texts = defineTexts('sample', { en: fetchEnglish });
    expect(() => texts.text('plain')).toThrow('"sample"');
    await Promise.all([texts.load(), texts.load()]);
    expect(fetchEnglish).toHaveBeenCalledTimes(1);
    expect(texts.text('plain')).toBe('Loading projects…');
    expect(texts.text('named', { owner: 'Mara' })).toBe('Mara’s workspace');
  });

  test('follow the number', async () => {
    const texts = defineTexts('sample', { en: async () => ({ default: entries }) });
    await texts.load();
    expect(texts.text('counted', { count: 1 })).toBe('1 project');
    expect(texts.text('counted', { count: 0 })).toBe('0 projects');
  });

  test('can be fetched again after a lost connection', async () => {
    const fetchEnglish = vi.fn(async () => ({ default: entries }));
    fetchEnglish.mockRejectedValueOnce(new Error('offline'));
    const texts = defineTexts('sample', { en: fetchEnglish });
    await expect(texts.load()).rejects.toThrow('offline');
    await texts.load();
    expect(texts.text('plain')).toBe('Loading projects…');
  });

  test('refuse a place without a value', () => {
    expect(() => fill('{owner}’s workspace')).toThrow('"owner"');
  });
});

test('a missing or broken moment is a long dash (models.ts:103-109)', () => {
  expect(displayTime(null)).toBe('\u2014');
  expect(displayTime('')).toBe('\u2014');
  expect(displayTime('yesterday-ish')).toBe('\u2014');
  expect(displayTime('2026-12-14T10:00:00Z')).toContain('2026');
});

describe('dates and numbers', () => {
  const moment = '2026-12-14T10:05:00Z';
  const inUtc = { dateStyle: 'medium', timeStyle: 'short', timeZone: 'UTC' } as const;

  test.each([
    ['in fixed English', inEnglish],
    ['in the browser language', inBrowserLanguage],
  ])('%s, a missing or broken moment is a long dash', (_case, formats) => {
    expect(formats.moment(null)).toBe('\u2014');
    expect(formats.moment(undefined, inUtc)).toBe('\u2014');
    expect(formats.moment('')).toBe('\u2014');
    expect(formats.moment('next week', inUtc)).toBe('\u2014');
    expect(formats.moment(Number.NaN)).toBe('\u2014');
  });

  test('fixed English writes as the old team and key lists did (team.tsx:26, integration-keys.tsx:22)', () => {
    const old = new Intl.DateTimeFormat('en', inUtc).format(new Date(moment));
    expect(inEnglish.moment(moment, inUtc)).toBe(old);
    expect(inEnglish.moment(moment, { dateStyle: 'medium', timeZone: 'UTC' })).toBe('Dec 14, 2026');
    expect(inEnglish.moment(new Date(moment), { month: 'short', day: 'numeric', timeZone: 'UTC' })).toBe('Dec 14');
  });

  test('fixed English counts with a comma (content.ts:239, page-sets.ts:78, submissions.ts:106)', () => {
    expect(inEnglish.number(12345)).toBe('12,345');
    expect(inEnglish.number(1234.56, { maximumFractionDigits: 0 })).toBe('1,235');
    expect(inEnglish.number(0.5, { maximumFractionDigits: 2, signDisplay: 'exceptZero' })).toBe('+0.5');
  });

  test('a moment without parts named shows date and time, as toLocaleString did (alerts.tsx:104)', () => {
    const time = new Date(moment);
    expect(inBrowserLanguage.moment(moment)).toBe(time.toLocaleString());
    expect(inEnglish.moment(moment, { timeZone: 'UTC' })).toBe(time.toLocaleString('en-US', { timeZone: 'UTC' }));
  });

  test('each helper asks for its own language: none for the browser, American English for the other', () => {
    const written = vi.spyOn(Date.prototype, 'toLocaleString');
    inBrowserLanguage.moment(moment);
    inEnglish.moment(moment);
    expect(written.mock.calls.map(([language]) => language)).toEqual([undefined, 'en-US']);
    const counted = vi.spyOn(Intl, 'NumberFormat');
    inBrowserLanguage.number(1500);
    inEnglish.number(1500);
    expect(counted.mock.calls.map(([language]) => language)).toEqual([undefined, 'en-US']);
    vi.restoreAllMocks();
  });
});

test('only web pages become links', () => {
  expect(safeUrl('https://example.com/a')).toBe('https://example.com/a');
  expect(safeUrl('javascript:alert(1)')).toBeUndefined();
  expect(safeUrl('not an address')).toBeUndefined();
  expect(safeUrl()).toBeUndefined();
});
