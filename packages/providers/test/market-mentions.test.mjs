import assert from 'node:assert/strict';
import test from 'node:test';
import { runProvider } from '../dist/index.js';

const project = { domain: 'www.journal.example', market: 'US', language: 'en', credentials: { login: 'test', password: 'test' } };
function transport(t, result, extra = {}) {
  const calls = [];
  t.mock.method(globalThis, 'fetch', async (url, options) => {
    const [body] = JSON.parse(options.body);
    calls.push({ url: String(url), body });
    return Response.json({ status_code: 20000, tasks: [{ id: 'research-test', status_code: 20000, data: body, result, ...extra }] });
  });
  return calls;
}
const research = (cap, input, ctx = project) => runProvider('dataforseo', cap, input, ctx);
test('buyer-topic research records only indexed source domains and safely encodes literal search terms', async t => {
  const calls = transport(t, [{ aggregated_metrics: {
    sources_domain: [{ key: 'Editor.Example', mentions: 8, ai_search_volume: 89 }, { key: 'reader.example', mentions: null }],
    search_results_domain: [{ key: 'unrelated.example', mentions: 100 }],
  }, items: null }], { cost: 0.014 });
  const result = await research('market-sources', { keyword: 'C++ 50%', platform: 'chat_gpt' });
  assert.equal(calls.length, 1); assert.equal(calls[0].url, 'https://api.dataforseo.com/v3/ai_optimization/llm_mentions/target_metrics/live');
  assert.deepEqual(calls[0].body, { location_name: 'United States', language_code: 'en', platform: 'chat_gpt', internal_list_limit: 10,
    target: [{ keyword: 'C%2B%2B 50%25', search_filter: 'include', search_scope: ['question'], match_type: 'word_match' }] });
  const [first, second, receipt] = result.observations;
  assert.deepEqual([first.kind, first.label, first.value, first.details.aiSearchVolume], ['market-source-domain', 'editor.example', 8, 89]);
  assert.deepEqual([second.value, second.details.aiSearchVolume], [null, null]);
  assert.deepEqual([receipt.value, receipt.details.returnedRows, receipt.details.keyword], [1, 2, 'C++ 50%']);
  assert.deepEqual(result.recommendations[0].evidence, [0,1]); assert.deepEqual(result.cost, { amount: 0.014, currency: 'USD' });
});
test('a source domain history preserves calendar gaps, zero, missing volume and the bounded period', async t => {
  const calls = transport(t, [{ items_count: 3, items: [
    { year: 2025, month: 10, metrics: { mentions: 0, ai_search_volume: 0 } },
    { year: 2025, month: 8, metrics: { mentions: 17, ai_search_volume: null } },
    { year: 2025, month: 7, metrics: { mentions: 4, ai_search_volume: 2 } },
  ] }]);
  const { observations, cost } = await research('market-history', { dateFrom: '2025-08-01', dateTo: '2025-10-31', locationCode: 2840 });
  assert.equal(calls[0].url, 'https://api.dataforseo.com/v3/ai_optimization/llm_mentions/historical/live');
  assert.deepEqual(calls[0].body.target, [{ domain: 'journal.example', search_filter: 'include', search_scope: ['sources'], include_subdomains: true }]);
  assert.equal(calls[0].body.platform, 'google'); assert.equal(cost, undefined);
  assert.deepEqual(observations.slice(0,-1).map(x => [x.label,x.value,x.details.aiSearchVolume]), [['2025-08',17,null],['2025-10',0,0]]);
  assert.equal(observations.at(-1).details.scope, 'supplier-answer-index'); assert.equal(observations.at(-1).details.returnedRows, 2);
});
test('unsupported locale, malformed dates and unsupported targets fail before contacting the supplier', async t => {
  const calls = transport(t, []);
  for (const input of [{ dateFrom: '2024-01-01' }, { dateFrom: '2026-02-30' }, { dateTo: '2999-12-31' },
    { dateFrom: '2026-05-01', dateTo: '2026-04-30' }, { target: 'https://example.test/article' }, { platform: 'chat_gpt', locationCode: 2276 }])
    await assert.rejects(research('market-history', input));
  await assert.rejects(research('market-sources', { keyword: 'research', platform: 'chat_gpt' }, { ...project, market: 'FR', language: 'fr' }));
  assert.equal(calls.length, 0);
});
test('empty, unreported and contradictory market index results remain distinguishable', async t => {
  let response;
  t.mock.method(globalThis, 'fetch', async () => Response.json({ status_code: 20000, tasks: [response] }));
  for (const [cap, result] of [['market-sources', [{ aggregated_metrics: { sources_domain: [] } }]], ['market-history', [{ items: null, items_count: 0 }]]]) {
    response = { id: 'empty', status_code: 20000, result };
    const saved = await research(cap, { keyword: 'research' });
    assert.deepEqual(saved.observations.map(x => x.kind), ['collection-receipt']); assert.deepEqual(saved.recommendations, []);
    response = { id: 'empty', status_code: 40102, result: null, cost: 0 };
    const noData = await research(cap, { keyword: 'research' });
    assert.equal(noData.observations[0].details.status, 40102); assert.equal(noData.cost.amount, 0);
  }
  const valid = { key: 'source.example', mentions: 1 };
  for (const total of [{}, { sources_domain: [valid, valid] }, { sources_domain: [{ ...valid, mentions: -1 }] },
    { sources_domain: [{ ...valid, key: 'https://not-a-domain.example/page' }] }]) {
    response = { id: 'malformed', status_code: 20000, result: [{ aggregated_metrics: total }] };
    await assert.rejects(research('market-sources', { keyword: 'research' }));
  }
  response = { id: 'wrong-platform', status_code: 20000, data: { platform: 'chat_gpt' }, result: [{aggregated_metrics: {sources_domain: []}}] };
  await assert.rejects(research('market-sources', { keyword: 'research', platform: 'google' }));
});
