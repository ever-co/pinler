import assert from 'node:assert/strict';
import { randomBytes } from 'node:crypto';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { createApp } from '../dist/app.js';

const searchUrl = 'https://directory.example.com/search?q=Pg%20Bridge';

const directory = {
  schemaVersion: 1, revision: 1, id: 'directory:search-example', kind: 'directory', name: 'Search Example',
  url: 'https://directory.example.com', description: 'A directory of MCP servers with a submission form.',
  topics: ['mcp'], accepts: ['mcp-server'], method: 'web-form', automation: 'prepared',
  form: { url: 'https://directory.example.com/submit' }, search: { url: 'https://directory.example.com/search?q={{name|url}}', match: 'href="/tools/{{fullName}}"' },
  eligibility: [], requires: [],
  policy: { generatedText: 'allowed', rulesUrl: 'https://directory.example.com/submit', checklist: ['Fill in the form.'] },
  cost: 'free', verifiedAt: '2026-12-07', staleAfterDays: 60,
};

// The directory's search as a read-only stand-in. It repeats the query, as results pages do, and `results` is what it finds.
function site() {
  const calls = [];
  let status = 200;
  let results = '';
  const server = createServer((request, response) => {
    calls.push(request.method + ' ' + request.url);
    const query = new URL(request.url, 'http://stand-in').searchParams.get('q');
    response.writeHead(status, { 'content-type': 'text/html' });
    response.end('<h1>Results for ' + query + '</h1>' + results);
  });
  return { server, calls, answer: (code, body) => { status = code; results = body; } };
}

test('a directory search that already shows the product holds the entry back', { timeout: 120000 }, async t => {
  const key = randomBytes(32).toString('base64url');
  const folder = mkdtempSync(join(tmpdir(), 'pinler-search-'));
  const playbook = join(folder, 'search-example.json');
  writeFileSync(playbook, JSON.stringify(directory));
  const fixture = site();
  await new Promise(resolve => fixture.server.listen(0, '127.0.0.1', resolve));
  t.after(() => {
    fixture.server.close();
    rmSync(folder, { recursive: true, force: true });
  });
  process.env.PINLER_LISTING_FETCH_ORIGIN = 'http://127.0.0.1:' + fixture.server.address().port;
  process.env.PINLER_DESTINATION_FILES = playbook;
  process.env.PINLER_API_KEYS = JSON.stringify({ alpha: key });
  process.env.PINLER_DATA_DIR = 'memory://';
  delete process.env.DATABASE_URL;
  delete process.env.PINLER_DB_DRIVER;
  const app = await createApp();
  t.after(async () => {
    await app.close();
    delete process.env.PINLER_LISTING_FETCH_ORIGIN;
    delete process.env.PINLER_DESTINATION_FILES;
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

  fixture.answer(200, '<p>No results.</p>');
  const draft = (await request('POST', path + '/submissions', { destinationId: directory.id })).body;
  assert.deepEqual(draft.problems, [], 'the name the results page repeats is not a match');
  const entry = path + '/submissions/' + draft.id;
  assert.deepEqual((await request('GET', entry)).body.events[0].detail.search, { url: searchUrl, state: 'not-seen' });
  assert.equal((await request('POST', entry + '/approve', { contentHash: draft.contentHash })).body.state, 'approved');

  fixture.answer(503, '');
  const unread = (await request('POST', entry + '/refresh', {})).body;
  assert.deepEqual([unread.state, unread.problems], ['approved', []], 'a search that cannot be read keeps the approval');
  assert.deepEqual((await request('GET', entry)).body.events[0].detail.search, { url: searchUrl, state: 'unreadable' });

  fixture.answer(200, '<a href="https://pg-bridge.example.com">Pg Bridge</a>');
  const seen = (await request('POST', entry + '/refresh', {})).body;
  assert.equal(seen.state, 'draft');
  assert.equal(seen.contentHash, draft.contentHash);
  assert.deepEqual(seen.problems, [{ code: 'duplicate', message: 'Search Example already shows this product in its search.' }]);
  assert.deepEqual((await request('GET', entry)).body.events[0].detail.search, { url: searchUrl, state: 'seen' });
  assert.equal((await request('POST', entry + '/approve', { contentHash: draft.contentHash })).status, 409);

  fixture.answer(200, '<a href="/tools/example-org/pg-bridge">Pg Bridge</a>');
  const linked = (await request('POST', entry + '/refresh', {})).body;
  assert.deepEqual(linked.problems.map(problem => problem.code), ['duplicate'], 'a result link of the directory counts too');
  assert.ok(fixture.calls.every(call => call === 'GET /search?q=Pg%20Bridge'), 'Pinler only reads the search page');
});
