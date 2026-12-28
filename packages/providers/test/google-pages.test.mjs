import assert from 'node:assert/strict';
import { test } from 'node:test';
import { InspectionError, searchAnalyticsEndpoint, searchConsolePages, searchConsolePagesUnder } from '../dist/index.js';

const prefix = { domain: 'slotwise.example.com', siteUrl: 'https://www.slotwise.example.com/blog/', accessToken: 'access-1' };
const range = { startDate: '2026-11-08', endDate: '2026-12-05' };

function google(t, answer) {
  const native = globalThis.fetch;
  const calls = [];
  globalThis.fetch = async (url, init) => {
    calls.push({ href: String(url), body: JSON.parse(init.body), headers: new Headers(init.headers) });
    return answer();
  };
  t.after(() => { globalThis.fetch = native; });
  return calls;
}

test('the property pages come back most clicked first, inside the property and without fragments', async t => {
  const calls = google(t, () => Response.json({ rows: [
    { keys: ['https://www.slotwise.example.com/blog/no-shows'], clicks: 4, impressions: 90 },
    { keys: ['https://www.slotwise.example.com/blog/deposits#pricing'], clicks: 12, impressions: 300 },
    { keys: ['https://www.slotwise.example.com/pricing'], clicks: 40, impressions: 800 },
    { keys: ['https://user:pass@www.slotwise.example.com/blog/private'], clicks: 2, impressions: 5 },
    { keys: ['javascript:alert(1)'], clicks: 9, impressions: 9 },
    { keys: [], clicks: 1, impressions: 1 },
  ] }));
  const pages = await searchConsolePages(prefix, range);
  assert.deepEqual(pages, [
    { url: 'https://www.slotwise.example.com/blog/deposits', clicks: 12, impressions: 300 },
    { url: 'https://www.slotwise.example.com/blog/no-shows', clicks: 4, impressions: 90 },
  ]);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].href, searchAnalyticsEndpoint(prefix.siteUrl));
  assert.equal(calls[0].href, 'https://www.googleapis.com/webmasters/v3/sites/https%3A%2F%2Fwww.slotwise.example.com%2Fblog%2F/searchAnalytics/query');
  assert.deepEqual(calls[0].body, { ...range, dimensions: ['page'], type: 'web', rowLimit: 500 });
  assert.equal(calls[0].headers.get('authorization'), 'Bearer access-1');
});

test('the pages under an address come from a filtered report, and a full report says it may miss some', async t => {
  const under = 'https://www.slotwise.example.com/blog/';
  const calls = google(t, () => Response.json({ rows: [
    { keys: ['https://www.slotwise.example.com/blog/no-shows'], clicks: 4, impressions: 90 },
    { keys: ['https://www.slotwise.example.com/other/blog/x'], clicks: 7, impressions: 20 },
  ] }));
  const report = await searchConsolePagesUnder(prefix, range, under);
  assert.deepEqual(report, { pages: [{ url: under + 'no-shows', clicks: 4, impressions: 90 }], complete: true });
  assert.deepEqual(calls[0].body, { ...range, dimensions: ['page'], type: 'web', rowLimit: 1000,
    dimensionFilterGroups: [{ filters: [{ dimension: 'page', operator: 'contains', expression: under }] }] });
  const full = Array.from({ length: 1000 }, (_, index) => ({ keys: [under + 'post-' + index], clicks: 1, impressions: 2 }));
  google(t, () => Response.json({ rows: full }));
  const cut = await searchConsolePagesUnder(prefix, range, under);
  assert.equal(cut.pages.length, 1000);
  assert.equal(cut.complete, false);
});

test('an empty report gives no pages, and a refusal says whether asking again can help', async t => {
  google(t, () => Response.json({}));
  assert.deepEqual(await searchConsolePages(prefix, range), []);
  const cases = [[403, /cannot read/, false], [400, /page report request/, false], [429, /report limit/, true],
    [502, /answered 502/, true]];
  for (const [status, message, retry] of cases) {
    google(t, () => new Response('{}', { status }));
    await assert.rejects(searchConsolePages(prefix, range), error => {
      assert.ok(error instanceof InspectionError);
      assert.match(error.message, message);
      assert.equal(error.retry, retry);
      return true;
    });
  }
  await assert.rejects(searchConsolePages({ domain: 'slotwise.example.com' }, range), /Connect Search Console/);
});
