import assert from 'node:assert/strict';
import test from 'node:test';
import { canCheckNow, checkingSoon, indexCheckLine, shortDate, uncheckedArticles } from '../src/lib/publishing.ts';

const url = 'https://slotwise.example.com/blog/salon-no-shows';
const check = { id: 'k1', articleId: 'a1', articleTitle: 'How to cut salon no-shows', url, state: 'waiting',
  startedAt: '2026-12-08T12:00:00Z', checks: 0, attempts: 0, availableAt: '2026-12-09T12:00:00Z', verdict: null,
  coverage: null, lastCrawlAt: null, reportUrl: null, error: null, checkedAt: null, createdAt: '2026-12-08T12:00:00Z',
  updatedAt: '2026-12-08T12:00:00Z' };

test('each line says what Google knows about the address and when Pinler asks next', () => {
  assert.equal(indexCheckLine(check), url + ': first check on ' + shortDate('2026-12-09T12:00:00Z') + '.');
  const waiting = { ...check, checks: 1, coverage: 'Discovered - currently not indexed', availableAt: '2026-12-11T12:00:00Z' };
  assert.equal(indexCheckLine(waiting), url + ': not on Google yet. Search Console: Discovered - currently not indexed.'
    + ' Next check on ' + shortDate('2026-12-11T12:00:00Z') + '.');
  const indexed = { ...check, state: 'indexed', checks: 2, lastCrawlAt: '2026-12-10T12:00:00Z' };
  assert.equal(indexCheckLine(indexed), url + ': on Google. Last crawled ' + shortDate('2026-12-10T12:00:00Z') + '.');
  assert.equal(indexCheckLine({ ...check, state: 'not_indexed', checks: 4, coverage: 'Crawled - currently not indexed' }),
    url + ': not on Google at the last check. Search Console: Crawled - currently not indexed.');
  assert.equal(indexCheckLine({ ...check, state: 'failed', error: 'Connect Search Console under Connections, then check this address again.' }),
    url + ': not checked. Connect Search Console under Connections, then check this address again.');
  assert.equal(indexCheckLine({ ...check, state: 'stopped', error: 'The article was taken down.' }),
    url + ': checks stopped. The article was taken down.');
  assert.equal(indexCheckLine({ ...check, state: 'checking' }), url + ': asking Search Console now.');
  const retry = { ...check, attempts: 1, error: 'Search Console answered 503.' };
  assert.match(indexCheckLine(retry), /: Search Console answered 503\. Pinler asks again at .+\.$/);
});

test('an address can be checked now unless it is being asked about or the article left it', () => {
  assert.equal(canCheckNow(check), true);
  assert.equal(canCheckNow({ ...check, state: 'not_indexed' }), true);
  assert.equal(canCheckNow({ ...check, state: 'checking' }), false);
  assert.equal(canCheckNow({ ...check, state: 'stopped' }), false);
});

test('the list refreshes only while a check runs or is about to', () => {
  const now = Date.parse('2026-12-09T11:59:00Z');
  assert.equal(checkingSoon([check], now), true);
  assert.equal(checkingSoon([check], Date.parse('2026-12-08T12:00:00Z')), false);
  assert.equal(checkingSoon([{ ...check, state: 'checking' }], 0), true);
  assert.equal(checkingSoon([{ ...check, state: 'indexed' }], now), false);
  assert.equal(checkingSoon(undefined, now), false);
});

test('published articles without a check are the ones left to check', () => {
  const articles = [{ id: 'a1', publishedRevision: 1 }, { id: 'a2', publishedRevision: 2 }, { id: 'a3', publishedRevision: null }];
  assert.deepEqual(uncheckedArticles(articles, [check]).map(article => article.id), ['a2']);
});
