import assert from 'node:assert/strict';
import { test } from 'node:test';
import { setTimeout as delay } from 'node:timers/promises';
import { pageAudit } from '../dist/audit.js';
import { auditLimits } from '../dist/audit-budget.js';
import { planMetering } from '../dist/index.js';

const context = { domain: 'audit.example', market: 'GB', language: 'en' };
const body = (text, type = 'text/html') => ({ status: 200, body: text, headers: new Headers({ 'content-type': type }) });
const home = '<title>Home</title><h1>Local site</h1><a href="/next">Next</a>';
const coverage = run => run.observations.find(o => o.kind === 'audit-coverage');
async function capped(limits, fetchNext) {
  return pageAudit.run('audit', { maxPages: 50 }, context, async (url, domain, options) => {
    if (url.pathname === '/robots.txt') return body('', 'text/plain');
    if (url.pathname === '/') return body(home);
    return fetchNext(url, domain, options);
  }, { ...auditLimits, ...limits });
}
test('the numeric audit field accepts recorded integer strings and rejects invalid limits locally', () => {
  const field = pageAudit.operations.audit.fields.find(f => f.name === 'maxPages');
  assert.deepEqual([field.min, field.max], [1, 50]);
  for (const value of [undefined, 1, '20', ' 50 ', 50]) assert.equal(planMetering('page-audit', 'audit', { maxPages: value }).units, 0);
  for (const value of [0, 51, -1, 3.5, '51', {}, true, '', null]) {
    assert.throws(() => planMetering('page-audit', 'audit', { maxPages: value }), /1 to 50/);
  }
});
test('whole-page evidence survives transfer, request, duration, action and data limits', async () => {
  const next = '<title>Second</title><h1>Second</h1>';
  for (const [limits, response, reason] of [
    [{ transferBytes: Buffer.byteLength(home) + 1 }, async (_u, _d, options) => { options.onBytes(10); return body(next); }, /transfer/],
    [{ transferBytes: Buffer.byteLength(home) }, async () => { throw Error('Unexpected transport'); }, /transfer/],
    [{ requests: 2 }, async () => { throw Error('Unexpected transport'); }, /HTTP request/],
    [{ durationMs: 600 }, async () => { await delay(1100); return body(next); }, /duration/],
    [{ recommendations: 1 }, async () => body(next), /stored page evidence/],
    [{ evidenceBytes: 2500 }, async () => body('<title>' + 'a'.repeat(4000) + '</title>'), /stored page evidence/],
    [{}, async () => body('<main>' + '<h2>Question?</h2>'.repeat(514) + '</main>'), /individual page finding/],
  ]) {
    const r = await capped(limits, response);
    const c = coverage(r);
    assert.deepEqual(c.details.inspectedUrls, ['https://audit.example/']);
    assert.equal(c.details.attempts.at(-1).outcome, 'collection limit');
    assert(c.details.reasons.some(item => reason.test(item)));
    assert(r.observations.filter(o => o.kind !== 'audit-coverage').every(o => o.url === 'https://audit.example/'));
    for (const a of r.recommendations) assert(a.evidence.every(i => r.observations[i]?.url === 'https://audit.example/'));
  }
});
