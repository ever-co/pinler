// SPDX-License-Identifier: Apache-2.0
// Made-up questions for the rules of a prospect (`apps/api/src/prospects.ts` and the helpers of `prospects.service.ts`):
// one address per page, a pasted line, titles, languages, reasons and how they merge, targeting, blocked sites and the
// shortlist with its refusals in their order. Every answer is the old function's.
import { sourceOf } from './book.mjs';

const prospectsFile = 'apps/api/dist/prospects.js';
const serviceFile = 'apps/api/dist/prospects.service.js';
const hiddenOfService = ['siteRefusal', 'refusedMove', 'countOf', 'prospectView', 'settingsView', 'unique', 'newer',
  'mergedProspect', 'text', 'answerTitle', 'linkGapDetail', 'rankingDetail', 'domainHosts'];

const longHost = 'a'.repeat(63) + '.' + 'b'.repeat(63) + '.' + 'c'.repeat(63) + '.' + 'd'.repeat(57) + '.test';
export const addresses = ['https://salon-notes.example.org/best-apps', 'http://salon-notes.example.org/best-apps',
  'https://WWW.Salon-Notes.example.org/Best-Apps/', 'https://salon-notes.example.org/best-apps/?page=2',
  'https://salon-notes.example.org/best-apps/#top', 'https://user:secret@salon-notes.example.org/x',
  'https://salon-notes.example.org/x?utm_source=a&id=7&UTM_Medium=b&gclid=1&fbclid=2&msclkid=3&mc_cid=4&mc_eid=5&utm=6',
  'https://salon-notes.example.org/', 'https://salon-notes.example.org', 'https://salon-notes.example.org//',
  'https://salon-notes.example.org:8443/x', 'https://salon-notes.example.org./x', 'https://192.0.2.10/x',
  'https://[2001:db8::1]/x', 'https://localhost/x', 'https://salon_notes.example.org/x', 'https://-bad.example.org/',
  'https://bücher.example/regal', 'https://例え.テスト/ページ', 'https://salon-notes.example.org/caf%C3%A9 menu',
  'ftp://salon-notes.example.org/x', 'mailto:editor@salon-notes.example.org', 'javascript:alert(1)', '  https://a.example/x  ',
  '', 'not an address', 'https://' + longHost + '/x', 'https://' + longHost + 'x/x', 'https://a.example/x?q=1#frag',
  'https://a.example/x?', 'HTTP://A.EXAMPLE/X/', 'https://www.example/x', 'https://a.example/%7Euser/'];

export const pastedLines = ['salon-notes.example.org', 'www.salon-notes.example.org/', 'salon-notes.example.org///',
  'salon-notes.example.org/best', 'https://salon-notes.example.org/best', 'http://salon-notes.example.org', 'SALON-NOTES.EXAMPLE.ORG',
  'salon-notes', 'not a site', '', '   ', 'example.org:8080', 'example.org/path?utm_source=x', 'ftp://example.org/',
  '//example.org/x', 'bücher.example', 'user@example.org', 'example.org.', '.example.org', 'example..org', 'a.b',
  '  https://example.org/x  ', 'https://', 'example.org/ space'];

const titles = ['The 9 best salon booking apps', 'Top 10 tools', 'top  5 picks', '10 best apps', 'Alternatives to Book',
  'Chairbook vs. Other', 'A versus B', 'Compared: booking apps', 'Booking app comparisons', 'Our review', 'Reviews 2026',
  'Bestseller list', 'Top shelf', 'Salon news', '', null, 'BEST APPS', 'Die besten Apps', 'Лучшие приложения'];

const titlePages = ['<title>The 9 best &amp; worst</title>', '<TITLE lang="en">  Two\n  lines\t here </TITLE>',
  '<title>&lt;b&gt;&quot;quoted&quot; &#39;one&#39; &apos;two&apos;&nbsp;end</title>', '<title>&amp;amp; &eacute; &#233;</title>',
  '<title></title>', '<title>   </title>', '<html><head></head></html>', '<title>' + 'x'.repeat(301) + '</title>',
  '<title>' + 'y'.repeat(300) + '</title>', '<title>first</title><title>second</title>', '<title>unclosed',
  '<title>a</title >', '<title>Café 😀 салон</title>', '<title data-x="1">attr</title>'];

const languagePages = ['<html lang="en">', '<html lang="EN-gb">', '<html lang=fr>', '<html lang="zh_Hant">', '<html lang="english">',
  '<html lang="e">', '<html>', '<html lang="">', '<html data-lang="es">', '<html\n  lang="de-CH"\n>', '<body lang="it">',
  '<html lang="pt"', '<html lang=\'nl\'>', '<html lang="sr-Latn-RS">'];

function reason(kind, detail, runId = null, observation = null, subject) {
  const value = { kind, detail, runId, observation };
  if (subject !== undefined) value.subject = subject;
  return value;
}

export function readingOf(change = {}) {
  return { state: 'found', linksProduct: false, mentionsProduct: false, competitorsLinked: [], competitorsMentioned: [],
    language: 'en', checkedAt: '2026-06-01T12:00:00.000Z', ...change };
}

function mergeCases() {
  const cited = (runId, count) => reason('cited', 'Answers cite it for ' + count + ' buyer questions', runId, 0);
  const ranking = (runId, keyword) => reason('ranking-list', 'Ranks 3 for "' + keyword + '"', runId, 1, keyword);
  const gap = (runId, competitor) => reason('link-gap', 'Links to ' + competitor + ' (2 links), not to you', runId, 2, competitor);
  return [
    ['the same run and observation once', [cited('r1', 2)], [cited('r1', 2)]],
    ['a newer cited reason replaces the older', [cited('r1', 2), reason('imported', 'Added by hand')], [cited('r2', 3)]],
    ['one ranking per keyword', [ranking('r1', 'salon app')], [ranking('r2', 'salon app'), ranking('r3', 'booking tool')]],
    ['one link gap per competitor', [gap('r1', 'rival.example')], [gap('r2', 'rival.example'), gap('r3', 'other.example')]],
    ['an old ranking without a subject gives way', [reason('ranking-list', 'Ranks 4 for "salon app"', 'r0', 1)],
      [ranking('r5', 'salon app')]],
    ['an old link gap without a subject gives way', [reason('link-gap', 'Links to rival.example, not to you', 'r0', 2)],
      [gap('r5', 'rival.example')]],
    ['an old link gap names another competitor', [reason('link-gap', 'Links to rival.example.org (1 link), not to you', 'r0', 2)],
      [gap('r5', 'rival.example')]],
    ['a subject of null never matches an old reason', [reason('ranking-list', 'Ranks 4 for "salon app"', 'r0', 1)],
      [reason('ranking-list', 'Ranks in the search results', 'r6', 1, null)]],
    ['two kept reasons of one standing, the later goes', [ranking('r1', 'salon app'), reason('imported', 'x'),
      ranking('r2', 'salon app')], [ranking('r3', 'salon app')]],
    ['imported reasons by their detail', [reason('imported', 'Added by hand')], [reason('imported', 'Added by hand'),
      reason('imported', 'From the fair')]],
    ['nothing kept', [], [cited('r1', 1), cited('r2', 1)]],
    ['nothing new', [cited('r1', 1)], []],
  ];
}

function readingReasonCases() {
  const kept = [reason('cited', 'Answers cite it for 1 buyer question', 'r1', 0), reason('leaves-you-out', 'Names old, not your product')];
  return [
    [kept, null], [kept, readingOf({ competitorsLinked: ['rival.example'] })],
    [kept, readingOf({ competitorsLinked: ['rival.example', 'other.example'], competitorsMentioned: ['rival.example', 'third.example'] })],
    [kept, readingOf({ competitorsMentioned: ['rival.example'], mentionsProduct: true })],
    [kept, readingOf({ competitorsLinked: ['rival.example'], linksProduct: true })],
    [kept, readingOf({ state: 'gone', competitorsLinked: ['rival.example'] })],
    [kept, readingOf({ state: 'unreadable', competitorsLinked: ['rival.example'] })], [[], readingOf()],
  ];
}

function shortlistCases() {
  const now = '2026-07-01T12:00:00.000Z';
  const day = 86_400_000;
  const at = (offset) => new Date(Date.parse(now) - offset).toISOString();
  return [
    ['no reading', null, [], now],
    ['a fresh live reading', readingOf({ checkedAt: at(day) }), [], now],
    ['exactly 30 days old', readingOf({ checkedAt: at(30 * day) }), [], now],
    ['30 days and one millisecond old', readingOf({ checkedAt: at(30 * day + 1) }), [], now],
    ['29 days and 23 hours old', readingOf({ checkedAt: at(30 * day - 3_600_000) }), [], now],
    ['gone and too old: age is told first', readingOf({ state: 'gone', checkedAt: at(31 * day) }), [], now],
    ['gone', readingOf({ state: 'gone', checkedAt: at(day) }), [], now],
    ['unreadable', readingOf({ state: 'unreadable', checkedAt: at(day) }), [], now],
    ['links the product', readingOf({ linksProduct: true, checkedAt: at(day) }), [], now],
    ['names the product without a link', readingOf({ mentionsProduct: true, checkedAt: at(day) }), [], now],
    ['links the product and the language is left out', readingOf({ linksProduct: true, language: 'de', checkedAt: at(day) }), ['en'], now],
    ['a targeted language', readingOf({ checkedAt: at(day) }), ['fr', 'en'], now],
    ['a language left out', readingOf({ language: 'de', checkedAt: at(day) }), ['en', 'fr'], now],
    ['no language and targeting', readingOf({ language: null, checkedAt: at(day) }), ['en'], now],
    ['no language and no targeting', readingOf({ language: null, checkedAt: at(day) }), [], now],
    ['a reading from the future', readingOf({ checkedAt: at(-day) }), [], now],
    ['a reading time that is no date', readingOf({ checkedAt: 'not a date' }), [], now],
  ];
}

function targetingCases() {
  const cited = reason('cited', 'c', 'r1', 0);
  const leaves = reason('leaves-you-out', 'Names rival.example, not your product');
  const imported = reason('imported', 'Added by hand');
  return [
    [[cited, imported], []], [[cited, imported], ['cited']], [[cited, imported], ['cited', 'imported']],
    [[cited, leaves], ['cited']], [[leaves], []], [[leaves], ['leaves-you-out']], [[], []], [[cited], ['unknown']],
  ];
}

async function serviceHelpers(tools, book) {
  const service = await tools.old(serviceFile, hiddenOfService);
  const from = sourceOf(serviceFile);
  const excluded = { own: ['chairbook.example.com'], competitors: ['rival.example'] };
  for (const host of ['salon-notes.example.org', 'blocked.example', 'shop.blocked.example', 'chairbook.example.com',
    'app.chairbook.example.com', 'rival.example', 'www.rival.example', 'notrival.example']) {
    await book.run('site-refusal', from, service.siteRefusal, [host, ['blocked.example', 'rival.example'], excluded]);
  }
  for (const refusal of [{ reason: 'You blocked blocked.example.', blocked: true }, { reason: 'Your own site.', blocked: false },
    { reason: "A saved competitor's site.", blocked: false }]) {
    for (const state of ['open', 'shortlisted', 'skipped']) await book.run('refused-move', from, service.refusedMove, [refusal, state]);
  }
  for (const count of [0, 1, 2, 1000]) await book.run('count-of', from, service.countOf, [count, 'link', 'links']);
  for (const [value, competitor] of [[3, 'rival.example'], [1, 'rival.example'], [0, 'rival.example'], [2.5, null],
    [null, 'rival.example'], ['7', null], [undefined, null]]) {
    await book.run('link-gap-detail', from, service.linkGapDetail, [{ kind: 'link-gap', value }, competitor]);
  }
  for (const [value, keyword] of [[3, 'salon app'], [null, 'salon app'], [1, null], [null, null], ['2', 'x'], [0, 'quote " in it']]) {
    await book.run('ranking-detail', from, service.rankingDetail, [{ kind: 'organic-result', value }, keyword]);
  }
  for (const [title, host] of [[null, 'a.example'], ['', 'a.example'], ['a.example', 'a.example'], ['WWW.A.Example', 'a.example'],
    ['a.example.', 'a.example'], ['The best list', 'a.example']]) {
    await book.run('answer-title', from, service.answerTitle, [title, host]);
  }
  for (const value of ['  x  ', '', '   ', null, 7, undefined, 'salon app']) await book.run('text', from, service.text, [value]);
  const early = readingOf({ checkedAt: '2026-06-01T00:00:00.000Z', language: 'fr' });
  const late = readingOf({ checkedAt: '2026-06-02T00:00:00.000Z', language: null, mentionsProduct: true });
  for (const [kept, incoming] of [[null, null], [null, late], [early, null], [early, late], [late, early],
    [early, { ...early, linksProduct: true }], [early, { ...late, language: 'de' }]]) {
    await book.run('newer', from, service.newer, [kept, incoming]);
  }
  const row = { reasons: [reason('cited', 'Answers cite it for 1 buyer question', 'r1', 0)], reading: early, title: null };
  const candidates = [
    { address: 'https://a.example/x', host: 'a.example', title: 'Best apps', reasons: [], reading: null },
    { address: 'https://a.example/x', host: 'a.example', title: null, reasons: [reason('cited', 'Answers cite it for 1 buyer question', 'r1', 0)], reading: null },
    { address: 'https://a.example/x', host: 'a.example', title: null, reasons: [reason('cited', 'Answers cite it for 2 buyer questions', 'r2', 0)], reading: late },
  ];
  for (const candidate of candidates) await book.run('merged-prospect', from, service.mergedProspect, [row, candidate]);
  for (const value of [undefined, 'open', 'shortlisted', 'skipped', 'Open', '', 'closed']) {
    await book.run('prospect-state', from, service.prospectState, value === undefined ? [] : [value]);
  }
  for (const value of [undefined, 'cited', 'leaves-you-out', 'link-gap', 'ranking-list', 'imported', 'IMPORTED', '']) {
    await book.run('prospect-reason', from, service.prospectReason, value === undefined ? [] : [value]);
  }
  for (const value of [undefined, 'example.org', 'WWW.Example.org', 'https://shop.example.org/x', 'example', '', 'a b']) {
    await book.run('prospect-host', from, service.prospectHost, value === undefined ? [] : [value]);
  }
  for (const value of [['example.org', 'https://www.Example.org/path', 'shop.example.org'], ['example.org', 'nope'], []]) {
    await book.run('domain-hosts', from, service.domainHosts, [value]);
  }
  await book.run('settings-view', from, service.settingsView, [undefined], { note: 'no settings row' });
  await book.run('settings-view', from, (value) => service.settingsView({ ...value, updatedAt: new Date(value.updatedAt) }),
    [{ revision: 2, skipReasons: ['cited', 'leaves-you-out', 'gone-reason'], languages: ['en'], blockedDomains: ['b.example'],
      updatedAt: '2026-06-01T00:00:00.000Z' }], { note: 'a saved reason that is no longer offered is left out' });
  await book.run('unique', from, service.unique, [['b', 'a', 'b', 'A', 'a']]);
  const prospect = { id: 'q-1', address: 'https://salon-notes.example.org/best', host: 'salon-notes.example.org', title: 'Best apps',
    state: 'open', skipReason: null, reasons: [reason('imported', 'Added by hand')], reading: undefined,
    createdAt: '2026-06-01T10:00:00.000Z', updatedAt: '2026-06-02T10:00:00.000Z' };
  const view = (row) => service.prospectView({ ...row, createdAt: new Date(row.createdAt), updatedAt: new Date(row.updatedAt) });
  await book.run('prospect-view', from, view, [prospect], { note: 'a row without a reading' });
  await book.run('prospect-view', from, view, [{ ...prospect, address: 'https://salon-notes.example.org/', state: 'skipped',
    skipReason: 'Not about salons', reading: readingOf() }], { note: 'the home page of a site, skipped' });
}

export async function prospectRules(tools, book) {
  const rules = await tools.old(prospectsFile);
  const from = sourceOf(prospectsFile);
  for (const value of addresses) await book.run('prospect-address', from, rules.prospectAddress, [value]);
  for (const value of pastedLines) await book.run('imported-address', from, rules.importedAddress, [value]);
  for (const value of ['https://a.example/', 'https://a.example', 'https://a.example/x', 'https://a.example/?q=1',
    'https://a.example/#x', 'not a url', '']) {
    await book.run('is-site-address', from, rules.isSiteAddress, [value]);
  }
  for (const value of titles) await book.run('reads-as-list', from, rules.readsAsList, [value]);
  for (const html of titlePages) await book.run('page-title', from, rules.pageTitle, [html]);
  for (const html of languagePages) await book.run('page-language', from, rules.pageLanguage, [html]);
  for (const [note, kept, incoming] of mergeCases()) {
    await book.run('merge-reasons', from, rules.mergeReasons, [kept, incoming], { note });
    await book.run('add-older-reasons', from, rules.addOlderReasons, [kept, incoming], { note });
  }
  for (const input of readingReasonCases()) {
    await book.run('reading-reasons', from, rules.readingReasons, input);
    await book.run('leaves-you-out', from, rules.leavesYouOut, [input[1]]);
  }
  for (const input of targetingCases()) {
    await book.run('targeted-reasons', from, rules.targetedReasons, input);
    await book.run('left-out-by-targeting', from, rules.leftOutByTargeting, input);
  }
  for (const saved of [['cited', 'leaves-you-out', 'imported'], [], ['old-reason', 'link-gap']]) {
    await book.run('targeting-skip-reasons', from, rules.targetingSkipReasons, [saved]);
  }
  for (const [host, site] of [['a.example', 'a.example'], ['x.a.example', 'a.example'], ['xa.example', 'a.example'],
    ['a.example', 'x.a.example'], ['A.example', 'a.example']]) {
    await book.run('host-matches', from, rules.hostMatches, [host, site]);
  }
  for (const [host, blocked] of [['shop.a.example', ['b.example', 'a.example']], ['a.example', []], ['a.example', ['x.a.example']],
    ['b.a.example', ['a.example', 'b.a.example']]]) {
    await book.run('blocked-by', from, rules.blockedBy, [host, blocked]);
  }
  for (const [note, reading, languages, now] of shortlistCases()) {
    const ask = (value, chosen, moment) => rules.shortlistProblem(value, chosen, new Date(moment));
    await book.run('shortlist-problem', from, ask, [reading, languages, now], { note: note + '; the third value is the clock' });
  }
  for (const host of ['example.org', 'x.example']) await book.run('site-address', from, rules.siteAddress, [host]);
  for (const host of ['WWW.Example.org.', 'example.org', 'www.www.example.org']) await book.run('bare-host', from, rules.bareHost, [host]);
  book.add('prospect-limits', from, { input: [], output: { prospectReasons: rules.prospectReasons,
    targetingReasons: rules.targetingReasons, prospectStates: rules.prospectStates, prospectLimits: rules.prospectLimits,
    readingFreshDays: rules.readingFreshDays }, note: 'the constants of the module' });
  await serviceHelpers(tools, book);
}
