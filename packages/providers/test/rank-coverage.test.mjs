import assert from 'node:assert/strict';
import test from 'node:test';
import { runProvider } from '../dist/index.js';

const ctx = { domain: 'example.org', market: 'US', language: 'en',
  credentials: { apiKey: 'synthetic-key', login: 'fixture', password: 'fixture' } };
function reply(provider, list, createdAt) {
  if (provider === 'dataforseo') return {
    status_code: 20000, tasks: [{ status_code: 20000, result: [{
      items: list?.map(row => ({ type: 'organic', url: row.link, rank_group: row.position }))
    }] }]
  };
  return { search_metadata: { status: 'Success', id: 'rank-fixture', created_at: createdAt }, organic_results: list };
}
for (const provider of ['searchapi', 'serpapi', 'dataforseo']) {
  test(provider + ' distinguishes rank outcomes and chooses the best reported project position', async t => {
    let list;
    let createdAt = '2026-07-15T10:17:00Z';
    t.mock.method(globalThis, 'fetch', async () => Response.json(reply(provider, list, createdAt)));
    async function collect(values) {
      list = values;
      return runProvider(provider, 'rank', { keyword: 'field guide' }, ctx);
    }
    for (const [items, state, position, count] of [
      [undefined, 'result coverage unavailable', null, 0],
      [[], 'empty result list', null, 0],
      [[{ link: 'not a URL' }], 'result coverage unavailable', null, 0],
      [[{ link: 'https://www.google.com/goto?id=fixture' }], 'result coverage unavailable', null, 0],
      [[{ link: 'https://outside.example/' }, { link: 'https://www.google.com/url?q=fixture' }], 'partial result list', null, 1],
      [[{ link: 'https://outside.example/' }, { link: 'bad' }], 'partial result list', null, 1],
      [[{ link: 'https://outside.example/', position: 1 }], 'not in returned results', null, 1],
      [[{ link: 'https://example.org/', position: -1 }], 'found', null, 1],
      [[{ link: 'https://example.org/', position: 1.5 }], 'found', null, 1],
      [[{ link: 'https://example.org/missing' }, { link: 'https://example.org/second', position: 8 },
        { link: 'https://example.org/third', position: 3 }], 'found', 3, 3]
    ]) {
      const result = await collect(items);
      const rank = result.observations[0];
      assert.equal(rank.details.state, state);
      assert.equal(rank.value, position);
      assert.equal(rank.details.returned, count);
      if (provider === 'searchapi') assert.equal(rank.details.observedAt, createdAt);
      if (position === 3) assert.equal(rank.url, 'https://example.org/third');
      assert.equal(result.recommendations.some(item => item.title === 'Review the pages ranking for this query'),
        state === 'not in returned results');
    }
    if (provider === 'searchapi') {
      createdAt = 'unspecified';
      assert.equal((await collect([])).observations[0].details.observedAt, undefined);
    }
  });
}
