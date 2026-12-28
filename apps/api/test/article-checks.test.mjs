import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { test } from 'node:test';
import { articleChecks, articleHash, blockingChecks, linksIn, linksToSite, wordCount } from '../dist/article-checks.js';

const filler = (count) => Array.from({ length: count }, (_, index) => 'word' + index).join(' ');
const context = { keyword: 'booking widget', avoid: ['pricing lawsuits'], excludedCompetitors: ['Globex', 'acme.com'] };
const draft = (values = {}) => ({
  title: 'How a booking widget fills your calendar',
  slug: 'booking-widget',
  metaDescription: 'What a booking widget does, how clients pick a time, and what to check before you add one to your site.',
  markdown: 'A booking widget lets clients pick a time.\n\n## Setup\n\n' + filler(320),
  sources: [],
  ...values,
});
const codes = (checks) => checks.map(check => check.code);

test('a complete draft passes every check', () => {
  assert.deepEqual(articleChecks(draft(), context), []);
});

test('naming an excluded competitor or an avoided topic blocks approval', () => {
  const named = articleChecks(draft({ markdown: draft().markdown + '\n\nUnlike Globex, it is free.' }), context);
  assert.deepEqual(codes(blockingChecks(named)), ['excluded-competitor']);
  assert.match(named[0].message, /"Globex"/);
  const linked = articleChecks(draft({ markdown: draft().markdown + '\n\n[A review](https://acme.com/review)' }), context);
  assert.deepEqual(codes(blockingChecks(linked)), ['excluded-competitor']);
  const inMeta = articleChecks(draft({ metaDescription: draft().metaDescription + ' No pricing lawsuits.' }), context);
  assert.deepEqual(codes(blockingChecks(inMeta)), ['avoided-topic']);
});

test('scripts, frames, handlers and unsafe link schemes block approval', () => {
  const script = articleChecks(draft({ markdown: draft().markdown + '\n\n<script>alert(1)</script>' }), context);
  assert.deepEqual(codes(blockingChecks(script)), ['unsafe-html']);
  const handler = articleChecks(draft({ markdown: draft().markdown + '\n\n<img src="x" onerror="go()">' }), context);
  assert.deepEqual(codes(blockingChecks(handler)), ['unsafe-html']);
  const link = articleChecks(draft({ markdown: draft().markdown + '\n\n[Click](javascript:alert(1))' }), context);
  assert.deepEqual(codes(blockingChecks(link)), ['unsafe-link']);
  assert.match(link[0].message, /"javascript:"/);
  const safe = draft({ markdown: draft().markdown + '\n\n[Docs](/docs) [Mail](mailto:team@example.com) <https://example.com>' });
  assert.deepEqual(blockingChecks(articleChecks(safe, context)), []);
});

test('a missing meta description blocks and an odd length warns', () => {
  const missing = articleChecks(draft({ metaDescription: '  ' }), context);
  assert.deepEqual(codes(missing), ['missing-meta-description']);
  const short = articleChecks(draft({ metaDescription: 'Too short.' }), context);
  assert.deepEqual(codes(short), ['meta-description-length']);
  assert.equal(short[0].severity, 'warning');
  assert.match(short[0].message, /10 characters/);
});

test('structure, length and the query only warn', () => {
  const checks = articleChecks(draft({
    title: 'A very long title about calendars that keeps going well past the length results show',
    markdown: '# Calendars\n\nClients pick a time. 40% of them book at night.\n\n' + filler(50),
  }), context);
  assert.deepEqual(codes(checks), ['long-title', 'short-article', 'extra-top-heading', 'keyword-missing',
    'unsourced-figures']);
  assert.ok(checks.every(check => check.severity === 'warning'));
  assert.match(checks[1].message, /only 61 words/);
  const sourced = articleChecks(draft({ markdown: '40% book at night.\n\n## Why\n\n' + filler(320),
    sources: ['https://example.com/study'] }), context);
  assert.ok(!codes(sourced).includes('unsourced-figures'));
  const unsplit = articleChecks(draft({ markdown: 'A booking widget. ' + filler(320) }), context);
  assert.deepEqual(codes(unsplit), ['no-sections']);
});

test('the hash covers every published field and nothing else', () => {
  const base = articleHash(draft());
  assert.match(base, /^[a-f0-9]{64}$/);
  assert.equal(articleHash(draft()), base);
  for (const change of [{ title: 'Other' }, { slug: 'other' }, { metaDescription: 'Other' }, { markdown: 'Other' },
    { sources: ['https://example.com'] }]) {
    assert.notEqual(articleHash(draft(change)), base);
  }
});

test('an article without a cover keeps the hash it had before covers, and a cover changes it', () => {
  const plain = draft();
  const before = createHash('sha256').update(JSON.stringify([plain.title, plain.slug, plain.metaDescription,
    plain.markdown, plain.sources])).digest('hex');
  assert.equal(articleHash(plain), before);
  assert.equal(articleHash({ ...plain, cover: null }), before);
  const cover = { source: 'commons', url: 'https://upload.wikimedia.org/thumb/chair.jpg', width: 1200, height: 800,
    alt: 'An empty salon chair', page: 'https://commons.wikimedia.org/wiki/File:Chair.jpg', title: 'Chair.jpg',
    license: 'CC0', licenseUrl: null, creator: null, attributionRequired: false, credit: 'Photo via Wikimedia Commons, CC0' };
  const covered = articleHash({ ...plain, cover });
  assert.notEqual(covered, before);
  assert.notEqual(articleHash({ ...plain, cover: { ...cover, alt: 'A salon chair by the window' } }), covered);
});

test('word counts skip link targets and links are read from both forms', () => {
  assert.equal(wordCount('Read [the guide](https://example.com/a/very/long/path) today.'), 4);
  assert.equal(wordCount(''), 0);
  assert.deepEqual(linksIn('[a](https://a.example) and <https://b.example> and [c](</c> "t")'),
    ['https://a.example', '/c', 'https://b.example']);
});

test('a link to the project domain or a relative path counts as internal, a section of the page does not', () => {
  assert.equal(linksToSite('[Pricing](/pricing)', 'slotwise.example.com'), true);
  assert.equal(linksToSite('[Guide](https://www.slotwise.example.com/guide)', 'slotwise.example.com'), true);
  assert.equal(linksToSite('[Elsewhere](https://notslotwise.example.com/)', 'slotwise.example.com'), false);
  assert.equal(linksToSite('[FAQ](#faq) and <mailto:hello@slotwise.example.com>', 'slotwise.example.com'), false);
});

test('an article with nothing linked on the site gets a warning only when the site has pages to link to', () => {
  const article = { title: 'Cut salon no-shows', slug: 'salon-no-shows', metaDescription: 'x'.repeat(100),
    markdown: 'Cut salon no-shows.\n\n## Why\n\n' + filler(320), sources: [] };
  const base = { keyword: 'salon no-shows', avoid: [], excludedCompetitors: [] };
  const found = (values) => articleChecks(article, { ...base, ...values }).map(check => check.code);
  assert.ok(!found({}).includes('no-internal-links'));
  assert.ok(!found({ linkableDomain: null }).includes('no-internal-links'));
  const warned = articleChecks(article, { ...base, linkableDomain: 'slotwise.example.com' })
    .find(check => check.code === 'no-internal-links');
  assert.equal(warned.severity, 'warning');
  assert.match(warned.message, /slotwise\.example\.com/);
  const linked = { ...article, markdown: article.markdown + '\n\nRead [the deposit policy](/blog/deposit-policy).' };
  assert.ok(!articleChecks(linked, { ...base, linkableDomain: 'slotwise.example.com' })
    .some(check => check.code === 'no-internal-links'));
});

test('a news article must link the story it reports on, in either link form, before it can be approved', () => {
  const story = 'https://news.example.com/salons-deposits';
  const withStory = { ...context, storyUrl: story };
  assert.ok(!codes(articleChecks(draft(), context)).includes('source-missing'));
  const missing = blockingChecks(articleChecks(draft(), withStory));
  assert.deepEqual(codes(missing), ['source-missing']);
  assert.match(missing[0].message, /news\.example\.com\/salons-deposits/);
  const linked = (markdown) => codes(articleChecks(draft({ markdown: draft().markdown + '\n\n' + markdown }), withStory));
  assert.ok(!linked('As [Example News reported](https://news.example.com/salons-deposits), deposits help.').includes('source-missing'));
  assert.ok(!linked('Source: <https://NEWS.example.com/salons-deposits#latest>').includes('source-missing'));
  assert.ok(linked('As [Example News reported](https://news.example.com/salons-deposits-2), deposits help.')
    .includes('source-missing'));
  assert.ok(linked('See news.example.com/salons-deposits for more.').includes('source-missing'));
});

test('an article from a video must show that video, under any address of it, before it can be approved', () => {
  const withVideo = { ...context, videoUrl: 'https://www.youtube.com/watch?v=dQw4w9WgXcQ' };
  const missing = blockingChecks(articleChecks(draft(), withVideo));
  assert.deepEqual(codes(missing), ['source-missing']);
  assert.match(missing[0].message, /does not show the video it is written from \(https:\/\/www\.youtube\.com\/watch\?v=dQw4w9WgXcQ\)/);
  const shown = (markdown) => codes(articleChecks(draft({ markdown: 'Deposits cut no-shows.\n\n' + markdown + '\n\n'
    + draft().markdown }), withVideo));
  assert.ok(!shown('https://www.youtube.com/watch?v=dQw4w9WgXcQ').includes('source-missing'));
  assert.ok(!shown('  https://youtu.be/dQw4w9WgXcQ  ').includes('source-missing'));
  assert.ok(!shown('[How salons stopped no-shows](https://www.youtube.com/shorts/dQw4w9WgXcQ)').includes('source-missing'));
  assert.ok(shown('https://www.youtube.com/watch?v=aaaaaaaaaaa').includes('source-missing'));
  assert.ok(shown('Watch it at youtube.com/watch?v=dQw4w9WgXcQ today.').includes('source-missing'));
});
