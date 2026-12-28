import test from 'node:test';
import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { runs } from '../dist/schema.js';
import { auditRecord, comparePage } from '../dist/audit-history.js';
import { runProvider } from '@ever-pinler/providers';

test('a different field position or an uninterpreted value cannot clear a structured page finding', async () => {
  const domain = 'publisher.example', url = 'https://' + domain + '/';
  async function record(items) {
    const result = await runProvider('page-audit', 'audit', {
      html: '<h1>Guide</h1><script type="application/ld+json">' +
        JSON.stringify({ '@context': 'https://schema.org', '@graph': items }) + '</script>',
      pageRule: 'structured-page-evidence',
    }, { domain, language: 'en', market: 'US' });
    return auditRecord({ ...result, id: 'sample', series: 'sample', status: 'completed',
      snapshot: true, start: url, createdAt: new Date() }, domain).pages.get(url);
  }
  const first = { '@type': 'Article', headline: 'First', datePublished: '2026-10-01' };
  const second = { '@type': 'Article', headline: 'Second' };
  const before = await record([first, second]);
  for (const [items, state] of [
    [[first], 'unknown'],
    [[first, { ...first, headline: 'Another article at the same position' }], 'unknown'],
    [[first, { ...second, datePublished: { '@value': '2026-10-02' } }], 'unknown'],
    [[first, { ...second, datePublished: '2026-10-02' }], 'no-longer-reported'],
  ]) {
    const comparison = comparePage(url, before, await record(items));
    assert.equal(comparison.findings.find((f) => f.title === 'Review Article datePublished').state, state);
  }
});

test('compares archived scoped audits without treating missed pages or absent checks as fixes', async (t) => {
  const alpha = randomBytes(32).toString('hex'),
    beta = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha, beta });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(() => app.close());
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(path, token = alpha, body) {
    const response = await fetch(origin + '/v1/projects' + path, {
      method: body ? 'POST' : 'GET',
      headers: { authorization: 'Bearer ' + token, 'content-type': 'application/json' },
      body: body && JSON.stringify(body)
    });
    return { status: response.status, body: await response.json() };
  }
  const project = (await request('', alpha, { name: 'Archive', domain: 'example.org' })).body;
  const foreign = (await request('', beta, { name: 'Other archive', domain: 'example.org' })).body;
  const home = 'https://example.org/',
    skipped = home + 'guide';
  const obs = (label, value, url = home) => ({ kind: 'audit', label, value, url, details: { method: 'http' } });
  const finding = (title, evidence) => ({ title, reason: 'Recorded page check.', evidence });
  const cover = (urls, extra) => ({
    kind: 'audit-coverage',
    label: 'Discovered pages inspected',
    value: urls.length,
    details: {
      inspectedUrls: urls,
      attempts: [],
      reasons: extra ? ['Page limit reached.'] : [],
      remaining: extra ? 1 : 0
    }
  });
  const sitemap = {
    kind: 'sitemap-coverage',
    label: 'Sitemap discovery coverage',
    value: 'complete',
    details: { discoveredPages: [{ url: home }, { url: skipped }], reasons: [] }
  };
  const db = app.get(ResearchDatabase).db;
  async function save(date, observations, recommendations, changes = {}) {
    const [row] = await db
      .insert(runs)
      .values({
        projectId: project.id,
        providerId: 'page-audit',
        capability: 'audit',
        input: { url: home, discovery: 'sitemaps', maxPages: 2 },
        series: 'same',
        createdAt: new Date(date),
        status: 'completed',
        observations,
        recommendations,
        ...changes
      })
      .returning({ id: runs.id });
    return row.id;
  }
  const before = await save(
    '2025-02-01T23:59:59Z',
    [
      obs('Page title', null),
      obs('Meta description', null, skipped),
      obs('Page title', 'Guide', skipped),
      obs('Conditional rule check', 'finding'),
      cover([home, skipped], false),
      sitemap
    ],
    [finding('Review title', [0]), finding('Review guide', [1]), finding('Review conditional rule', [3]), finding('Review related pages', [0,2])]
  );
  const after = await save(
    '2025-02-02T00:00:00Z',
    [obs('Page title', 'Handbook'), obs('Primary headings', 0), cover([home], true), sitemap],
    [finding('Review headings', [1])]
  );
  const failed = await save('2025-02-03', [], [], { status: 'failed' });
  const different = await save('2025-02-04', [], [], { series: 'different' });
  const other = await save('2025-02-04', [], [], { projectId: foreign.id });
  const root = '/' + project.id + '/audit-history';
  const date = await request(root + '?from=2025-02-02&to=2025-02-02');
  assert.equal(date.status, 200);
  assert.deepEqual(
    date.body.items.map((r) => r.id),
    [after]
  );
  assert.equal(date.body.items[0].coverage, 'partial');
  assert.equal(date.body.items[0].remaining, 1);
  assert.equal(date.body.items[0].inspected, 1);
  const history = (await request(root + '?limit=2')).body;
  assert.equal(history.hasMore, true);
  assert.deepEqual(
    history.items.map((r) => r.id),
    [different, failed]
  );
  assert.equal(history.items[1].findings, null);
  const base = root + '/' + before + '/compare/';
  const first = (await request(base + after + '?limit=1')).body;
  assert.equal(first.totalPages, 2);
  assert.equal(first.baseline.coverage, 'recorded-scope');
  const findings = Object.fromEntries(first.pages[0].findings.map((f) => [f.title, f]));
  assert.equal(findings['Review title'].state, 'no-longer-reported');
  assert.equal(findings['Review related pages'].state, 'unknown');
  assert.match(findings['Review related pages'].reason, /beyond this page/);
  assert.deepEqual(findings['Review title'].currentEvidence, [0]);
  assert.equal(findings['Review headings'].state, 'unknown');
  assert.equal(findings['Review conditional rule'].state, 'unknown');
  const missed = (await request(base + after + '?limit=1&offset=1')).body.pages[0];
  assert.equal(missed.url, skipped);
  assert.equal(missed.current, 'discovered');
  assert.equal(missed.findings[0].state, 'unknown');
  assert.match(missed.findings[0].reason, /Current HTML coverage/);
  assert.match(findings['Review conditional rule'].reason, /matching check/);
  for (const [path, code] of [
    [base + other, 404],
    [base + different, 409],
    [base + failed, 409],
    [base + before, 409],
    [root + '?from=2025-02-30', 400],
    [root + '?from=2025-05-02&to=2025-05-01', 400],
    [root + '?limit=51', 400]
  ]) {
    assert.equal((await request(path)).status, code, path);
  }
  assert.equal((await request(root, beta)).status, 404);
  assert.equal((await request(base + after, beta)).status, 404);
});
