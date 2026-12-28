import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { createServer } from 'node:http';
import { test } from 'node:test';
import { eq } from 'drizzle-orm';
import { createApp } from '../dist/app.js';
import { ResearchDatabase } from '../dist/database.js';
import { submissions } from '../dist/schema.js';
import { SubmissionTracker } from '../dist/submission-tracker.js';

const serverName = 'io.github.example-org/pg-bridge';
const listingUrl = 'https://registry.modelcontextprotocol.io/v0.1/servers/io.github.example-org%2Fpg-bridge/versions/latest';

// The registry and GitHub in one read-only stand-in: the registry knows the servers in `listings`, GitHub knows nothing.
function standIn() {
  const listings = new Map();
  const calls = [];
  const server = createServer((request, response) => {
    const url = new URL(request.url, 'http://stand-in');
    calls.push(request.method + ' ' + url.pathname);
    const send = (status, body) => {
      response.writeHead(status, { 'content-type': 'application/json' });
      response.end(JSON.stringify(body));
    };
    if (request.method !== 'GET') return send(405, { message: 'Read only' });
    const match = /^\/v0\.1\/servers\/([^/]+)\/versions\/latest$/.exec(url.pathname);
    const status = match ? listings.get(decodeURIComponent(match[1])) : undefined;
    if (!status) return send(404, { message: 'Not Found' });
    return send(200, { server: { name: decodeURIComponent(match[1]), version: '1.0.0' },
      _meta: { 'io.modelcontextprotocol.registry/official': { status, isLatest: true } } });
  });
  return { server, listings, calls };
}

test('an MCP server is prepared for the official registry, published by the agent and followed while listed', { timeout: 120000 }, async t => {
  const key = randomBytes(32).toString('base64url');
  const fixture = standIn();
  await new Promise(resolve => fixture.server.listen(0, '127.0.0.1', resolve));
  t.after(() => fixture.server.close());
  const standInUrl = 'http://127.0.0.1:' + fixture.server.address().port;
  process.env.PINLER_GITHUB_API_URL = standInUrl;
  process.env.PINLER_MCP_REGISTRY_URL = standInUrl;
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha: key });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    delete process.env.PINLER_GITHUB_API_URL;
    delete process.env.PINLER_MCP_REGISTRY_URL;
  });
  await app.listen(0, '127.0.0.1');
  const origin = await app.getUrl();
  async function request(method, path, body) {
    const response = await fetch(origin + '/v1' + path, { method,
      headers: { authorization: 'Bearer ' + key, 'content-type': 'application/json' },
      body: body === undefined ? undefined : JSON.stringify(body) });
    return { status: response.status, body: await response.json() };
  }

  const project = (await request('POST', '/projects', { name: 'Pg Bridge', domain: 'pg-bridge.example.com' })).body;
  const path = '/projects/' + project.id;
  await request('PUT', path + '/profile', { name: 'Pg Bridge', kind: 'mcp-server', summary: 'Query PostgreSQL databases from any MCP client.',
    description: 'A server that exposes read-only PostgreSQL queries.', repositoryUrl: 'https://github.com/example-org/pg-bridge',
    websiteUrl: 'https://pg-bridge.example.com', license: 'MIT', pricing: 'open-source', openSource: true, categories: ['databases'] });

  const recommendations = (await request('GET', path + '/destination-recommendations')).body;
  const registry = recommendations.find(item => item.destination.id === 'registry:modelcontextprotocol');
  assert.ok(registry.reasons.includes('Pinler prepares the entry and your agent publishes it with your own GitHub login.'));

  fixture.listings.set(serverName, 'active');
  const duplicate = (await request('POST', path + '/submissions', { destinationId: 'registry:modelcontextprotocol' })).body;
  assert.deepEqual(duplicate.problems.map(problem => problem.code), ['duplicate']);
  assert.match(duplicate.problems[0].message, /already lists io\.github\.example-org\/pg-bridge/);
  const entry = path + '/submissions/' + duplicate.id;

  fixture.listings.set(serverName, 'deleted');
  const draft = (await request('POST', entry + '/refresh', {})).body;
  assert.deepEqual(draft.problems, []);
  assert.deepEqual(draft.change.registry, { api: 'mcp-registry', name: serverName });
  assert.deepEqual(JSON.parse(draft.change.content), {
    $schema: 'https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json', name: serverName,
    description: 'Query PostgreSQL databases from any MCP client.',
    repository: { url: 'https://github.com/example-org/pg-bridge', source: 'github' }, websiteUrl: 'https://pg-bridge.example.com' });

  assert.equal((await request('POST', entry + '/approve', { contentHash: draft.contentHash })).body.state, 'approved');
  const handoff = (await request('GET', entry + '/handoff')).body;
  assert.equal(handoff.manualLink, null);
  assert.equal(handoff.steps.at(-1), 'Call record_submission_result with ' + listingUrl + '.');
  fixture.listings.set(serverName, 'active');
  const published = (await request('POST', entry + '/refresh', {})).body;
  assert.deepEqual([published.state, published.problems], ['approved', []], 'the person\'s own publish is not a duplicate');
  fixture.listings.set(serverName, 'deleted');
  const other = listingUrl.replace('pg-bridge', 'other-server');
  assert.equal((await request('POST', entry + '/result', { url: other, route: 'agent' })).status, 400);
  const sent = (await request('POST', entry + '/result', { url: listingUrl, route: 'agent' })).body;
  assert.deepEqual([sent.state, sent.receipt], ['sent', { kind: 'listing', url: listingUrl }]);

  const early = (await request('POST', entry + '/check', {})).body;
  assert.deepEqual([early.state, early.error], ['sent', 'The registry does not list ' + serverName + ' yet.']);
  fixture.listings.set(serverName, 'active');
  const listed = (await request('POST', entry + '/check', {})).body;
  assert.deepEqual([listed.state, listed.error], ['listed', null]);
  assert.equal((await request('POST', entry + '/check', {})).body.state, 'listed');

  fixture.listings.delete(serverName);
  await app.get(ResearchDatabase).db.update(submissions).set({ lastCheckedAt: null }).where(eq(submissions.id, listed.id));
  await app.get(SubmissionTracker).wake();
  const removed = (await request('GET', entry)).body;
  assert.equal(removed.state, 'removed');
  assert.deepEqual(removed.events.find(event => event.kind === 'checked').detail,
    { from: 'listed', reason: 'missing', url: listingUrl });
  assert.equal((await request('POST', entry + '/check', {})).status, 409);
  assert.ok(fixture.calls.every(call => call.startsWith('GET ')), 'Pinler only reads the registry');
});
