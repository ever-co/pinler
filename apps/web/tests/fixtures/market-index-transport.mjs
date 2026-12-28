import assert from 'node:assert/strict';

const fetchOther = globalThis.fetch;
const market = '/v3/ai_optimization/llm_mentions/';
globalThis.fetch = async (input, init) => {
  const url = new URL(input instanceof Request ? input.url : input);
  if (url.hostname !== 'api.dataforseo.com') return fetchOther(input, init);
  const req = new Request(input, init);
  assert.equal(req.method, 'POST');
  const [query] = await req.json();
  assert.equal(query.location_name, 'United States');
  assert.equal(query.language_code, 'en');
  let result;
  if (url.pathname === market + 'target_metrics/live') {
    assert.equal(query.platform, 'google');
    assert.equal(query.internal_list_limit, 10);
    assert.equal(query.target[0].keyword, 'inventory forecasting');
    assert.deepEqual(query.target[0].search_scope, ['question']);
    result = {
      items: null,
      items_count: 0,
      aggregated_metrics: {
        sources_domain: [
          { key: 'library.example.test', mentions: 18, ai_search_volume: 2100 },
          { key: 'archive.example.test', mentions: 0, ai_search_volume: null }
        ],
        search_results_domain: [{ key: 'search-only.example.test', mentions: 55, ai_search_volume: 300 }]
      }
    };
  } else {
    assert.equal(url.pathname, market + 'historical/live', 'Unexpected test supplier request');
    assert.equal(query.platform, 'chat_gpt');
    assert.equal(query.target[0].domain, 'library.example.test');
    assert.equal(query.target[0].include_subdomains, true);
    assert.deepEqual(query.target[0].search_scope, ['sources']);
    assert.equal(query.date_from, '2025-09-01');
    assert.equal(query.date_to, '2025-11-30');
    result = {
      items_count: 2,
      items: [
        { year: 2025, month: 11, metrics: { mentions: 4, ai_search_volume: null } },
        { year: 2025, month: 9, metrics: { mentions: 0, ai_search_volume: 0 } }
      ]
    };
  }
  return Response.json({
    status_code: 20000,
    tasks: [{ status_code: 20000, cost: 0, id: 'recorded-market-index', data: query, result: [result] }]
  });
};
