import assert from 'node:assert/strict';
import test from 'node:test';
import { articlesToUpdate, changesLine, lastReadLine, losingLine, markdownLink, newerPagesLine, nextReadLine, pageLine, pageName,
  publishedLine, refreshLine, refreshNotes, sharedLine } from '../src/lib/links.ts';

const day = (value) => new Intl.DateTimeFormat(undefined, { dateStyle: 'medium' }).format(new Date(value));
const moment = (value) => new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' }).format(new Date(value));

const page = { id: 'p1', url: 'https://slotwise.example.com/guides/salon-deposits?ref=nav', title: null, source: 'sitemap',
  clicks: null, impressions: null, excluded: false, missingSince: null, seenAt: '2026-12-08T12:00:00Z', createdAt: '2026-12-08T12:00:00Z',
  updatedAt: '2026-12-08T12:00:00Z' };

test('a page reads by its name, or its address without the scheme, with where Pinler found it', () => {
  assert.equal(pageName(page), 'slotwise.example.com/guides/salon-deposits?ref=nav');
  assert.equal(pageName({ ...page, title: 'Salon deposits' }), 'Salon deposits');
  assert.equal(pageLine(page), 'Found in the sitemaps.');
  assert.equal(pageLine({ ...page, source: 'search-console', clicks: 1 }), 'Found in Search Console, 1 click from Google in four weeks.');
  assert.equal(pageLine({ ...page, source: 'manual', clicks: 40 }), 'Added by hand, 40 clicks from Google in four weeks.');
  assert.equal(pageLine({ ...page, excluded: true }), 'Left out. Found in the sitemaps.');
  const gone = '2026-12-01T09:00:00Z';
  assert.equal(pageLine({ ...page, missingSince: gone }), 'Not in the sitemaps since ' + day(gone) + ', so not suggested.');
});

test('a refresh says what each source found and what limited it', () => {
  const result = { pages: 21, added: 3, missing: 1, returned: 0, sitemaps: { found: 1, notes: ['Sitemap entry limit reached.'] },
    searchConsole: { connected: false, found: 0, articles: 0, notes: [] }, refreshedAt: '2026-12-08T12:00:00Z' };
  assert.equal(refreshLine(result), 'Found 1 page in the sitemaps. The list has 21 pages. 3 new pages, 1 page no longer in the sitemaps.');
  const connected = { ...result, searchConsole: { connected: true, found: 20, articles: 2, notes: ['Search Console answered 503.'] } };
  assert.equal(refreshLine(connected), 'Found 1 page in the sitemaps and 20 in Search Console. The list has 21 pages. 3 new pages, 1 page no longer in the sitemaps.');
  assert.deepEqual(refreshNotes(connected), ['Sitemap entry limit reached.', 'Search Console answered 503.']);
});

test('a suggestion is ready to paste and says why it fits', () => {
  const suggestion = { url: 'https://slotwise.example.com/pricing', title: 'Pricing for salons', clicks: 9, shared: ['salon', 'pricing'] };
  assert.equal(markdownLink(suggestion), '[Pricing for salons](https://slotwise.example.com/pricing)');
  assert.equal(markdownLink({ ...suggestion, title: null }), '[slotwise.example.com/pricing](https://slotwise.example.com/pricing)');
  assert.equal(sharedLine(suggestion), 'Shares "salon", "pricing".');
});

test('a read says what changed, when it ran and when the next one is due', () => {
  assert.equal(changesLine({ added: 0, missing: 0, returned: 0 }), 'No change in the list.');
  assert.equal(changesLine({ added: 1, missing: 2, returned: 1 }),
    '1 new page, 2 pages no longer in the sitemaps, 1 page back in the sitemaps.');
  const record = { id: 'r1', trigger: 'manual', sitemapPages: 4, searchPages: 0, added: 0, missing: 0, returned: 2, notes: [],
    createdAt: '2026-12-08T09:30:00Z' };
  assert.equal(lastReadLine(record), 'Last read ' + moment(record.createdAt) + '. 2 pages back in the sitemaps.');
  assert.equal(lastReadLine({ ...record, trigger: 'scheduled' }),
    'Last read ' + moment(record.createdAt) + ' on the schedule. 2 pages back in the sitemaps.');
  assert.equal(nextReadLine(0, '2026-12-15T09:30:00Z'), null);
  assert.equal(nextReadLine(7, null), null);
  assert.equal(nextReadLine(7, '2026-12-15T09:30:00Z'), 'Next read on ' + day('2026-12-15T09:30:00Z') + '.');
});

test('an article to update says when it went out and how its clicks moved', () => {
  assert.equal(publishedLine({ publishedAt: '2026-03-12T10:00:00Z' }), 'Published ' + day('2026-03-12T10:00:00Z') + '.');
  assert.equal(publishedLine({ publishedAt: null }), null);
  const losing = { articleId: 'a1', title: 'How to cut no-shows at a salon', slug: 'how-to-cut-no-shows-at-a-salon',
    url: 'https://slotwise.example.com/blog/how-to-cut-no-shows-at-a-salon', publishedAt: null, clicks: 38, impressions: 900,
    previousClicks: 71, previousImpressions: 1400, readAt: '2026-12-08T09:30:00Z' };
  assert.equal(losingLine(losing), '38 clicks from Google in the last four weeks, 71 the four weeks before.');
  assert.equal(losingLine({ ...losing, clicks: 1 }), '1 click from Google in the last four weeks, 71 the four weeks before.');
});

test('an article in both lists shows once, losing clicks first', () => {
  const pricing = { url: 'https://slotwise.example.com/pricing', title: 'Pricing', clicks: null, shared: ['salon'] };
  const deposits = { url: 'https://slotwise.example.com/deposits', title: 'Deposits', clicks: 4, shared: ['deposit'] };
  assert.equal(newerPagesLine([pricing]), 'It could link to 1 page found after it went out:');
  assert.equal(newerPagesLine([pricing, deposits]), 'It could link to 2 pages found after it went out:');
  const newer = (articleId, pages) => ({ articleId, title: 'Article ' + articleId, slug: articleId,
    url: 'https://slotwise.example.com/blog/' + articleId, publishedAt: '2026-03-12T10:00:00Z', pages });
  const falling = (articleId) => ({ articleId, title: 'Article ' + articleId, slug: articleId,
    url: 'https://slotwise.example.com/blog/' + articleId, publishedAt: null, clicks: 5, impressions: 50, previousClicks: 30,
    previousImpressions: 300, readAt: '2026-12-08T09:30:00Z' });
  const listed = articlesToUpdate({ newerPages: [newer('a', [pricing]), newer('b', [deposits])],
    losingClicks: [falling('b'), falling('c')] });
  assert.deepEqual(listed.map(article => [article.articleId, article.pages.length, article.clicks?.clicks ?? null]),
    [['b', 1, 5], ['c', 0, 5], ['a', 1, null]]);
  assert.deepEqual(articlesToUpdate({ newerPages: [], losingClicks: [] }), []);
});
