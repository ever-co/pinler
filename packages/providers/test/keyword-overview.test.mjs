import assert from 'node:assert/strict';
import { test } from 'node:test';
import { keywordDataConfigured, keywordOverview } from '../dist/index.js';

test('reads difficulty, volume and competition for up to ten keywords with the operator account', async (t) => {
  const base = globalThis.fetch;
  const saved = { login: process.env.DATAFORSEO_LOGIN, password: process.env.DATAFORSEO_PASSWORD };
  t.after(() => {
    globalThis.fetch = base;
    process.env.DATAFORSEO_LOGIN = saved.login ?? '';
    process.env.DATAFORSEO_PASSWORD = saved.password ?? '';
  });
  process.env.DATAFORSEO_LOGIN = '';
  process.env.DATAFORSEO_PASSWORD = '';
  assert.equal(keywordDataConfigured(), false);
  process.env.DATAFORSEO_LOGIN = 'operator';
  process.env.DATAFORSEO_PASSWORD = 'secret';
  assert.equal(keywordDataConfigured(), true);
  const sent = [];
  globalThis.fetch = async (url, init) => {
    sent.push({ url: String(url), init });
    return new Response(JSON.stringify({
      status_code: 20000,
      tasks: [{
        status_code: 20000, cost: 0.0102,
        result: [{ items: [
          { keyword: 'time tracking app', keyword_info: { search_volume: 6600, competition: 0.41, competition_level: 'MEDIUM', cpc: 7.2 },
            keyword_properties: { keyword_difficulty: 63 } },
        ] }],
      }],
    }), { headers: { 'content-type': 'application/json' } });
  };
  const result = await keywordOverview([' Time tracking app ', 'unknown phrase'], { market: 'US', language: 'en' });
  assert.equal(sent[0].url, 'https://api.dataforseo.com/v3/dataforseo_labs/google/keyword_overview/live');
  assert.equal(sent[0].init.headers.authorization, 'Basic ' + Buffer.from('operator:secret').toString('base64'));
  assert.deepEqual(JSON.parse(sent[0].init.body), [{ keywords: ['Time tracking app', 'unknown phrase'], location_name: 'United States', language_code: 'en' }]);
  assert.deepEqual(result.keywords, [
    { keyword: 'Time tracking app', difficulty: 63, searchVolume: 6600, competition: 0.41, competitionLevel: 'MEDIUM', cpc: 7.2 },
    { keyword: 'unknown phrase', difficulty: null, searchVolume: null, competition: null, competitionLevel: null, cpc: null },
  ]);
  assert.equal(result.cost, 0.0102);
  await assert.rejects(keywordOverview(Array.from({ length: 11 }, (_, index) => 'k' + index), { market: 'US', language: 'en' }));
  assert.equal(sent.length, 1);
});
