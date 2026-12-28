import assert from 'node:assert/strict';
import { test } from 'node:test';
import { eq } from 'drizzle-orm';
import { ResearchDatabase } from '../dist/database.js';
import { runs, schedules } from '../dist/schema.js';
import { once } from 'node:events';
import { spawn } from 'node:child_process';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { fileURLToPath } from 'node:url';
import { setTimeout as pause } from 'node:timers/promises';
import { createApp } from '../dist/app.js';
import { pageAudit } from '../../../packages/providers/dist/audit.js';

const domain = 'audit-fixture.example';
const home = 'https://' + domain;
const coverage = r => r.observations.find(o => o.kind === 'audit-coverage');
async function portFor(server) { server.listen(0, '127.0.0.1'); await once(server, 'listening'); return server.address().port; }
async function waitFor(probe) {
  for (let n = 0; n < 300; n++) {
    const result = await probe();
    if (result) return result;
    await pause(100);
  }
  throw Error('Local audit acceptance timed out.');
}

test('larger individual audits round-trip through the worker, database, REST and MCP', { timeout: 90_000 }, async t => {
  const token = randomBytes(32).toString('hex'), other = randomBytes(32).toString('hex');
  process.env.PINLER_API_KEYS = JSON.stringify({ audit: token, other });
  process.env.PINLER_DATA_DIR = 'memory://';
  process.env.PINLER_METERED_RUN_LIMITS = '{"*":0}';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  if (process.env.PINLER_TEST_DATABASE_URL) process.env.DATABASE_URL = process.env.PINLER_TEST_DATABASE_URL;

  const network = [];
  const section = '<section><h2>Fixture section</h2><p>' + 'Local measurement. '.repeat(330) + '</p></section>';
  const article = '<script type="application/ld+json">' + JSON.stringify({ '@context': 'https://schema.org', '@type': 'Article',
    headline: 'Local page', author: { '@type': 'Person', name: 'Example Author' }, datePublished: '2026-03-01', image: 'https://audit-fixture.example/image.svg' }) + '</script>';
  let peakHeap = 0;
  const site = createServer((req, res) => {
    const path = req.url;
    network.push(path);
    peakHeap = Math.max(peakHeap, process.memoryUsage().heapUsed);
    if (path === '/robots.txt') { res.setHeader('content-type', 'text/plain'); return res.end('User-agent: *\nDisallow: /denied'); }
    if (path === '/map.xml') {
      res.setHeader('content-type', 'application/xml');
      return res.end('<urlset>' + Array.from({ length: 49 }, (_, n) => '<url><loc>' + home + '/maps/' + (n + 1) + '</loc></url>').join('') + '</urlset>');
    }
    if (path.startsWith('/dense/')) {
      res.setHeader('content-type', 'text/html');
      return res.end(path === '/dense/start' ? '<title>Start</title><h1>Start</h1><a href="/dense/end">Next</a>'
        : '<main>' + '<h2>Question?</h2>'.repeat(514) + '</main>');
    }
    const match = /^\/(links|maps)\/(\d+)$/.exec(path);
    if (!match) { res.writeHead(404); return res.end(); }
    const n = Number(match[2]);
    res.setHeader('content-type', 'text/html');
    const link = match[1] === 'links' && n < 58 ? '<a href="/links/' + (n + 1) + '">Next</a>' : '';
    res.end('<html lang="en"><title>Page ' + n + '</title><main><h1>Page ' + n + '</h1>' + section.repeat(12) + article + link + '<h2>Question ' + n + '?</h2></main></html>');
  });
  const sitePort = await portFor(site);
  t.after(() => new Promise(resolve => site.close(resolve)));
  const real = pageAudit.run.bind(pageAudit);
  t.mock.method(pageAudit, 'run', (cap, input, ctx) => real(cap, input, ctx, async url => {
    assert.equal(url.origin, home);
    const response = await fetch('http://127.0.0.1:' + sitePort + url.pathname);
    return { status: response.status, headers: response.headers, body: await response.text() };
  }));

  const app = await createApp(); await app.listen(0, '127.0.0.1'); t.after(() => app.close());
  const base = (await app.getUrl()) + '/v1';
  const reservePort = createServer(), mcpPort = await portFor(reservePort);
  await new Promise(resolve => reservePort.close(resolve));
  const mcp = spawn(process.execPath, [fileURLToPath(new URL('../../mcp/dist/main.js', import.meta.url))],
    { env: { ...process.env, PINLER_API_URL: base, PINLER_MCP_HOST: '127.0.0.1', PINLER_MCP_PORT: String(mcpPort) }, stdio: 'ignore', windowsHide: true });
  t.after(async () => { if (mcp.exitCode === null && !mcp.signalCode) { const done = once(mcp, 'exit'); mcp.kill(); await done; } });
  const mcpBase = 'http://127.0.0.1:' + mcpPort;
  await waitFor(async () => { try { return (await fetch(mcpBase + '/health')).ok; } catch { return false; } });
  const headers = { authorization: 'Bearer ' + token, 'content-type': 'application/json' };
  async function api(path, input, auth = token) {
    const res = await fetch(base + path, { method: input ? 'POST' : 'GET',
      headers: { ...headers, authorization: 'Bearer ' + auth }, body: input ? JSON.stringify(input) : undefined });
    return { status: res.status, body: await res.json() };
  }
  let requestId = 0;
  async function tool(name, args) {
    const response = await fetch(mcpBase + '/mcp', { method: 'POST',
      headers: { ...headers, accept: 'application/json, text/event-stream' },
      body: JSON.stringify({ jsonrpc: '2.0', id: ++requestId, method: 'tools/call', params: { name, arguments: args } }) });
    const { result } = await response.json(); assert(result && !result.isError, 'Tool failed: ' + name);
    return JSON.parse(result.content[0].text);
  }
  const project = (await api('/projects', { name: 'Larger audits', domain })).body;
  const prefix = '/projects/' + project.id;
  const common = { providerId: 'page-audit', capability: 'audit' };
  async function finish(id) {
    return waitFor(async () => { const run = (await api(prefix + '/runs/' + id)).body;
      return ['completed', 'failed'].includes(run.status) && run; });
  }
  const invalid = { ...common, input: { maxPages: 51 } };
  for (const [path, body] of [['/runs', invalid], ['/estimates', invalid], ['/schedules', { ...invalid, intervalMinutes: 15 }]]) {
    assert.equal((await api(prefix + path, body)).status, 400);
  }
  assert.equal((await api(prefix + '/runs')).body.length, 0);
  const one = (await api(prefix + '/runs', { ...common, input: { url: home + '/links/0' } })).body;
  assert.equal(coverage(await finish(one.id)).value, 1);

  const summaries = [];
  for (const mode of ['links', 'sitemaps']) {
    const input = mode === 'links' ? { url: home + '/links/0', maxPages: 50 } :
      { url: home + '/maps/0', maxPages: '50', discovery: mode, sitemapUrl: home + '/map.xml', pageRule: 'structured-page-evidence' };
    const before = network.length;
    const job = { projectId: project.id, ...common, input, requestKey: 'audit-' + mode };
    const accepted = await tool('run_research', job);
    await finish(accepted.id);
    const run = await tool('get_run', { projectId: project.id, runId: accepted.id });
    const receipt = coverage(run);
    assert.equal(run.status, 'completed'); assert.equal(receipt.value, 50);
    assert.equal(new Set(receipt.details.inspectedUrls).size, 50);
    assert.equal(receipt.details.remaining, mode === 'links' ? 1 : 0);
    assert.equal(receipt.details.attempts.length, 50);
    assert.equal(receipt.details.usage.requests, network.length - before);
    assert(run.recommendations.length >= 100);
    if (mode === 'sitemaps') assert(run.observations.some(o => o.details?.rule === 'structured-page-evidence'));
    for (const action of run.recommendations) for (const i of action.evidence) assert(receipt.details.inspectedUrls.includes(run.observations[i]?.url));
    const stored = [];
    for (let offset = 0; ; offset += 100) {
      const page = (await api(prefix + '/actions?limit=100&offset=' + offset)).body;
      stored.push(...page.filter(a => a.runId === run.id));
      if (page.length < 100) break;
    }
    assert.equal(stored.length, run.recommendations.length);
    for (const row of stored) assert.deepEqual(row.evidence, run.recommendations[row.ordinal].evidence);
    const campaign = await tool('get_audit_campaign', { projectId: project.id, anchorRunId: run.id });
    assert.equal(campaign.scope.pageLimit, 50);
    assert.equal(campaign.items[0].coverage, mode === 'links' ? 'partial' : 'recorded-scope');
    assert.equal((await api(prefix + '/runs/' + run.id, undefined, other)).status, 404);
    const count = network.length;
    assert.equal((await tool('run_research', job)).id, accepted.id);
    assert.equal(network.length, count);
    summaries.push({ mode, observations: run.observations.length, actions: stored.length,
      inspected: receipt.value, remaining: receipt.details.remaining, ...receipt.details.usage });
  }
  const dense = (await api(prefix + '/runs', { ...common, input: { url: home + '/dense/start', maxPages: 50 } })).body;
  await finish(dense.id);
  const truncated = await tool('get_run', { projectId: project.id, runId: dense.id });
  assert.equal(truncated.status, 'completed');
  assert.equal(coverage(truncated).value, 1);
  assert(coverage(truncated).details.reasons.some(reason => /individual page finding limit/.test(reason)));
  assert.equal(coverage(truncated).details.attempts.at(-1).outcome, 'collection limit');
  assert(truncated.recommendations.every(action => action.evidence.every(i => truncated.observations[i].url === home + '/dense/start')));
  const blocked = (await api(prefix + '/runs', { ...common, input: { url: home + '/denied', maxPages: 50 } })).body;
  const refused = await finish(blocked.id);
  assert.equal(refused.status, 'failed');
  assert.equal(refused.error, "The site could not be audited. This site's robots.txt does not allow Pinler's crawler (EverPinler) to read this page.");
  assert(!network.includes('/denied'));
  const prior = network.length;
  const snapshot = (await api(prefix + '/runs', { ...common, input: { html: '<title>Saved</title>', maxPages: 50 } })).body;
  assert.equal((await finish(snapshot.id)).status, 'completed'); assert.equal(network.length, prior);
  const scheduled = await api(prefix + '/schedules', { ...common, input: { url: home + '/links/0', maxPages: 50 }, intervalMinutes: 15 });
  assert.equal(scheduled.status, 201); assert.equal(scheduled.body.input.maxPages, 50);
  const db = app.get(ResearchDatabase).db;
  await db.update(schedules).set({ nextRunAt: new Date(Date.now() - 1000) }).where(eq(schedules.id, scheduled.body.id));
  const repeated = await waitFor(async () => {
    const [row] = await db.select({ id: runs.id, status: runs.status }).from(runs).where(eq(runs.scheduleId, scheduled.body.id));
    return row?.status === 'completed' && row;
  });
  const scheduledRun = await tool('get_run', { projectId: project.id, runId: repeated.id });
  assert.equal(coverage(scheduledRun).value, 50);
  const trend = await tool('get_audit_campaign', { projectId: project.id, anchorRunId: repeated.id });
  assert.equal(trend.items[0].comparison.comparablePages, 50);
  t.diagnostic(JSON.stringify({ engine: process.env.DATABASE_URL ? 'PostgreSQL' : 'PGlite', summaries, peakApiTestProcessHeapBytes: peakHeap, freshScheduledComparablePages: 50,
    failedStart: true, storedResourceTruncation: true, snapshotsOffline: true, foreignRunDenied: true, realSupplierRequests: 0 }));
});
