import assert from 'node:assert/strict';
import { test } from 'node:test';
import { auditServedPages, servedResponse } from '../dist/index.js';

test('an audit of served pages reads only what the caller serves and keeps its findings', async () => {
  const requested = [];
  const run = await auditServedPages({ maxPages: 5 }, { domain: 'served.example', market: 'US', language: 'en' }, async url => {
    requested.push(url.href);
    if (url.pathname === '/robots.txt') return servedResponse(200, 'User-agent: *\nAllow: /', 'text/plain');
    if (url.pathname === '/') return servedResponse(200, '<html lang="en"><title>Served</title><main><a href="/guide">Guide</a></main></html>', 'text/html');
    return servedResponse(404, '', 'text/html');
  });
  assert.ok(requested.every(href => href.startsWith('https://served.example/')));
  assert.ok(run.observations.some(item => item.kind === 'audit-coverage'));
  assert.ok(run.recommendations.length > 0);
});
