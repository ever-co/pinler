import assert from 'node:assert/strict';
import test from 'node:test';
import { articleChanges, articleLine, beingWritten, olderVersionLive, checkKey, checksLabel, evidenceLine, externalLinksLabel, finishedWriting, headlineLines, listFrom, originLabel, paceLabel, reportsOn, skippedLine, sourceLines,
  sourceLinkLabel, suggestionsResult, writingLine, writingUnderway } from '../src/lib/content.ts';

test('the links setting names the sites that stay followed', () => {
  assert.equal(externalLinksLabel({ nofollowExternalLinks: false, followedDomains: ['partner.example'] }), 'Followed');
  assert.equal(externalLinksLabel({ nofollowExternalLinks: true, followedDomains: [] }), 'Marked nofollow');
  assert.equal(externalLinksLabel({ nofollowExternalLinks: true, followedDomains: ['partner.example', 'docs.vendor.example'] }),
    'Marked nofollow, except partner.example, docs.vendor.example');
});

test('the pace reads as a sentence and 0 says nothing is written on its own', () => {
  assert.equal(paceLabel(0, 'week'), 'Nothing is written on its own');
  assert.equal(paceLabel(1, 'day'), 'One article a day');
  assert.equal(paceLabel(3, 'week'), '3 articles a week');
});

test('pasted headlines become one item per line and lists split on commas', () => {
  assert.deepEqual(headlineLines(' How to cut no-shows \r\n\n  Deposit rules\n'), ['How to cut no-shows', 'Deposit rules']);
  assert.equal(headlineLines(Array(120).fill('a').join('\n')).length, 100);
  assert.deepEqual(listFrom('booking, , no-shows ,deposits'), ['booking', 'no-shows', 'deposits']);
});

test('evidence names the query, the searches and the competitor that ranks', () => {
  assert.equal(evidenceLine(null), null);
  const gap = { runId: 'r', kind: 'keyword-gap', keyword: 'best salon apps', volume: 1200, difficulty: 19.6, intent: null,
    competitor: 'rival.example', position: 3 };
  assert.equal(evidenceLine(gap), 'From "best salon apps": 1,200 searches a month, difficulty 20, rival.example ranks 3');
  const suggestion = { runId: 'r', kind: 'keyword-suggestion', keyword: 'salon gift cards', volume: null, difficulty: null, intent: null };
  assert.equal(evidenceLine(suggestion), 'From "salon gift cards": search suggestion');
  assert.equal(evidenceLine({ ...suggestion, kind: 'keyword' }), 'From the query "salon gift cards"');
});

test('the suggestion result says what happened and what to do when nothing was added', () => {
  const result = (inserted, available, refused) => ({ inserted: [], summary: { inserted, available, refused, runs: 1 } });
  assert.match(suggestionsResult(result(0, 0, 0)), /Run more keyword research/);
  assert.equal(suggestionsResult(result(0, 3, 3)), 'No new headline passed your settings. 3 queries were ruled out.');
  assert.equal(suggestionsResult(result(1, 4, 0)), 'One headline added.');
  assert.equal(suggestionsResult(result(5, 9, 2)), '5 headlines added. 2 queries were ruled out by your settings or the open headlines.');
});

test('a skipped headline names itself, or its line when it had no words', () => {
  assert.equal(skippedLine({ index: 2, headline: 'Acme Booking alternatives', code: 'excluded-competitor',
    reason: 'The settings exclude "Acme Booking".' }), 'Skipped "Acme Booking alternatives". The settings exclude "Acme Booking".');
  assert.equal(skippedLine({ index: 0, headline: null, code: 'empty-headline', reason: 'Give the headline some words.' }),
    'Skipped line 1. Give the headline some words.');
});

test('article lines name the slug, words, state and version', () => {
  const article = { slug: 'salon-no-shows', wordCount: 1250, state: 'draft', revision: 2, publishedRevision: null };
  assert.equal(articleLine(article), '/salon-no-shows · 1,250 words · Draft · version 2');
  assert.equal(articleLine({ ...article, wordCount: 1, state: 'approved', revision: 1 }),
    '/salon-no-shows · 1 word · Approved · version 1');
});

test('article lines say which version sites show', () => {
  const article = { slug: 'salon-no-shows', wordCount: 1250, state: 'approved', revision: 2, publishedRevision: 2 };
  assert.equal(articleLine(article), '/salon-no-shows · 1,250 words · Published · version 2');
  const edited = { ...article, state: 'draft', revision: 3 };
  assert.equal(articleLine(edited), '/salon-no-shows · 1,250 words · Draft · version 3 · version 2 is live');
  assert.equal(olderVersionLive(edited), true);
  assert.equal(olderVersionLive(article), false);
  assert.equal(olderVersionLive({ revision: 1, publishedRevision: null }), false);
});

test('each check of a list gets its own key, even when two share a code', () => {
  const quote = (passage) => ({ code: 'quote-not-on-page', severity: 'blocking', message: 'Not on the page: ' + passage });
  const checks = [quote('a'), quote('b'), { code: 'long-pitch', severity: 'warning', message: 'Long.' }];
  assert.equal(new Set(checks.map(checkKey)).size, checks.length);
});

test('checks read as what to fix and what to look at', () => {
  assert.equal(checksLabel(0, 0), 'All checks pass');
  assert.equal(checksLabel(2, 1), '2 to fix, 1 warning');
  assert.equal(checksLabel(0, 3), '3 warnings');
  assert.equal(originLabel('agent'), 'your agent');
  assert.equal(originLabel('pinler'), 'Pinler');
});

test('sources are one per line and only changed fields are saved', () => {
  assert.deepEqual(sourceLines(' https://a.example \r\n\nhttps://b.example\n'), ['https://a.example', 'https://b.example']);
  assert.equal(sourceLines(Array(60).fill('https://a.example').join('\n')).length, 50);
  const article = { title: 'T', slug: 's', metaDescription: 'M', markdown: 'B', sources: ['https://a.example'] };
  assert.deepEqual(articleChanges(article, { ...article }), {});
  assert.deepEqual(articleChanges(article, { ...article, markdown: 'B2', sources: [] }), { markdown: 'B2', sources: [] });
});

test('a writing job reads as what the person waits for', () => {
  const writers = [{ id: 'claude', name: 'Claude' }];
  assert.equal(writingLine({ state: 'queued', writerId: 'claude' }, writers), 'Claude starts on it in a moment.');
  assert.equal(writingLine({ state: 'running', writerId: 'claude' }, writers),
    'Claude is writing it. This takes a minute or two.');
  assert.equal(writingLine({ state: 'failed', writerId: 'claude' }, writers), 'The last attempt failed.');
  assert.equal(writingLine({ state: 'running', writerId: 'gone' }, writers),
    'The writing model is writing it. This takes a minute or two.');
  assert.equal(writingUnderway({ state: 'running' }), true);
  assert.equal(writingUnderway({ state: 'failed' }), false);
  assert.equal(writingUnderway(null), false);
});

test('the queue is read again only while a headline is being written', () => {
  const item = (id, state) => ({ id, writing: state ? { state, writerId: 'claude' } : null });
  const writing = { items: [item('a', 'running'), item('b', null), item('c', 'failed')] };
  assert.deepEqual(beingWritten(writing), ['a']);
  assert.deepEqual(beingWritten(undefined), []);
  assert.equal(finishedWriting(writing, { items: [item('b', null)] }), true);
  assert.equal(finishedWriting(writing, { items: [item('a', 'running')] }), false);
  assert.equal(finishedWriting(undefined, writing), false);
});

test('a headline about a news story names the publisher when the search knew it', () => {
  assert.equal(reportsOn({ publisher: 'Example News' }), 'Reports on a story from Example News');
  assert.equal(reportsOn({ publisher: null }), 'Reports on a news story');
});

test('a headline written from a video names its channel and links to the video', () => {
  assert.equal(reportsOn({ kind: 'video', publisher: 'Salon Owners Club' }), 'Written from a video by Salon Owners Club');
  assert.equal(reportsOn({ kind: 'video', publisher: null }), 'Written from a video');
  assert.equal(sourceLinkLabel({ kind: 'video' }), 'Watch the video');
  assert.equal(sourceLinkLabel({ kind: 'news' }), 'Read the story');
});
