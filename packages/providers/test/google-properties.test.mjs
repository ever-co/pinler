import { test } from 'node:test';
import assert from 'node:assert/strict';
import { describeProvider, runProvider } from '../dist/index.js';

const input = { startDate: '2026-01-01', endDate: '2026-01-07' };
const ctx = {
  tenantId: 'fixture',
  domain: 'shop.example.test',
  language: 'en',
  market: 'US',
};

test('a URL-prefix binding respects its scheme, host, port and path', async (t) => {
  const credentials = {
    domain: ctx.domain,
    siteUrl: 'https://shop.example.test:8443/research/',
    accessToken: 'fixture',
  };
  const urls = [
    'https://shop.example.test:8443/research/accepted',
    'http://shop.example.test:8443/research/transport',
    'https://shop.example.test/research/port',
    'https://shop.example.test:8443/other/path',
    'https://sub.shop.example.test:8443/research/child',
    'https://shop.example.test:8443@unrelated.test/research/host',
    'invalid',
  ];
  const fetch = t.mock.method(globalThis, 'fetch', () =>
    Response.json({
      rows: urls.map((url, index) => ({
        keys: ['query ' + index, url],
        clicks: 1,
      })),
    }),
  );
  const report = await runProvider('search-console', 'performance', input, {
    ...ctx,
    credentials,
  });
  assert.deepEqual(
    report.observations.map((o) => o.url),
    [urls[0]],
  );
  await assert.rejects(
    runProvider('search-console', 'performance', input, {
      ...ctx,
      credentials,
      domain: 'sub.' + ctx.domain,
    }),
    /project domain/,
  );
  assert.equal(fetch.mock.callCount(), 1);
  assert.equal(
    describeProvider('search-console', {
      credentials: { ...credentials, domain: 'sub.' + ctx.domain },
    }).configured,
    false,
  );
});

test('GA4 uses its filtered rowCount at exact page and collection boundaries', async (t) => {
  const credentials = {
    domain: ctx.domain,
    propertyId: '42',
    accessToken: 'fixture',
  };
  let total = 500;
  const offsets = [];
  t.mock.method(globalThis, 'fetch', (_url, { body }) => {
    const { offset, limit } = JSON.parse(body);
    offsets.push(Number(offset));
    return Response.json({
      rowCount: total,
      rows: Array.from({ length: Math.min(Number(limit), total - Number(offset)) }, (_, i) => ({
        dimensionValues: [{ value: '/path-' + (Number(offset) + i) }],
        metricValues: [{ value: '1' }, { value: '1' }],
      })),
    });
  });
  for (total of [500, 5000, 5001]) {
    offsets.length = 0;
    const report = await runProvider('google-analytics', 'traffic', input, {
      ...ctx,
      credentials,
    });
    assert.equal(offsets.length, Math.min(total / 500, 10));
    assert.equal(
      report.observations.filter((o) => o.kind === 'analytics-sessions').length,
      Math.min(total, 5000),
    );
    assert.equal(
      report.observations.some((o) => o.kind === 'collection-limit'),
      total > 5000,
    );
  }
});
