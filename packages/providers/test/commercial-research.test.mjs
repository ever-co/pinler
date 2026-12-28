import assert from 'node:assert/strict';
import test from 'node:test';
import { runProvider } from '../dist/index.js';

const context = {
  domain: 'www.journal.example',
  market: 'FR',
  language: 'fr',
  credentials: { login: 'fixture', password: 'local-only' },
};
const task = (result, extra) => ({ id: 'local-task', status_code: 20000, result, ...extra });
const envelope = (...tasks) => ({ status_code: 20000, tasks });
const collect = () => runProvider('dataforseo', 'keywords', { keyword: 'scaffold shade' }, context);

test('empty pages retain the supplied market, requested market and task cost independently', async (t) => {
  let reply;
  t.mock.method(globalThis, 'fetch', async (_url, init) => {
    assert.deepEqual(JSON.parse(init.body)[0], {
      keywords: ['scaffold shade'],
      location_name: 'France',
      language_code: 'fr',
      limit: 50,
    });
    return Response.json(reply);
  });
  for (const [result, extra, total] of [
    [
      [{ items: [], items_count: 0, total_count: 0, location_code: 2250, language_code: 'fr' }],
      { cost: 0 },
      0,
    ],
    [[{ items: null, items_count: 0 }], {}, null],
    [null, { status_code: 40102 }, 0],
  ]) {
    reply = envelope(task(result, extra));
    const { observations, cost, recommendations } = await collect();
    assert.equal(observations.length, 1);
    const receipt = observations[0].details;
    assert.equal(receipt.taskId, 'local-task');
    assert.equal(receipt.returnedRows, 0);
    assert.equal(receipt.totalMatchingRows, total);
    assert.equal(receipt.request.language_code, 'fr');
    assert.equal(receipt.language, result?.[0].language_code ?? null);
    assert.deepEqual(cost, extra.cost === 0 ? { amount: 0, currency: 'USD' } : undefined);
    assert.deepEqual(recommendations, []);
  }
});

test('a backlinks summary keeps its four counts first, then reads the domain rank with its scale', async (t) => {
  let reply;
  t.mock.method(globalThis, 'fetch', async () => Response.json(reply));
  const summary = { target: 'journal.example', backlinks: 16, referring_domains: 3, referring_main_domains: 2, broken_backlinks: 0 };
  for (const [rank, value] of [[412, 412], [undefined, null], [1001, null], ['412', null]]) {
    reply = envelope(task([{ ...summary, rank }]));
    const { observations } = await runProvider('dataforseo', 'backlinks', {}, context);
    assert.deepEqual(
      observations.map((o) => o.details.metric ?? o.kind),
      ['backlinks', 'referring_domains', 'referring_main_domains', 'broken_backlinks', 'rank', 'collection-receipt'],
    );
    const score = observations[4];
    assert.equal(score.kind, 'link-metric');
    assert.equal(score.label, 'domain rank');
    assert.equal(score.value, value);
    assert.deepEqual(score.details, {
      taskId: 'local-task',
      scope: 'backlink-index',
      target: 'journal.example',
      metric: 'rank',
      unit: 'score',
      scale: [0, 1000],
    });
  }
});

test('structural failures, quota errors and contradictory intersections cannot generate false gap evidence', async (t) => {
  let reply;
  t.mock.method(globalThis, 'fetch', async () => Response.json(reply));
  const row = { keyword_data: { keyword: 'original test' }, first_domain_serp_element: { type: 'organic' } };
  for (const response of [
    envelope(),
    envelope(task([]), task([])),
    envelope(task(null)),
    envelope(task([])),
    envelope(task([{}])),
    envelope(task([{ items: [], language_code: 'de' }])),
    envelope(task([{ items: [], items_count: -1 }])),
    envelope(task([{ items: null }])),
    envelope(task([{ items: [null] }])),
    envelope(task([{ items: [{ keyword: 'test' }], items_count: 5 }])),
    envelope(task([{ items: [{ keyword_info: { search_volume: 0 } }] }])),
    envelope(task(null, { status_code: 40200 })),
    { ...envelope(task(null, { status_code: 40102 })), status_code: 50000 },
  ]) {
    reply = response;
    await assert.rejects(collect());
  }
  for (const item of [
    { ...row, first_domain_serp_element: { type: 'paid' } },
    { ...row, second_domain_serp_element: { type: 'organic' } },
  ]) {
    reply = envelope(task([{ items: [item] }]));
    await assert.rejects(
      runProvider('dataforseo', 'keyword-gap', { competitor: 'supplier.example' }, context),
    );
  }
});

test('equivalent canonical gap targets are rejected before contacting the supplier', async (t) => {
  const fetch = t.mock.method(globalThis, 'fetch', () => {
    throw new Error('unexpected supplier request');
  });
  for (const capability of ['keyword-gap', 'link-gap']) {
    await assert.rejects(
      runProvider('dataforseo', capability, { competitor: 'JOURNAL.EXAMPLE' }, context),
      /different competing domain/,
    );
  }
  assert.equal(fetch.mock.callCount(), 0);
});
