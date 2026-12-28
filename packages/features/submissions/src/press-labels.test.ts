// SPDX-License-Identifier: Apache-2.0
import type { PressRelease } from '@ever-pinler/runtime-api-client/api';
import { beforeAll, expect, test } from 'vitest';
import {
  articleDay,
  articlesOf,
  articleTitle,
  bodyWords,
  changedQuote,
  fieldsOf,
  formatOf,
  kindOf,
  outletPrice,
  pageRange,
  pastedArticles,
  citedPages,
  pickupCited,
  pickupDomains,
  pickupLink,
  pickupQuestions,
  pressApproveHint,
  pressChanges,
  pressFile,
  pressFormatLabel,
  pressKindLabel,
  pressName,
  pressStateLabel,
  searchNote,
  stateOf,
} from './press-labels.ts';
import { submissionsTexts } from './texts/texts.ts';

beforeAll(() => submissionsTexts.load());

const quote = { text: 'We moved every report in a day.', speaker: 'Dana Ortiz', role: 'CTO, Example Salons', confirmed: true };
const release: PressRelease = {
  id: 'r',
  state: 'draft',
  kind: 'version',
  headline: 'Pg Bridge 2.0 reads replicas',
  subheading: null,
  city: 'Lyon',
  releaseDate: null,
  body: 'Pg Bridge 2.0 is out.',
  quotes: [quote],
  evidence: ['https://example.com/notes'],
  about: 'About us.',
  contactName: 'Marie Laurent',
  contactEmail: null,
  checks: [],
  contentHash: 'a',
  approved: false,
  approvedAt: null,
  revision: 3,
  createdAt: '2026-12-13T10:00:00Z',
  updatedAt: '2026-12-13T10:00:00Z',
};

test('an untouched form sends nothing, and an edit sends only its field', () => {
  const fields = fieldsOf(release);
  expect(pressChanges(release, fields)).toEqual({});
  expect(pressChanges(release, { ...fields, city: ' Paris ' })).toEqual({ city: 'Paris' });
  const described = { ...release, subheading: 'Faster', contactEmail: 'press@example.com' };
  expect(pressChanges(described, fields)).toEqual({ subheading: null, contactEmail: null });
  const evidence = ' https://example.com/notes \n\nhttps://example.com/blog';
  expect(pressChanges(release, { ...fields, evidence })).toEqual({ evidence: ['https://example.com/notes', 'https://example.com/blog'] });
});

test('a quote started and left empty is not sent', () => {
  const fields = fieldsOf(release);
  const started = { text: ' ', speaker: '', role: '', confirmed: false };
  expect(pressChanges(release, { ...fields, quotes: [quote, started] })).toEqual({});
});

test("rewording a quote asks for the speaker's agreement again", () => {
  expect(changedQuote(quote, { text: 'We moved two reports.' }).confirmed).toBe(false);
  expect(changedQuote(quote, { role: 'Founder' }).confirmed).toBe(true);
  expect(changedQuote({ ...quote, confirmed: false }, { confirmed: true }).confirmed).toBe(true);
});

test('the approval hint says what is left', () => {
  const check = { code: 'missing-body', severity: 'blocking' as const, message: 'Write the announcement.' };
  expect(pressApproveHint({ checks: [] }, false)).toBeNull();
  expect(pressApproveHint({ checks: [{ ...check, severity: 'warning' }] }, false)).toBeNull();
  expect(pressApproveHint({ checks: [] }, true)).toMatch(/^Save your edits first/);
  expect(pressApproveHint({ checks: [check] }, false)).toBe('Fix the check marked to fix, then approve.');
  expect(pressApproveHint({ checks: [check, check] }, false)).toBe('Fix the 2 checks marked to fix, then approve.');
});

test('names, files and choices stay readable', () => {
  expect(pressName({ headline: '' })).toBe('Untitled release');
  const file = pressFile(release, 'markdown');
  expect(file).toEqual({ name: 'press-release-pg-bridge-2-0-reads-replicas.md', mediaType: 'text/markdown;charset=utf-8' });
  expect(pressFile({ headline: '' }, 'html').name).toBe('press-release-draft.html');
  expect(bodyWords(' One ')).toBe('1 word');
  expect(bodyWords('Two  words\nhere')).toBe('3 words');
  expect(kindOf('funding')).toBe('funding');
  expect(kindOf('merger')).toBe('other');
  expect(formatOf('pdf')).toBe('text');
  expect(stateOf('lost')).toBe('draft');
  expect([pressKindLabel('version'), pressKindLabel('event'), pressKindLabel('other')]).toEqual(['A new version', 'An event', 'Something else']);
  expect([pressFormatLabel('text'), pressStateLabel('approved')]).toEqual(['Plain text', 'Approved']);
});

test('the page of the list says which releases it shows', () => {
  expect(pageRange({ offset: 20, total: 45 }, 20)).toBe('21–40 of 45');
  expect(pageRange({ offset: 0, total: 0 }, 0)).toBe('');
});

test('a news service shows its first price with its period, or its cost in a word', () => {
  const plan = { name: 'One release', price: 49, currency: 'EUR', period: 'month', from: true, linkKind: null };
  expect(outletPrice({ cost: 'paid', plans: [plan] })).toMatch(/^From .*49.* a month$/);
  expect(outletPrice({ cost: 'paid', plans: [plan] })).not.toMatch(/49[.,]00/);
  expect(outletPrice({ cost: 'paid', plans: [{ ...plan, price: 49.5 }] })).toMatch(/49[.,]50/);
  expect(outletPrice({ cost: 'paid', plans: [{ ...plan, period: 'week', from: false }] })).toMatch(/49/);
  expect(outletPrice({ cost: 'paid', plans: [{ ...plan, period: 'week', from: false }] })).not.toMatch(/week|a /);
  expect(outletPrice({ cost: 'freemium', plans: [{ ...plan, price: null }] })).toBe('Free, with paid plans');
  expect(outletPrice({ cost: 'free', plans: [] })).toBe('Free');
});

test('a page says what its link to the product is worth and how its site was measured', () => {
  expect(pickupLink({ linkHref: null, linkRel: [] })).toBe('No link to the product');
  expect(pickupLink({ linkHref: 'https://example.com/', linkRel: [] })).toBe('Links to the product');
  expect(pickupLink({ linkHref: 'https://example.com/', linkRel: ['nofollow', 'sponsored'] })).toBe('Links to the product (nofollow, sponsored)');
  expect(pickupDomains({ referringDomains: null })).toBe('Referring domains not measured');
  const reading = { value: 1, readAt: '2026-12-12', runId: 'r' };
  expect(pickupDomains({ referringDomains: reading })).toBe('1 referring domain');
  expect(pickupDomains({ referringDomains: { ...reading, value: 900 } })).toBe('900 referring domains');
});

test('a page says how often AI answers cited it, by which engines and for which questions', () => {
  const never = { citations: { times: 0, engines: [], questions: [] } };
  const once = { citations: { times: 1, engines: ['chatgpt'], questions: ['Where do cafes publish a menu?'] } };
  const often = { citations: { times: 5, engines: ['google_ai_mode', 'perplexity'], questions: ['One?', 'Two?', 'Three?', 'Four?'] } };
  expect(pickupCited({ citations: null })).toBeNull();
  expect(pickupCited(never)).toBeNull();
  expect(pickupCited(once)).toBe('Cited 1 time in AI answers (ChatGPT)');
  expect(pickupCited(often)).toBe('Cited 5 times in AI answers (Google AI Mode, Perplexity)');
  expect(pickupQuestions(never)).toBeNull();
  expect(pickupQuestions(often)).toBe('Asked: One? · Two? · Three?');
  expect(citedPages([])).toBeNull();
  expect(citedPages([{ citations: null }])).toBeNull();
  expect(citedPages([never, { citations: null }])).toBeNull();
  expect(citedPages([once, { citations: null }])).toBe('AI answers recorded in this project in the last 90 days cited 1 of these 2 pages.');
  expect(citedPages([never, never])).toBe('No AI answer recorded in this project in the last 90 days cited one of these pages.');
  expect(citedPages([once, never])).toBe('AI answers recorded in this project in the last 90 days cited 1 of these 2 pages.');
  expect(citedPages([once])).toBe('AI answers recorded in this project in the last 90 days cited this page.');
});

test('the articles of a news search are its https addresses, each once, the first 20', () => {
  const found = [{ url: 'https://daily.test/a' }, { url: 'http://plain.test/b' }, { title: 'No address' }, { url: 'https://daily.test/a' }];
  expect(articlesOf(found)).toEqual(['https://daily.test/a']);
  expect(articlesOf({ url: 'https://daily.test/a' })).toEqual([]);
  const many = Array.from({ length: 25 }, (_, at) => ({ url: `https://daily.test/${at}` }));
  expect(articlesOf(many)).toHaveLength(20);
});

test('pasted articles are the https addresses among the lines, each once', () => {
  const pasted = ' https://daily.test/a\n\nwww.daily.test/b\nhttps://daily.test/a https://trade.test/c ';
  expect(pastedArticles(pasted)).toEqual(['https://daily.test/a', 'https://trade.test/c']);
});

test('a news search without articles says why', () => {
  const found = { state: 'found', error: null, result: [{ url: 'https://daily.test/a' }] as never };
  expect(searchNote(found)).toBeUndefined();
  expect(searchNote({ ...found, result: [{ title: 'No address' }] as never })).toBe('The news search answered without article addresses.');
  expect(searchNote({ ...found, state: 'nothing' })).toBe('The news search found no articles on this topic.');
  const failed = { ...found, state: 'failed', error: { code: 'key_refused', message: 'The service refused the key.' } };
  expect(searchNote(failed)).toBe('The news search failed: The service refused the key.');
});

test('an article reads as its headline and day, or its address', () => {
  const article = { url: 'https://daily.test/a', headline: 'Cafes read their hours', publishedAt: '2026-12-14' };
  expect(articleTitle(article)).toBe('Cafes read their hours');
  expect(articleDay(article)).toMatch(/2026/);
  expect(articleTitle({ ...article, headline: null })).toBe('https://daily.test/a');
  expect(articleDay({ publishedAt: 'last week' })).toBeUndefined();
});
