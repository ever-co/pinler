import assert from 'node:assert/strict';
import test from 'node:test';
import { runProvider } from '../dist/index.js';

const project = { domain: 'example.org', market: 'US', language: 'en', credentials: { apiKey: 'fixture' } };
const wrapper = 'https://www.google.com/goto?url=opaque';
const row = (position, token) => ({ position, index: position, link: wrapper, link_token: token });

function serve(t, page, replies) {
  const calls = [];
  t.mock.method(globalThis, 'fetch', async (input, options) => {
    const url = new URL(input);
    const engine = url.searchParams.get('engine');
    const body = options.body && JSON.parse(options.body);
    calls.push({ engine, url: url.origin + url.pathname, method: options.method, body,
      authorization: new Headers(options.headers).get('authorization'), redirect: options.redirect });
    if (engine !== 'google_resolve') return Response.json({ search_metadata: { status: 'Success' }, ...page });
    const reply = replies.shift();
    if (reply instanceof Error) throw reply;
    return Response.json(reply ?? {});
  });
  return calls;
}

test('rank resolves each token once, joins reordered replies and preserves rank positions', async t => {
  const calls = serve(t, { organic_results: [row(3, 'a'), row(1, 'b'), row(8, 'a'), row(9)] }, [
    { results: [{ id: 'row-1', link: 'https://outside.example/' }, { id: 'row-0', link: 'https://example.org/guide' }] },
  ]);
  const { observations } = await runProvider('searchapi', 'rank', { keyword: 'guide' }, project);
  assert.equal(calls.length, 2);
  assert.deepEqual(calls[1], { engine: 'google_resolve', method: 'POST', url: 'https://www.searchapi.io/api/v1/search',
    redirect: 'error', authorization: 'Bearer fixture', body: { engine: 'google_resolve',
      results: [{ id: 'row-0', link_token: 'a' }, { id: 'row-1', link_token: 'b' }] } });
  const [rank, ...organic] = observations;
  assert.equal(rank.value, 3);
  assert.equal(rank.details.returned, 3);
  assert.equal(rank.details.searchSubmissions, 1);
  assert.equal(rank.details.supplierRequests, 2);
  assert.deepEqual(rank.details.linkResolution, { wrappedRows: 4, resolvedRows: 3, unresolvedRows: 1,
    attemptedTokens: 2, freeLookupRequests: 1 });
  assert.deepEqual(organic.map(o => [o.value, o.url]), [
    [3, 'https://example.org/guide'], [1, 'https://outside.example/'], [8, 'https://example.org/guide'], [9, wrapper],
  ]);
});

test('AI Mode retries pending tokens only, preserving source indices and incomplete attribution', async t => {
  const calls = serve(t, { reference_links: [row(8, 'a'), row(5, 'b'), row(2, 'c')],
    text_blocks: [{ answer: 'Observed passage.', reference_indexes: [5] }] }, [
    { results: [{ id: 'row-0', error: 'declined', link_token: 'a' }, { id: 'row-1', link_token: 'b' },
      { id: 'row-2', link_token: 'wrong' }], retry_after: 0 },
    { results: [{ id: 'row-1', link: 'https://example.org/cited' }] },
  ]);
  const { observations } = await runProvider('searchapi', 'answers', { prompt: 'Which guide?' }, project);
  assert.deepEqual(calls.map(c => c.engine), ['google_ai_mode', 'google_resolve', 'google_resolve']);
  assert.deepEqual(calls[2].body.results, [{ id: 'row-1', link_token: 'b' }]);
  assert.equal(observations.find(o => o.kind === 'cited-pages').details.coverage, 'partial');
  const citation = observations.find(o => o.kind === 'citation');
  assert.equal(citation.url, 'https://example.org/cited');
  assert.equal(citation.details.passages[0].referenceIndex, 5);
  const receipt = observations.find(o => o.kind === 'collection-receipt');
  assert.equal(receipt.value, 3);
  assert.equal(receipt.details.supplierRequests, 3);
  assert.equal(receipt.details.searchSubmissions, 1);
  assert.equal(receipt.details.linkResolution.freeLookupRequests, 2);
});

test('ambiguous IDs, unsafe destinations, slow retries and failed requests preserve unknown ranks', async t => {
  for (const [name, results] of [
    ['duplicate IDs', [{ id: 'row-0', link: 'https://example.org/' }, { id: 'row-0', link: 'https://outside.example/' }]],
    ['wrong ID', [{ id: 'row-19', link: 'https://example.org/' }]],
    ['protocol', [{ id: 'row-0', link: 'javascript:void(0)' }]],
    ['credentials', [{ id: 'row-0', link: 'https://user:pass@example.org/' }]],
    ['still a redirect', [{ id: 'row-0', link: wrapper }]],
    ['absolute DNS redirect', [{ id: 'row-0', link: 'https://www.google.com./url?opaque' }]],
    ['long retry', [{ id: 'row-0', link_token: 'a' }]],
    ['transport failure', undefined],
  ]) await t.test(name, async sub => {
    const calls = serve(sub, { organic_results: [row(1, 'a')] }, [results ? { results, retry_after: 30 } : new Error('private')]);
    const { observations, recommendations } = await runProvider('searchapi', 'rank', { keyword: 'guide' }, project);
    assert.deepEqual(calls.map(c => c.engine), ['google', 'google_resolve']);
    assert.equal(observations[0].details.linkResolution.unresolvedRows, 1);
    assert.equal(observations[0].details.state, 'result coverage unavailable');
    assert.equal(recommendations.length, 0);
  });
});

test('absolute DNS names retain their publisher identity across rank and answer lookups', async t => {
  await t.test('rank recognizes a dotted initial wrapper and a dotted project destination', async sub => {
    const calls = serve(sub, { organic_results: [{ ...row(2, 'a'), link: 'https://www.google.com./goto?url=opaque' }] },
      [{ results: [{ id: 'row-0', link: 'https://www.example.org./guide' }] }]);
    const { observations } = await runProvider('searchapi', 'rank', { keyword: 'guide' }, project);
    assert.deepEqual(calls.map(c => c.engine), ['google', 'google_resolve']);
    assert.equal(observations[0].value, 2);
  });
  await t.test('a lookup returning a dotted Google redirect leaves answer attribution partial', async sub => {
    serve(sub, { markdown: 'Observed answer.', reference_links: [row(0, 'a')] },
      [{ results: [{ id: 'row-0', link: 'https://www.google.com./goto?url=opaque' }] }]);
    const { observations } = await runProvider('searchapi', 'answers', { prompt: 'Which guide?' }, project);
    const coverage = observations.find(o => o.kind === 'cited-pages');
    assert.equal(coverage.details.coverage, 'partial');
    assert.equal(coverage.value, null);
    assert.equal(observations.filter(o => o.kind === 'citation').length, 0);
  });
});

test('the optional lookup has a fixed token and retry budget per result page', async t => {
  const organic_results = Array.from({ length: 27 }, (_, i) => row(i + 1, 'token-' + i));
  const results = organic_results.slice(0, 25).map((r, i) => ({ id: 'row-' + i, link_token: r.link_token }));
  const calls = serve(t, { organic_results }, [{ results, retry_after: 0 }, { results, retry_after: 0 }]);
  const { observations } = await runProvider('searchapi', 'rank', { keyword: 'guide' }, project);
  assert.equal(calls.length, 3);
  assert.equal(calls[1].body.results.length, 25);
  assert.deepEqual(observations[0].details.linkResolution, { wrappedRows: 27, unresolvedRows: 27,
    resolvedRows: 0, attemptedTokens: 25, freeLookupRequests: 2 });
});
