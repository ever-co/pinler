import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describeProvider, runProvider } from '../dist/index.js';

const project = {
  tenantId: 'first', domain: 'example.org', market: 'US', language: 'en',
  credentials: { apiKey: 'local-fixture' },
};
const keyword = 'source measurement';
const prompt = 'Which page explains the measurement?';
const metadata = { id: 'fixture', status: 'Success', created_at: '2026-07-01T10:30:00Z' };

function supplier(t, payload, check = () => {}) {
  t.mock.method(globalThis, 'fetch', async (target, init) => {
    const url = new URL(target);
    assert.equal(url.origin + url.pathname, 'https://www.searchapi.io/api/v1/search');
    assert.equal(new Headers(init.headers).get('Authorization'), 'Bearer local-fixture');
    assert.equal(url.href.includes('local-fixture'), false);
    check(url.searchParams);
    return Response.json(payload);
  });
}

test('the two providers use independent credentials and tenant overrides', (t) => {
  const before = process.env.SEARCHAPI_API_KEY;
  t.after(() => {
    if (before === undefined) delete process.env.SEARCHAPI_API_KEY;
    else process.env.SEARCHAPI_API_KEY = before;
  });
  delete process.env.SEARCHAPI_API_KEY;
  assert.equal(describeProvider('searchapi').configured, false);
  process.env.SEARCHAPI_API_KEY = 'deployment-fixture';
  assert.equal(describeProvider('searchapi').configured, true);
  assert.equal(describeProvider('searchapi', { credentials: {} }).configured, false);
  assert.equal(describeProvider('serpapi', { credentials: {} }).configured, false);
  assert.deepEqual(describeProvider('searchapi', project).capabilities, ['rank', 'answers', 'local-grid', 'keywords']);
});

test('organic rank records the supplied position, result depth and localized device', async (t) => {
  supplier(t, { search_metadata: metadata, organic_results: [
    { position: 1, link: 'https://other.example/', title: 'Other' },
    { position: 3, link: 'https://research.example.org/page', title: 'Measurements' },
  ] }, (params) => {
    assert.equal(params.get('engine'), 'google');
    assert.equal(params.get('q'), keyword);
    assert.equal(params.get('hl'), 'en');
    assert.equal(params.get('gl'), 'us');
    assert.equal(params.get('device'), 'mobile');
  });
  const { observations } = await runProvider('searchapi', 'rank', { keyword, device: 'mobile' }, project);
  assert.equal(observations[0].value, 3);
  assert.equal(observations[0].details.returned, 2);
  assert.equal(observations[0].details.supplierSearchId, 'fixture');
});

test('a rank miss uses the observed result page and preserves a city market', async (t) => {
  supplier(t, { search_metadata: metadata, organic_results: [{ position: 4, link: 'https://other.example/' }] }, (params) => {
    assert.equal(params.get('location'), 'Madrid, Spain');
    assert.equal(params.has('gl'), false);
    assert.equal(params.get('device'), 'desktop');
  });
  const { observations } = await runProvider('searchapi', 'rank', { keyword }, { ...project, market: 'Madrid, Spain' });
  assert.equal(observations[0].value, null);
  assert.equal(observations[0].details.state, 'not in returned results');
});

test('AI Mode reports owned evidence, missing sources and unresolved links distinctly', async (t) => {
  const page = 'https://example.org/measurement';
  const cases = [
    { sources: [{ link: page, title: 'Measurement' }], value: 1, coverage: 'supplied' },
    { sources: [], value: 0, coverage: 'supplied' },
    { sources: undefined, value: null, coverage: 'not supplied' },
    { sources: [{ link: 'https://www.google.com/goto?url=opaque' }], value: null, coverage: 'partial' },
  ];
  for (const { sources, value, coverage } of cases) {
    await t.test(coverage + ' ' + value, async (sub) => {
      supplier(sub, {
        search_metadata: metadata, markdown: 'See [measurement](' + page + ').',
        reference_links: sources, web_results: [{ link: 'https://other.example/' }],
      }, (params) => {
        assert.equal(params.get('engine'), 'google_ai_mode');
        assert.equal(params.get('q'), prompt);
      });
      const { observations } = await runProvider('searchapi', 'answers', { prompt }, project);
      const cited = observations.find((o) => o.kind === 'cited-pages');
      assert.equal(cited.value, value);
      assert.equal(cited.details.coverage, coverage);
      assert.equal(cited.details.method, 'search-surface');
      assert.equal(cited.details.supplierSearchId, metadata.id);
      assert.equal(cited.details.observedAt, metadata.created_at);
      assert.equal(cited.details.engine, 'google_ai_mode');
      if (value === 1) assert.equal(observations.find((o) => o.kind === 'citation').url, page);
    });
  }
});

test('structured blocks preserve an answer when markdown is absent', async (t) => {
  supplier(t, { search_metadata: metadata, text_blocks: [
    { type: 'ordered_list', items: [{ type: 'paragraph', answer: 'Observed answer.' }] },
    { type: 'table', table: { headers: ['Count'], rows: [['12']] } },
  ] });
  const { observations } = await runProvider('searchapi', 'answers', { prompt }, project);
  assert.equal(observations[0].value, 'Observed answer.\nCount\n12');
});

test('a completed search with no answer is an availability observation', async (t) => {
  supplier(t, { search_metadata: metadata, web_results: [{ link: 'https://example.org' }] });
  const { observations } = await runProvider('searchapi', 'answers', { prompt }, project);
  assert.equal(observations.length, 1);
  assert.equal(observations[0].kind, 'answer-availability');
  assert.equal(observations[0].details.market, 'US');
  assert.equal(observations[0].value, null);
});

test('an unsuccessful request fails without copying supplier errors into a run', async (t) => {
  supplier(t, { search_metadata: { status: 'Error' }, error: 'private fixture message' });
  await assert.rejects(runProvider('searchapi', 'answers', { prompt }, project), {
    message: 'SearchApi could not complete the request. Check the connection and quota.',
  });
});
