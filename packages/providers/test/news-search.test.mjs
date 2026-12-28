import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describeProvider, planMetering, runProvider } from '../dist/index.js';

const project = { tenantId: 'fixture', credentials: { apiKey: 'fixture' }, domain: 'slotwise.example.com', market: 'GB',
  language: 'en' };

test('a news search is one metered search on the news engine', () => {
  const { operations } = describeProvider('serpapi', project);
  assert.equal(operations.news.metered, true);
  assert.deepEqual(operations.news.fields.find(field => field.name === 'order').options, ['most relevant', 'newest first']);
  assert.deepEqual(planMetering('serpapi', 'news', { query: 'salon no-shows' }), { meteredRuns: 1, plannedCalls: null, units: 1 });
});

test('news results keep each story once with its publisher, date and receipt, clusters included', async t => {
  const sent = [];
  t.mock.method(globalThis, 'fetch', url => {
    sent.push(Object.fromEntries(new URL(url).searchParams));
    return Response.json({
      search_metadata: { id: 'news-search', status: 'Success', created_at: '2026-12-08 09:00:00 UTC' },
      news_results: [
        { position: 1, title: 'Salons add deposits as no-shows climb', link: 'https://news.example.com/salons-deposits',
          source: { name: 'Example News', icon: 'https://tracker.example/icon.png', authors: ['Ana Ruiz'] },
          thumbnail: 'https://tracker.example/pixel.gif', date: '12/07/2026, 08:00 AM, +0000 UTC',
          iso_date: '2026-12-07T08:00:00Z' },
        { position: 2, title: 'Booking apps', highlight: { title: 'Booking apps cut missed visits by a third',
          link: 'https://trade.example.org/booking-apps', source: { name: 'Trade Weekly' }, iso_date: 'yesterday' },
          stories: [
            { title: 'Salons add deposits as no-shows climb', link: 'https://news.example.com/salons-deposits' },
            { title: 'A story without an address' },
            { title: 'Script link', link: 'javascript:alert(1)' },
            { title: 'Reminder texts for clinics', link: 'https://clinics.example.net/reminders', source: { name: ' ' } },
          ] },
      ],
    });
  });
  const { observations } = await runProvider('serpapi', 'news', { query: ' salon no-shows ', order: 'newest first' }, project);
  assert.deepEqual(sent, [{ engine: 'google_news', q: 'salon no-shows', hl: 'en', gl: 'gb', so: '1', api_key: 'fixture' }]);
  const [summary, ...stories] = observations;
  assert.deepEqual([summary.kind, summary.label, summary.value], ['news-search', 'salon no-shows', 3]);
  assert.deepEqual([summary.details.order, summary.details.supplierSearchId, summary.details.observedAt],
    ['newest first', 'news-search', '2026-12-08T09:00:00Z']);
  assert.deepEqual(stories.map(story => [story.kind, story.value, story.label, story.url, story.details]), [
    ['news', 1, 'Salons add deposits as no-shows climb', 'https://news.example.com/salons-deposits',
      { publisher: 'Example News', publishedAt: '2026-12-07T08:00:00Z' }],
    ['news', 2, 'Booking apps cut missed visits by a third', 'https://trade.example.org/booking-apps',
      { publisher: 'Trade Weekly', publishedAt: null }],
    ['news', 3, 'Reminder texts for clinics', 'https://clinics.example.net/reminders', { publisher: null, publishedAt: null }],
  ]);
});

test('a news search sorts by relevance unless asked, and keeps at most 20 stories', async t => {
  const sent = [];
  const many = Array.from({ length: 25 }, (_, index) => ({ title: 'Story ' + index, link: 'https://news.example.com/' + index }));
  t.mock.method(globalThis, 'fetch', url => {
    sent.push(Object.fromEntries(new URL(url).searchParams));
    return Response.json({ search_metadata: { id: 'news-many', status: 'Success' }, news_results: many });
  });
  const { observations } = await runProvider('serpapi', 'news', { query: 'salon', country: 'US' }, project);
  assert.equal(sent[0].so, undefined);
  assert.equal(sent[0].gl, 'us');
  assert.equal(observations[0].value, 20);
  assert.equal(observations.length, 21);
});

test('a news search refuses an empty or long phrase or an unknown order before any request, and a failed search says so',
  async t => {
    const calls = t.mock.method(globalThis, 'fetch', () => Response.json({ search_metadata: { status: 'Error' }, error: 'Quota' }));
    await assert.rejects(runProvider('serpapi', 'news', { query: '  ' }, project));
    await assert.rejects(runProvider('serpapi', 'news', { query: 'a'.repeat(201) }, project));
    await assert.rejects(runProvider('serpapi', 'news', { query: 'salon', order: 'oldest first' }, project));
    assert.equal(calls.mock.callCount(), 0);
    await assert.rejects(runProvider('serpapi', 'news', { query: 'salon' }, project), /news search/);
  });
