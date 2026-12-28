import assert from 'node:assert/strict';
import { test } from 'node:test';

const { addOlderReasons, blockedBy, importedAddress, isSiteAddress, leftOutByTargeting, mergeReasons, pageLanguage,
  pageTitle, prospectAddress, readingReasons, readsAsList, shortlistProblem, targetedReasons } =
  await import('../dist/prospects.js');

const now = new Date('2026-12-08T12:00:00.000Z');
const reading = (change) => ({ state: 'found', linksProduct: false, mentionsProduct: false, competitorsLinked: [],
  competitorsMentioned: [], language: 'en', checkedAt: '2026-12-01T12:00:00.000Z', ...change });

test('keeps one address per page', () => {
  assert.deepEqual(prospectAddress('https://user:pw@WWW.Blog.Example.org/best-apps/?utm_source=x&page=2#top'),
    { address: 'https://www.blog.example.org/best-apps/?page=2', host: 'blog.example.org' });
  assert.deepEqual(prospectAddress('https://blog.example.org/best-apps/'),
    { address: 'https://blog.example.org/best-apps', host: 'blog.example.org' });
  assert.deepEqual(prospectAddress('https://blog.example.org'),
    { address: 'https://blog.example.org/', host: 'blog.example.org' });
  assert.deepEqual(prospectAddress('http://blog.example.org:80/best-apps/'),
    { address: 'https://blog.example.org/best-apps', host: 'blog.example.org' });
  assert.equal(prospectAddress('ftp://blog.example.org/file'), null);
  assert.equal(prospectAddress('https://localhost/page'), null);
  assert.equal(prospectAddress('not an address'), null);
});

test('reads a pasted line as a page or a whole site', () => {
  assert.deepEqual(importedAddress('  Example.com/ '), { address: 'https://example.com/', host: 'example.com' });
  assert.deepEqual(importedAddress('blog.example.org/best-apps'),
    { address: 'https://blog.example.org/best-apps', host: 'blog.example.org' });
  assert.deepEqual(importedAddress('http://example.com/a'), { address: 'https://example.com/a', host: 'example.com' });
  assert.equal(importedAddress(''), null);
  assert.equal(importedAddress('two words'), null);
  assert.equal(isSiteAddress('https://example.com/'), true);
  assert.equal(isSiteAddress('https://example.com/a'), false);
  assert.equal(isSiteAddress('https://example.com/?q=1'), false);
});

test('a title reads as a list when it ranks, compares or names alternatives', () => {
  for (const title of ['The 9 best salon booking apps', 'Top 10 booking tools', 'Rival alternatives in 2026',
    'Rival vs Bookfast', 'Salon software compared', 'Booking app reviews']) {
    assert.equal(readsAsList(title), true, title);
  }
  for (const title of ['How to cut no-shows', 'Pricing', '', null]) assert.equal(readsAsList(title), false, title);
});

test('reads the page title', () => {
  assert.equal(pageTitle('<head><title>\n  Best salon apps &amp; tools\n</title></head>'), 'Best salon apps & tools');
  assert.equal(pageTitle('<title></title>'), null);
  assert.equal(pageTitle('<h1>No title</h1>'), null);
});

test('finds the page language from its html element', () => {
  assert.equal(pageLanguage('<!doctype html><html class="x" lang="fr-CA"><body>'), 'fr');
  assert.equal(pageLanguage("<html lang='EN'>"), 'en');
  assert.equal(pageLanguage('<html><body lang="de">'), null);
});

test('merges reasons without repeating one from the same run and observation', () => {
  const gap = { kind: 'link-gap', detail: 'Links rival.example', runId: 'r2', observation: 0 };
  const sameGap = { ...gap, detail: 'Links rival.example 3 times' };
  const otherGap = { ...gap, runId: 'r3' };
  const imported = { kind: 'imported', detail: 'Imported', runId: null, observation: null };
  assert.deepEqual(mergeReasons([gap], [sameGap, imported, otherGap, imported]), [gap, imported, otherGap]);
  assert.deepEqual(targetedReasons([gap, imported], ['link-gap']), [imported]);
});

test('a newer cited reason replaces the one kept before', () => {
  const cited = { kind: 'cited', detail: 'Answers cite it for 2 buyer questions', runId: 'r1', observation: 3 };
  const later = { kind: 'cited', detail: 'Answers cite it for 3 buyer questions', runId: 'r4', observation: 1 };
  const imported = { kind: 'imported', detail: 'Imported', runId: null, observation: null };
  assert.deepEqual(mergeReasons([imported, cited], [later]), [imported, later]);
});

test('keeps one ranking reason per keyword and one link gap reason per competitor', () => {
  const ranked = (runId, position, subject) => ({ kind: 'ranking-list', detail: 'Ranks ' + position + ' for "' + subject
    + '"', runId, observation: 0, subject });
  const gap = (runId, competitor, links) => ({ kind: 'link-gap', detail: 'Links to ' + competitor + ' (' + links
    + ' links), not to you', runId, observation: 0, subject: competitor });
  const imported = { kind: 'imported', detail: 'Imported', runId: null, observation: null };
  assert.deepEqual(mergeReasons([ranked('r1', 3, 'salon app'), imported], [ranked('r2', 2, 'salon app'),
    ranked('r4', 5, 'booking app')]), [ranked('r2', 2, 'salon app'), imported, ranked('r4', 5, 'booking app')]);
  assert.deepEqual(addOlderReasons([ranked('r3', 1, 'salon app')], [ranked('r2', 2, 'salon app'),
    ranked('r1', 4, 'booking app')]), [ranked('r3', 1, 'salon app'), ranked('r1', 4, 'booking app')]);
  assert.deepEqual(mergeReasons([gap('g1', 'rival.example', 3)], [gap('g2', 'rival.example', 4),
    gap('g3', 'bookfast.example', 1)]), [gap('g2', 'rival.example', 4), gap('g3', 'bookfast.example', 1)]);
});

test('a reason stored without a subject gives way to the newer one that names the same keyword or competitor', () => {
  const ranking = { kind: 'ranking-list', detail: 'Ranks 3 for "salon app" and leaves you out', runId: 'r0', observation: 1 };
  const otherKeyword = { ...ranking, detail: 'Ranks 4 for "booking app" and leaves you out', runId: 'r00' };
  const imported = { kind: 'imported', detail: 'Imported', runId: null, observation: null };
  const latest = { kind: 'ranking-list', detail: 'Ranks 2 for "salon app"', runId: 'r1', observation: 0,
    subject: 'salon app' };
  assert.deepEqual(mergeReasons([ranking, imported, otherKeyword, { ...ranking, runId: 'r01' }], [latest]),
    [latest, imported, otherKeyword]);
  const gap = { kind: 'link-gap', detail: 'Links to rival.example (12 links), not to you', runId: 'g0', observation: 0 };
  const longerHost = { ...gap, detail: 'Links to rival.example.org (2 links), not to you', runId: 'g00' };
  const newerGap = { kind: 'link-gap', detail: 'Links to rival.example (14 links), not to you', runId: 'g1',
    observation: 2, subject: 'rival.example' };
  assert.deepEqual(mergeReasons([gap, longerHost], [newerGap]), [newerGap, longerHost]);
});

test('the reason a page leaves the product out follows its newest reading', () => {
  const cited = { kind: 'cited', detail: 'Answers cite it for 2 buyer questions', runId: 'r1', observation: 3 };
  const named = reading({ competitorsLinked: ['rival.example'], competitorsMentioned: ['rival.example', 'bookfast.example'] });
  const leaves = { kind: 'leaves-you-out', detail: 'Names rival.example, bookfast.example, not your product', runId: null,
    observation: null };
  assert.deepEqual(readingReasons([cited], named), [cited, leaves]);
  assert.deepEqual(readingReasons([cited, leaves], { ...named, mentionsProduct: true }), [cited]);
  assert.deepEqual(readingReasons([cited, leaves], { ...named, state: 'gone' }), [cited]);
  assert.deepEqual(readingReasons([cited], reading({})), [cited]);
  assert.deepEqual(readingReasons([cited, leaves], null), [cited]);
});

test('the reason a page leaves you out never keeps a prospect the targeting leaves out', () => {
  const cited = { kind: 'cited', detail: 'Answers cite it for 2 buyer questions', runId: 'r1', observation: 3 };
  const leaves = { kind: 'leaves-you-out', detail: 'Names rival.example, not your product', runId: null,
    observation: null };
  const imported = { kind: 'imported', detail: 'Imported', runId: null, observation: null };
  assert.equal(leftOutByTargeting([cited, leaves], ['cited']), true);
  assert.equal(leftOutByTargeting([cited, imported, leaves], ['cited']), false);
  assert.equal(leftOutByTargeting([cited, leaves], []), false);
});

test('a blocked domain covers its subdomains', () => {
  assert.equal(blockedBy('news.example.org', ['example.org']), 'example.org');
  assert.equal(blockedBy('example.org', ['example.org']), 'example.org');
  assert.equal(blockedBy('notexample.org', ['example.org']), null);
});

test('a page is shortlisted only from a recent live reading without a link to the product', () => {
  assert.equal(shortlistProblem(reading({}), [], now), null);
  assert.match(shortlistProblem(null, [], now), /^Read the page first/);
  assert.match(shortlistProblem(reading({ checkedAt: '2026-11-01T12:00:00.000Z' }), [], now), /more than 30 days/);
  assert.match(shortlistProblem(reading({ state: 'gone' }), [], now), /gone/);
  assert.match(shortlistProblem(reading({ state: 'unreadable' }), [], now), /could not read/);
  assert.match(shortlistProblem(reading({ linksProduct: true }), [], now), /already links/);
  assert.match(shortlistProblem(reading({ language: 'fr' }), ['en', 'de'], now), /in fr/);
  assert.equal(shortlistProblem(reading({ language: 'de' }), ['en', 'de'], now), null);
  assert.equal(shortlistProblem(reading({ language: null }), ['en'], now),
    "Pinler does not know this page's language. Read the page; if it still names none, your targeting cannot keep it.");
  assert.equal(shortlistProblem(reading({ language: null }), [], now), null);
  assert.equal(shortlistProblem(reading({ mentionsProduct: true }), [], now), null);
});
