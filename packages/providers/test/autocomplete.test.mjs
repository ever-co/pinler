import assert from 'node:assert/strict';
import { test } from 'node:test';
import { describeProvider, planMetering, runProvider } from '../dist/index.js';

const project = { domain: 'example.org', market: 'IE', language: 'en', credentials: { apiKey: 'fixture' } };
for (const provider of ['searchapi', 'serpapi']) {
  test(provider + ' preserves the ordered autocomplete evidence and localizes one search', async t => {
    let calls = 0, country = 'ie', status = 'Success';
    let suggestions = [{ value: 'bicycle repair', relevance: 850, type: 'QUERY' }, { value: '' },
      { value: 'bicycle rental', type: 46 }];
    const seed = 'bicycle';
    t.mock.method(globalThis, 'fetch', async (target, init) => {
      calls++;
      const url = new URL(target), params = url.searchParams;
      assert.equal(params.get('engine'), 'google_autocomplete');
      assert.equal(params.get('q'), seed);
      assert.equal(params.get('hl'), 'en');
      assert.equal(params.get('gl'), country);
      assert.equal(params.get('client'), 'chrome');
      assert.equal(params.has('location'), false);
      assert.equal(params.has('device'), false);
      if (provider === 'searchapi') {
        assert.equal(url.host, 'www.searchapi.io');
        assert.equal(params.has('api_key'), false);
        assert.equal(new Headers(init.headers).get('authorization'), 'Bearer fixture');
      } else {
        assert.equal(url.host, 'serpapi.com');
        assert.equal(params.get('api_key'), 'fixture');
      }
      return Response.json({search_metadata: {status, id: 'fixture-receipt', created_at:
        provider === 'serpapi' ? '2026-09-02 12:13:14 UTC' : '2026-09-02T12:13:14Z'}, suggestions});
    });
    const collect = (input = {}, context = project) => runProvider(provider, 'keywords', { keyword: seed, ...input }, context);
    assert.equal(describeProvider(provider, project).operations.keywords.metering, 'per-call');
    assert.deepEqual(planMetering(provider, 'keywords', { keyword: seed }), { plannedCalls: 1, units: 1, meteredRuns: 1 });
    assert.equal(calls, 0);
    const { observations, cost } = await collect();
    assert.equal(cost, undefined);
    assert.deepEqual(observations.map(o => [o.kind, o.label, o.value]), [
      ['keyword-discovery', seed, 2], ['keyword-suggestion', 'bicycle repair', null], ['keyword-suggestion', 'bicycle rental', null]]);
    const header = observations[0].details;
    assert.equal(header.coverage, 'partial');
    assert.deepEqual([header.returned, header.searchSubmissions, header.archiveReads], [3,1,0]);
    assert.deepEqual([header.country, header.language, header.observedAt, header.supplierSearchId], ['IE','en','2026-09-02T12:13:14Z','fixture-receipt']);
    assert.equal(observations[1].details.supplierRelevance, 850);
    assert.equal(observations[2].details.supplierRelevance, null);
    assert.equal(observations[2].details.suggestionType, 46);
    assert.equal(observations[2].details.resultOrder, 3);
    for (const [payload, count, coverage] of [[[],0,'supplied'],[undefined,null,'unknown'],[{},null,'unknown'],[[{}],0,'partial']]) {
      suggestions = payload;
      const page = (await collect()).observations[0];
      assert.equal(page.value, count);
      assert.equal(page.details.coverage, coverage);
    }
    country = 'es';
    const selected = await collect({country:'es'}, {...project, market:'Madrid'});
    assert.equal(selected.observations[0].details.country, 'ES');
    const previous = calls;
    await assert.rejects(collect({keyword:'x'.repeat(101)}));
    await assert.rejects(collect({}, {...project, market:'Madrid'}), /two-letter country/);
    assert.equal(calls, previous);
    status = 'Error';
    await assert.rejects(collect({country:'es'}));
  });
}
