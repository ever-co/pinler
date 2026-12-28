import { test } from 'node:test';
import assert from 'node:assert/strict';
import { runProvider, listProviders } from '../dist/index.js';
const project = { domain: 'example.org', market: 'US', language: 'en', tenantId: 'sample' };
const prompt = 'Which source explains measurement?',
  answer = 'Example is a source.',
  url = 'https://example.org/source';
const citation = { url, title: 'Source' };
function json(payload) {
  return Response.json(payload);
}
test('all ten answer collection routes preserve source and method using recorded protocol shapes', async (t) => {
  const base = globalThis.fetch;
  t.after(() => {
    globalThis.fetch = base;
  });
  for (const name of [
    'DATAFORSEO_LOGIN',
    'DATAFORSEO_PASSWORD',
    'SERPAPI_KEY',
    'BRAVE_API_KEY',
    'EXA_API_KEY',
    'YOU_API_KEY',
    'XAI_API_KEY',
    'XAI_MODEL',
  ]) {
    const old = process.env[name];
    process.env[name] = 'test-fixture';
    t.after(() => {
      if (old === undefined) delete process.env[name];
      else process.env[name] = old;
    });
  }
  const scenarios = [
    ...['chat_gpt', 'claude', 'gemini', 'perplexity'].map((engine) => [
      'dataforseo',
      { engine, model: 'test-model' },
      'api.dataforseo.com',
      () =>
        json({
          status_code: 20000,
          tasks: [
            {
              id: 'sample',
              status_code: 20000,
              cost: 0.02,
              result: [
                {
                  model_name: 'test-model',
                  items: [{ sections: [{ text: answer, annotations: [citation] }] }],
                },
              ],
            },
          ],
        }),
    ]),
    [
      'serpapi',
      { engine: 'google_ai_mode' },
      'serpapi.com',
      () => json({ text_blocks: [{ snippet: answer }], references: [{ link: url }] }),
    ],
    [
      'serpapi',
      { engine: 'google_ai_overview' },
      'serpapi.com',
      () => json({ ai_overview: { text_blocks: [{ snippet: answer }], references: [{ link: url }] } }),
    ],
    ['exa-answer', {}, 'api.exa.ai', () => json({ answer, citations: [citation] })],
    ['you-research', {}, 'api.you.com', () => json({ output: { content: answer, sources: [citation] } })],
    [
      'grok-search',
      {},
      'api.x.ai',
      () =>
        json({
          model: 'test-model',
          output: [
            {
              type: 'message',
              content: [
                { type: 'output_text', text: answer, annotations: [{ type: 'url_citation', ...citation }] },
              ],
            },
          ],
        }),
    ],
    [
      'brave-answers',
      {},
      'api.search.brave.com',
      () =>
        new Response(
          'data: ' +
            JSON.stringify({
              choices: [
                {
                  delta: { content: answer + '<citation>' + JSON.stringify(citation) + '</citation>' },
                  finish_reason: 'stop',
                },
              ],
            }) +
            '\n\ndata: [DONE]\n\n',
        ),
    ],
  ];
  for (const [provider, opts, host, response] of scenarios) {
    globalThis.fetch = async (url) => {
      assert.equal(new URL(url).hostname, host);
      return response();
    };
    const r = await runProvider(provider, 'answers', { prompt, brand: 'Example', ...opts }, project);
    assert.equal(r.observations.filter((o) => o.kind === 'answer').length, 1, provider);
    assert.equal(r.observations.find((o) => o.kind === 'cited-pages').value, 1, provider);
    assert.equal(r.observations.find((o) => o.kind === 'citation').url, url, provider);
    const context = r.observations.find((o) => o.kind === 'answer').details;
    if (['dataforseo', 'exa-answer', 'you-research', 'grok-search'].includes(provider)) {
      assert.deepEqual([context.market, context.language, context.requestedCountry], [null, null, null]);
      assert.deepEqual([context.projectMarket, context.projectLanguage], ['US', 'en']);
    } else {
      assert.deepEqual([context.market, context.language], ['US', 'en']);
    }
  }
});
test('private Google properties stay scoped to the configured tenant and site', async (t) => {
  const old = process.env.PINLER_GOOGLE_CONNECTIONS;
  t.after(() => {
    if (old === undefined) delete process.env.PINLER_GOOGLE_CONNECTIONS;
    else process.env.PINLER_GOOGLE_CONNECTIONS = old;
  });
  process.env.PINLER_GOOGLE_CONNECTIONS = JSON.stringify({
    sample: {
      domain: 'example.org',
      propertyId: '123',
      siteUrl: 'sc-domain:example.org',
      accessToken: 'fixture-token',
    },
  });
  assert.equal(
    listProviders({ tenantId: 'another' }).find((p) => p.id === 'google-analytics').configured,
    false,
  );
  const input = { startDate: '2026-01-01', endDate: '2026-01-02' };
  await assert.rejects(
    runProvider('google-analytics', 'traffic', input, { ...project, domain: 'other.test' }),
    /property/,
  );
  t.mock.method(globalThis, 'fetch', async (url, init) => {
    assert.equal(init.headers.authorization, 'Bearer fixture-token');
    return String(url).includes('analyticsdata')
      ? json({
          rows: [{ dimensionValues: [{ value: '/docs' }], metricValues: [{ value: '7' }, { value: '4' }] }],
        })
      : json({ rows: [{ keys: ['research', 'https://example.org/docs'], clicks: 2, impressions: 15, ctr: 0.13, position: 3 }] });
  });
  assert.equal((await runProvider('google-analytics', 'traffic', input, project)).observations[0].value, 7);
  assert.equal((await runProvider('search-console', 'performance', input, project)).observations[0].value, 2);
});
