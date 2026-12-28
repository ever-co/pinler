import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describeProvider, planMetering, runProvider } from '../dist/index.js';

const project = { tenantId: 'fixture', credentials: { apiKey: 'fixture' }, domain: 'example.org', market: 'US', language: 'en' };
const metadata = (id) => ({ id, created_at: '2025-03-01 04:00:00 UTC' });

test('the local answer plan validates the selected surface and preserves rank and keyword metering', () => {
  const { operations } = describeProvider('serpapi', project);
  assert.equal(operations.answers.metering, 'per-call');
  for (const [engine, limit] of [['google_ai_mode', 1], ['google_ai_overview', 2]]) {
    assert.deepEqual(planMetering('serpapi', 'answers', { engine, prompt: 'Where?' }),
      { plannedCalls: limit, meteredRuns: 1, units: limit });
  }
  assert.throws(() => planMetering('serpapi', 'answers', { engine: 'unknown', prompt: 'Where?' }));
  assert.throws(() => planMetering('serpapi', 'answers', { engine: 'google_ai_overview', prompt: ' ' }));
  assert.equal(planMetering('serpapi', 'rank', { keyword: 'fixture' }).plannedCalls, null);
  assert.equal(planMetering('serpapi', 'keywords', { keyword: 'fixture' }).plannedCalls, 1);
});

test('an unresolved second Overview token fails within the planned two submissions', async t => {
  const engines = [];
  t.mock.method(globalThis, 'fetch', url => {
    engines.push(new URL(url).searchParams.get('engine'));
    return Response.json({ search_metadata: { status: 'Success' }, ai_overview: { page_token: 'still-pending' } });
  });
  await assert.rejects(runProvider('serpapi', 'answers', { engine: 'google_ai_overview', prompt: 'Where?' }, project),
    /unresolved Overview continuation/);
  assert.deepEqual(engines, ['google', 'google_ai_overview']);
});

test('rank checks can request a fresh observation and retain the actual supplier receipt', async (t) => {
  const sent = [];
  t.mock.method(globalThis, 'fetch', (url) => {
    const params = new URL(url).searchParams;
    sent.push(params.get('no_cache'));
    return Response.json({ search_metadata: metadata('rank-' + sent.length),
      organic_results: [{ position: 2, title: 'Project', link: 'https://example.org/' }] });
  });
  for (const freshness of [undefined, 'request fresh results']) {
    const { observations } = await runProvider('serpapi', 'rank', { keyword: 'Project', country: 'GB', freshness }, project);
    const rank = observations[0];
    assert.equal(rank.value, 2);
    assert.equal(rank.details.market, 'GB');
    assert.equal(rank.details.observedAt, '2025-03-01T04:00:00Z');
    assert.equal(rank.details.supplierRequests, 1);
    assert.equal(rank.details.supplierSearchId, 'rank-' + sent.length);
  }
  assert.deepEqual(sent, [null,'true']);
});

test('a two-step overview retains both receipts, its requested locale and the supplied source list', async (t) => {
  const responses = [
    { search_metadata: metadata('page'), ai_overview: { page_token: 'fixture' } },
    { search_metadata: metadata('overview'), ai_overview: { text_blocks: [{ snippet: 'Observed answer' }], references: [] } },
  ];
  t.mock.method(globalThis, 'fetch', () => Response.json(responses.shift()));
  const { observations } = await runProvider('serpapi', 'answers', {
    engine: 'google_ai_overview', prompt: 'Why?', country: 'DE',
  }, project);
  assert.equal(observations.find(o => o.kind === 'answer').details.market, 'DE');
  assert.equal(observations.find(o => o.kind === 'cited-pages').value, 0);
  const receipt = observations.find(o => o.kind === 'collection-receipt');
  assert.equal(receipt.value, 2);
  assert.deepEqual(receipt.details.receipts.map(r => r.searchId), ['page','overview']);
});

test('a search surface without an answer retains the date, market and request count', async (t) => {
  t.mock.method(globalThis, 'fetch', () => Response.json({ search_metadata: metadata('empty') }));
  const { observations } = await runProvider('serpapi', 'answers', {
    engine: 'google_ai_mode', prompt: 'Why?', country: 'DE',
  }, project);
  const availability = observations.find(o => o.kind === 'answer-availability');
  assert.equal(availability.details.market, 'DE');
  assert.equal(availability.details.observedAt, '2025-03-01T04:00:00Z');
  assert.equal(observations.find(o => o.kind === 'collection-receipt').value, 1);
  assert.equal(observations.some(o => o.kind === 'cited-pages'), false);
});

test('fresh searches get an extended deadline and a transport failure never resubmits the search', async (t) => {
  const deadlines = [];
  const nativeTimeout = AbortSignal.timeout.bind(AbortSignal);
  t.mock.method(AbortSignal, 'timeout', (ms) => {
    deadlines.push(ms);
    return nativeTimeout(ms);
  });
  const attempts = [];
  t.mock.method(globalThis, 'fetch', (url) => {
    attempts.push(new URL(url));
    throw new DOMException('No response headers arrived', 'TimeoutError');
  });
  await assert.rejects(runProvider('serpapi', 'rank', { keyword: 'Project', freshness: 'request fresh results' }, project));
  assert.deepEqual(deadlines, [300_000]);
  assert.equal(attempts.length, 1);
  assert.equal(attempts[0].searchParams.get('no_cache'), 'true');
  assert.equal(attempts[0].searchParams.has('async'), false);
});

for (const state of ['queued', 'unreadable body', 'gateway error']) {
  test('uses the same free archive receipt after ' + state, async (t) => {
    const id = '0123456789abcdef01234567';
    const requested = [];
    t.mock.method(globalThis, 'fetch', (url, init) => {
      const dest = new URL(url);
      assert.equal(dest.origin, 'https://serpapi.com');
      assert.equal(init.redirect, 'error');
      requested.push(dest.pathname);
      if (requested.length === 1) {
        if (state === 'queued') return Response.json({ search_metadata: { id, status: 'Queued' } });
        return new Response('incomplete', { status: state === 'gateway error' ? 504 : 200, headers: { 'serpapi-search-id': id } });
      }
      return Response.json({ search_metadata: { ...metadata(id), status: 'Success' }, organic_results: [
        { position: 4, title: 'Project', link: 'https://example.org/' },
      ] });
    });
    const { observations: [rank] } = await runProvider('serpapi', 'rank', { keyword: 'Project' }, project);
    assert.equal(rank.value, 4);
    assert.equal(rank.details.supplierSearchId, id);
    assert.equal(rank.details.supplierRequests, 2);
    assert.equal(rank.details.searchSubmissions, 1);
    assert.equal(rank.details.archiveReads, 1);
    assert.deepEqual(requested, ['/search.json', '/searches/' + id + '.json']);
  });
}

test('a failed archive or mismatched receipt is never attributed to a measurement', async (t) => {
  const id = '0123456789abcdef01234567';
  for (const response of [new Response(null, { status: 403 }), Response.json({ search_metadata: { id: 'wrong' } })]) {
    let calls = 0;
    const mock = t.mock.method(globalThis, 'fetch', () => ++calls === 1
      ? Response.json({ search_metadata: { id, status: 'Processing' } })
      : response);
    await assert.rejects(runProvider('serpapi', 'rank', { keyword: 'Project' }, project));
    assert.equal(calls, 2);
    mock.mock.restore();
  }
});

test('a fresh observation arriving after the generic ninety-second deadline still completes', async (t) => {
  t.mock.timers.enable({ apis: ['setTimeout'] });
  t.mock.method(AbortSignal, 'timeout', (ms) => {
    const timeout = new AbortController();
    setTimeout(() => timeout.abort(), ms);
    return timeout.signal;
  });
  t.mock.method(globalThis, 'fetch', (_url, { signal }) => new Promise((resolve, reject) => {
    signal.addEventListener('abort', () => reject(signal.reason), { once: true });
    setTimeout(() => resolve(Response.json({ organic_results: [] }, {
      headers: { 'serpapi-search-id': '0123456789abcdef01234567' },
    })), 110_000);
  }));
  const collection = runProvider('serpapi', 'rank', { keyword: 'Project', freshness: 'request fresh results' }, project);
  t.mock.timers.tick(110_000);
  const { observations: [rank] } = await collection;
  assert.equal(rank.details.supplierSearchId, '0123456789abcdef01234567');
  assert.equal(rank.details.supplierRequests, 1);
});
